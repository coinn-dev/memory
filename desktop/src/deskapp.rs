//! The live calendar on the desktop: a borderless window pinned to the desktop layer (above the
//! wallpaper, below every window, and still there after Win+D). It shows exactly the pixels the
//! wallpaper renderer draws, and reacts to the mouse.
//!
//! - Tabs: 日 Day (the tear-off pad) and 月 Month.
//! - The first time you use the PC each day (after boot, restart, sleep or hibernate), it switches
//!   to Day and tears yesterday's page off the pad.
//! - ‹ › move by day or month (forward on Day tears a page too), 今日 goes back to today, a note
//!   opens in Memory, double-clicking a day opens Memory's calendar on it.
#![cfg_attr(not(windows), allow(dead_code))]

use crate::cal::{add_days, day_start, CalStore};
use crate::desk::{desk_on, ease, month_regions, page_sprite, paper_canvas, rip_pose, sheet_color, CardState, Data, Hit, Hits, Layout, Sprite, Tab, R};
use crate::model::{data_dir, write_atomic, Note};
use crate::settings::Settings;
use crate::time::{local, now_ms};
use crate::wall::{dark_for, win, Canvas, Fonts};
use chrono::Datelike;
use eframe::egui::{self, epaint::Vertex, Color32, Mesh, Pos2, Rect, Shape, TextureHandle, TextureOptions};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const SLIDE_S: f32 = 0.46;
const TAB_S: f32 = 0.36;
/// A page tearing off and falling away.
const RIP_S: f32 = 1.2;
/// Paging back: the page floats back onto the pad.
const UNRIP_S: f32 = 0.7;

/// What the background worker keeps up to date for the calendar.
pub struct Shared {
    pub notes: Vec<Note>,
    pub cal: CalStore,
    pub settings: Settings,
    pub rev: u64,
}

/// The last day whose page is showing (so the rip plays once a day, even across restarts).
#[derive(serde::Serialize, serde::Deserialize, Default)]
struct Torn {
    #[serde(default)]
    day: String,
}

fn torn_path() -> std::path::PathBuf {
    data_dir().join("desk.json")
}

fn load_torn() -> Option<chrono::NaiveDate> {
    let t: Torn = serde_json::from_slice(&std::fs::read(torn_path()).ok()?).ok()?;
    chrono::NaiveDate::parse_from_str(&t.day, "%Y-%m-%d").ok()
}

fn save_torn(day: i64) {
    let t = Torn { day: local(day).format("%Y-%m-%d").to_string() };
    let _ = write_atomic(&torn_path(), &serde_json::to_vec(&t).unwrap_or_default());
}

/// A transition the GPU is animating between two ready-made frames.
enum Anim {
    /// Month change: the title line and grid slide and cross-fade.
    Slide { dir: f32, from: TextureHandle, started: Instant },
    /// Day ⇄ Month: the body cross-fades and settles.
    Tab { from: TextureHandle, started: Instant },
    /// A page tearing off the pad.
    Rip(Box<Rip>),
}

struct Rip {
    started: Instant,
    /// Where the page ends up (today, or the next day when paging forward).
    to: i64,
    /// The once-a-day rip (remembered on disk) vs. paging by hand.
    daily: bool,
    /// Paging back: the previous page comes back onto the pad (the tear, played backwards).
    reverse: bool,
    base: TextureHandle,
    page: TextureHandle,
    shadow: TextureHandle,
    shadow_pad: f32,
    sprite: Sprite,
}

impl Rip {
    fn dur(&self) -> f32 {
        if self.reverse { UNRIP_S } else { RIP_S }
    }
    /// Where along the tear we are (0 = on the pad, 1 = gone), and how visible.
    fn progress(&self) -> (f32, f32) {
        let q = (self.started.elapsed().as_secs_f32() / self.dur()).min(1.0);
        if self.reverse {
            let e = 1.0 - (1.0 - q).powi(3); // settles gently onto the pad
            (0.62 * (1.0 - e), (q / 0.18).min(1.0))
        } else {
            (q, 1.0)
        }
    }
}

struct Desk {
    shared: Arc<Mutex<Shared>>,
    fonts: Fonts,
    lay: Layout,
    st: CardState,
    today: i64,
    hits: Hits,
    /// The current frame, as drawn (CPU) once per change.
    tex: Option<TextureHandle>,
    key: String,
    /// Paper under the calendar, per window rectangle and theme: the slow part, drawn once.
    paper: HashMap<(i32, i32, u32, u32, bool), Canvas>,
    hwnd: Option<isize>,
    last_check: Instant,
    last_click: Option<(Hit, Instant)>,
    /// The day's page hasn't been torn yet: waiting for you to be at the PC.
    pending: bool,
    present_since: Option<Instant>,
    anim: Option<Anim>,
    dark: bool,
    /// Paper for the whole window (the room a falling page needs), drawn once.
    bg: Option<((u32, u32, bool), TextureHandle)>,
    /// Frame times during the last tear, to check it ran at the screen's rate.
    frame_dts: Vec<f32>,
    last_frame: Option<Instant>,
    /// A tear just ended: shrink the visible area back to the card.
    shrink: bool,
}

fn exe() -> std::path::PathBuf {
    std::env::current_exe().unwrap_or_default()
}

fn open_memory(args: &[&str]) {
    let _ = std::process::Command::new(exe()).args(args).spawn();
}

fn upload_rgb(ctx: &egui::Context, name: &str, cv: &Canvas) -> TextureHandle {
    ctx.load_texture(name, egui::ColorImage::from_rgb([cv.w as usize, cv.h as usize], &cv.px), TextureOptions::LINEAR)
}

impl Desk {
    /// The window: the card plus room for a falling page. It never moves.
    fn big(&self) -> R {
        self.lay.rip_window()
    }

    /// Show (and take clicks on) just the card, or the whole window while a page falls.
    fn set_region(&self, full: bool) {
        if let Some(h) = self.hwnd {
            let (b, c) = (self.big(), self.lay.card_window());
            win::region(h, if full { None } else { Some(((c.x - b.x) as i32, (c.y - b.y) as i32, c.w as i32, c.h as i32)) });
        }
    }

    fn place_window(&self) {
        if let Some(h) = self.hwnd {
            let b = self.big();
            win::place(h, b.x as i32, b.y as i32, b.w as i32, b.h as i32);
            self.set_region(false);
        }
    }

    /// After a page has fallen, the region goes back to the card on the next calm frame.
    fn region_pending(&mut self) -> bool {
        std::mem::take(&mut self.shrink)
    }

    /// How smoothly the last tear ran (in %APPDATA%\\Memory\\desk-frames.txt), to check it kept up with the screen.
    fn save_frame_stats(&mut self) {
        self.shrink = true;
        let d = &self.frame_dts;
        if d.len() < 3 {
            return;
        }
        let avg = d.iter().sum::<f32>() / d.len() as f32;
        let worst = d.iter().cloned().fold(0.0, f32::max);
        let slow = d.iter().filter(|&&x| x > 1.6 * avg).count();
        let text = format!(
            "last tear: {} frames, {:.1} fps average, slowest frame {:.1} ms, {} hitches\n",
            d.len(),
            1.0 / avg.max(1e-4),
            worst * 1000.0,
            slow
        );
        let _ = std::fs::write(data_dir().join("desk-frames.txt"), text);
    }

    /// Paper behind everything, the same as the wallpaper's.
    fn bg_tex(&mut self, ctx: &egui::Context) -> TextureHandle {
        let key = (self.lay.w, self.lay.h, self.dark);
        if let Some((k, t)) = &self.bg {
            if *k == key {
                return t.clone();
            }
        }
        let cv = paper_canvas(&self.lay, self.big(), self.dark);
        let t = upload_rgb(ctx, "memory-desk-paper", &cv);
        self.bg = Some((key, t.clone()));
        t
    }

    /// The current frame's texture, to animate away from.
    fn snapshot(&self) -> Option<TextureHandle> {
        self.tex.clone()
    }

    fn go_month(&mut self, to: (i32, u32)) {
        if to != self.st.month {
            let dir = if to > self.st.month { 1.0 } else { -1.0 };
            if let Some(from) = self.snapshot() {
                self.anim = Some(Anim::Slide { dir, from, started: Instant::now() });
            }
            self.st.month = to;
            self.key.clear();
        }
    }

    fn select(&mut self, d: i64) {
        self.st.sel = d;
    }

    fn set_tab(&mut self, t: Tab) {
        if t != self.st.tab {
            if let Some(from) = self.snapshot() {
                self.anim = Some(Anim::Tab { from, started: Instant::now() });
            }
            self.st.tab = t;
            self.key.clear();
        }
    }

    fn render(&mut self, win: R, st: &CardState) -> (Canvas, Hits) {
        let dark = self.dark;
        let pk = (win.x as i32, win.y as i32, win.w as u32, win.h as u32, dark);
        if !self.paper.contains_key(&pk) {
            if self.paper.len() > 4 {
                self.paper.clear();
            }
            self.paper.insert(pk, paper_canvas(&self.lay, win, dark));
        }
        let bg = self.paper.get(&pk).unwrap();
        let mut sh = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        let sh = &mut *sh;
        let refs: Vec<&Note> = sh.notes.iter().filter(|n| !n.hidden()).collect();
        let mut data = Data { notes: &refs, cal: &mut sh.cal };
        desk_on(bg, &self.lay, dark, &self.fonts, &mut data, st, now_ms())
    }

    /// Tear the current page off, revealing `to`; or (reverse) bring page `to` back over the current one.
    fn start_rip(&mut self, ctx: &egui::Context, to: i64, daily: bool) {
        let reverse = to < self.st.day;
        if matches!(self.anim, Some(Anim::Rip(_))) || to == self.st.day {
            if daily {
                self.st.day = to;
                save_torn(to);
            }
            return;
        }
        self.st.tab = Tab::Day;
        let card = self.lay.card_window();
        // Draw everything once: the page underneath, and the sheet that moves.
        let (under_day, sheet_day) = if reverse { (self.st.day, to) } else { (to, self.st.day) };
        let mut under = self.st.clone();
        under.day = under_day;
        under.hover = None;
        under.tab_fade = None;
        let (base, _) = self.render(card, &under);
        let sprite = {
            let mut sh = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            let sh = &mut *sh;
            let refs: Vec<&Note> = sh.notes.iter().filter(|n| !n.hidden()).collect();
            let mut data = Data { notes: &refs, cal: &mut sh.cal };
            page_sprite(&self.lay, self.dark, &self.fonts, &mut data, sheet_day, now_ms())
        };
        let (w, h) = (sprite.rect.w as usize, sprite.rect.h as usize);
        let page = ctx.load_texture("memory-page", egui::ColorImage::from_rgba_unmultiplied([w, h], &sprite.rgba()), TextureOptions::LINEAR);
        let pad = (14.0 * self.lay.s) as usize;
        let (sh_px, sw, shh) = sprite.shadow_rgba(pad);
        let shadow = ctx.load_texture("memory-page-shadow", egui::ColorImage::from_rgba_unmultiplied([sw, shh], &sh_px), TextureOptions::LINEAR);
        let base = upload_rgb(ctx, "memory-under", &base);
        let _ = self.bg_tex(ctx);
        self.set_region(true);
        self.frame_dts.clear();
        self.anim = Some(Anim::Rip(Box::new(Rip { started: Instant::now(), to, daily, reverse, base, page, shadow, shadow_pad: pad as f32, sprite })));
    }

    fn click(&mut self, ctx: &egui::Context, hit: Hit) {
        let double = matches!(&self.last_click, Some((h, t)) if *h == hit && t.elapsed() < Duration::from_millis(420));
        self.last_click = Some((hit.clone(), Instant::now()));
        let day_arg = |d: i64| local(d).format("%Y-%m-%d").to_string();
        match hit {
            Hit::TabDay => self.set_tab(Tab::Day),
            Hit::TabMonth => self.set_tab(Tab::Month),
            Hit::Prev | Hit::Next if self.st.tab == Tab::Day => {
                let to = add_days(self.st.day, if hit == Hit::Next { 1 } else { -1 });
                self.start_rip(ctx, to, false);
            }
            Hit::Prev | Hit::Next => {
                let (y, m) = self.st.month;
                let k = y * 12 + m as i32 - 1 + if hit == Hit::Prev { -1 } else { 1 };
                self.go_month((k.div_euclid(12), (k.rem_euclid(12) + 1) as u32));
            }
            Hit::Title => {
                let today = day_start(now_ms());
                if self.st.tab == Tab::Day {
                    self.start_rip(ctx, today, false);
                } else {
                    let t = local(today);
                    self.go_month((t.year(), t.month()));
                    self.select(today);
                }
            }
            Hit::Day(d) => {
                let t = local(d);
                if (t.year(), t.month()) != self.st.month {
                    self.go_month((t.year(), t.month()));
                }
                self.select(d);
                if double {
                    open_memory(&["--day", &day_arg(d)]);
                }
            }
            Hit::OpenDay(d) => open_memory(&["--day", &day_arg(d)]),
            Hit::Note(id) => open_memory(&["--note", &id]),
            Hit::Add(d) => open_memory(&["--add", &day_arg(d)]),
            Hit::Item(_) => {
                let d = if self.st.tab == Tab::Day { self.st.day } else { self.st.sel };
                open_memory(&["--day", &day_arg(d)]);
            }
        }
    }
}

/// Screen pixels → this window's points.
fn to_pt(win: R, ppp: f32, x: f32, y: f32) -> Pos2 {
    Pos2::new((x - win.x) / ppp, (y - win.y) / ppp)
}

fn rect_pt(win: R, ppp: f32, r: R) -> Rect {
    Rect::from_min_max(to_pt(win, ppp, r.x, r.y), to_pt(win, ppp, r.x + r.w, r.y + r.h))
}

fn full_uv() -> Rect {
    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))
}

/// A texture drawn as a warped grid on the GPU, with per-vertex shade (the curl) and fade.
#[allow(clippy::too_many_arguments)]
fn warped(painter: &egui::Painter, tex: &TextureHandle, n: usize, w: f32, h: f32, place: impl Fn(f32, f32) -> (f32, f32), win: R, ppp: f32, shade: impl Fn(f32, f32) -> f32, fade: f32) {
    let mut mesh = Mesh::with_texture(tex.id());
    for j in 0..=n {
        for i in 0..=n {
            let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
            let (x, y) = place(u * w, v * h);
            let k = shade(u, v).clamp(0.0, 1.0);
            let a = fade.clamp(0.0, 1.0);
            let c = Color32::from_rgba_premultiplied((255.0 * k * a) as u8, (255.0 * k * a) as u8, (255.0 * k * a) as u8, (255.0 * a) as u8);
            mesh.vertices.push(Vertex { pos: to_pt(win, ppp, x, y), uv: Pos2::new(u, v), color: c });
        }
    }
    let row = (n + 1) as u32;
    for j in 0..n as u32 {
        for i in 0..n as u32 {
            let a = j * row + i;
            mesh.indices.extend_from_slice(&[a, a + 1, a + row, a + 1, a + row + 1, a + row]);
        }
    }
    painter.add(Shape::mesh(mesh));
}

impl eframe::App for Desk {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        // Pin to the desktop once the window exists; follow resolution changes.
        if self.hwnd.is_none() {
            self.hwnd = hwnd_of(frame);
            if let Some(h) = self.hwnd {
                let b = self.big();
                win::pin(h, b.x as i32, b.y as i32, b.w as i32, b.h as i32);
                self.set_region(false);
            }
        }
        let ripping = matches!(self.anim, Some(Anim::Rip(_)));
        if self.last_check.elapsed() > Duration::from_secs(2) && !ripping {
            self.last_check = Instant::now();
            let (w, h) = win::screen();
            if (w, h) != (self.lay.w, self.lay.h) {
                self.lay = Layout::new(w, h);
                self.paper.clear();
                self.place_window();
                self.key.clear();
            }
            let t = day_start(now_ms());
            if t != self.today {
                self.today = t;
                self.st.sel = t;
                self.pending = true;
                self.key.clear();
            }
        }

        let rev = {
            let sh = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            self.st.week_start = sh.settings.week_start.min(1);
            crate::tradition::set(&sh.settings.cal_style);
            let dark = dark_for(sh.settings.theme);
            if dark != self.dark {
                self.dark = dark;
                self.key.clear();
            }
            sh.rev
        };

        // The day's first rip: once you're actually at the PC (awake, unlocked, using it).
        if self.pending && self.anim.is_none() {
            if win::user_present() {
                let since = *self.present_since.get_or_insert_with(Instant::now);
                if since.elapsed() > Duration::from_millis(1200) {
                    self.pending = false;
                    self.present_since = None;
                    self.start_rip(&ctx, self.today, true);
                }
            } else {
                self.present_since = None;
            }
        }

        let ppp = ctx.pixels_per_point();
        let s = self.lay.s;
        let painter = ui.painter().clone();
        let big = self.big();

        // A finished rip: the new page is up; only the card shows again.
        if let Some(Anim::Rip(r)) = &self.anim {
            if r.started.elapsed().as_secs_f32() >= r.dur() {
                let (to, daily) = (r.to, r.daily);
                self.anim = None;
                self.st.day = to;
                if daily {
                    save_torn(to);
                }
                self.key.clear();
                self.save_frame_stats();
            }
        }

        // Paper everywhere (it matches the wallpaper), so a changing visible area never flashes.
        let bg = self.bg_tex(&ctx);
        painter.image(bg.id(), rect_pt(big, ppp, big), full_uv(), Color32::WHITE);

        if let Some(Anim::Rip(r)) = &self.anim {
            // GPU only: the page underneath, then the sheet's shadow and the sheet itself.
            let now = Instant::now();
            if let Some(t) = self.last_frame.replace(now) {
                self.frame_dts.push((now - t).as_secs_f32());
            }
            let (p, appear) = r.progress();
            let pose = rip_pose(p, s);
            let card = self.lay.card_window();
            painter.image(r.base.id(), rect_pt(big, ppp, card), full_uv(), Color32::WHITE);
            let sp = &r.sprite;
            let (w, h) = (sp.rect.w, sp.rect.h);
            let lift = (p * 3.0).min(1.0);
            let (ox, oy) = (6.0 * s * lift + 3.0 * s, 12.0 * s * lift + 3.0 * s);
            let pad = r.shadow_pad;
            let fade = pose.fade * appear;
            warped(&painter, &r.shadow, 6, w + 2.0 * pad, h + 2.0 * pad, |u, v| {
                let (x, y) = sp.place(&pose, u - pad, v - pad);
                (x + ox, y + oy)
            }, big, ppp, |_, _| 1.0, 0.22 * fade * lift);
            let curl = pose.curl;
            warped(&painter, &r.page, 12, w, h, |u, v| sp.place(&pose, u, v), big, ppp, |u, v| 1.0 - curl * ((1.0 - u) * 0.7 + v * 0.3), fade);
            ctx.request_repaint();
        } else {
            self.last_frame = None;
            if self.region_pending() {
                self.set_region(false);
            }
            // Mouse → screen pixels (ignored while a transition plays)
            let win_r = self.lay.card_window();
            let animating = self.anim.is_some();
            let (pos, clicked) = ctx.input(|i| (i.pointer.hover_pos(), i.pointer.primary_clicked()));
            let hover = if animating { None } else { pos.and_then(|p| self.hits.at(big.x + p.x * ppp, big.y + p.y * ppp)) };
            if matches!(hover, Some(Hit::Prev | Hit::Next | Hit::Title | Hit::Day(_) | Hit::Note(_) | Hit::TabDay | Hit::TabMonth | Hit::OpenDay(_) | Hit::Add(_))) {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if !animating {
                self.st.hover = hover.clone();
            }
            if clicked {
                if let Some(h) = hover {
                    self.click(&ctx, h);
                }
            }
            // Redraw the frame (CPU, once) only when something changed.
            if !matches!(self.anim, Some(Anim::Rip(_))) {
                let key = format!("{:?}|{rev}|{}|{}|{}x{}", self.st, self.dark, now_ms() / 60_000, self.lay.w, self.lay.h);
                if key != self.key || self.tex.is_none() {
                    self.key = key;
                    let st = self.st.clone();
                    let (cv, hits) = self.render(win_r, &st);
                    self.hits = hits;
                    let img = egui::ColorImage::from_rgb([cv.w as usize, cv.h as usize], &cv.px);
                    match &mut self.tex {
                        // a transition holds the old texture: give the new frame its own
                        Some(t) if self.anim.is_none() => t.set(img, TextureOptions::LINEAR),
                        _ => self.tex = Some(ctx.load_texture("memory-desk", img, TextureOptions::LINEAR)),
                    }
                }
            }
            let full = rect_pt(big, ppp, win_r);
            let Some(tex) = self.tex.clone() else { return };
            match &self.anim {
                None => {
                    painter.image(tex.id(), full, full_uv(), Color32::WHITE);
                }
                Some(Anim::Slide { dir, from, started }) => {
                    let p = started.elapsed().as_secs_f32() / SLIDE_S;
                    if p >= 1.0 {
                        self.anim = None;
                        painter.image(tex.id(), full, full_uv(), Color32::WHITE);
                    } else {
                        let e = ease(p);
                        painter.image(tex.id(), full, full_uv(), Color32::WHITE);
                        let sc = sheet_color(self.dark);
                        for reg in month_regions(&self.lay) {
                            let clip = painter.with_clip_rect(rect_pt(big, ppp, reg));
                            clip.rect_filled(rect_pt(big, ppp, reg), 0.0, Color32::from_rgb(sc.0, sc.1, sc.2));
                            let shift = |dx: f32| full.translate(egui::vec2(dx / ppp, 0.0));
                            clip.image(from.id(), shift(-dir * 34.0 * s * e), full_uv(), Color32::WHITE.gamma_multiply(1.0 - e));
                            clip.image(tex.id(), shift(dir * 34.0 * s * (1.0 - e)), full_uv(), Color32::WHITE.gamma_multiply(e));
                        }
                        ctx.request_repaint();
                    }
                }
                Some(Anim::Tab { from, started }) => {
                    let p = started.elapsed().as_secs_f32() / TAB_S;
                    if p >= 1.0 {
                        self.anim = None;
                        painter.image(tex.id(), full, full_uv(), Color32::WHITE);
                    } else {
                        let e = ease(p);
                        painter.image(from.id(), full, full_uv(), Color32::WHITE);
                        let below = R { x: win_r.x, y: self.lay.body.y - 4.0 * s, w: win_r.w, h: win_r.y + win_r.h - self.lay.body.y + 4.0 * s };
                        let clip = painter.with_clip_rect(rect_pt(big, ppp, below));
                        clip.image(tex.id(), full.translate(egui::vec2(0.0, 10.0 * s * (1.0 - e) / ppp)), full_uv(), Color32::WHITE.gamma_multiply(e));
                        let tabs = painter.with_clip_rect(rect_pt(big, ppp, R { x: win_r.x, y: win_r.y, w: win_r.w, h: below.y - win_r.y }));
                        tabs.image(tex.id(), full, full_uv(), Color32::WHITE.gamma_multiply(e));
                        ctx.request_repaint();
                    }
                }
                Some(Anim::Rip(_)) => {}
            }
        }

        if self.anim.is_none() {
            if self.pending {
                ctx.request_repaint_after(Duration::from_millis(500));
            } else {
                ctx.request_repaint_after(Duration::from_secs(2));
            }
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // paper, not black: no dark flash when the window appears
        let c = crate::desk::paper_color(self.dark);
        [c.0 as f32 / 255.0, c.1 as f32 / 255.0, c.2 as f32 / 255.0, 1.0]
    }
}

fn hwnd_of(frame: &eframe::Frame) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match frame.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(w) => Some(w.hwnd.get()),
        _ => None,
    }
}

/// Runs the calendar window on this thread until the process exits.
pub fn run(shared: Arc<Mutex<Shared>>, ctx_slot: Arc<Mutex<Option<egui::Context>>>) -> Result<(), String> {
    let fonts = Fonts::load().ok_or("no fonts")?;
    let (w, h) = win::screen();
    let lay = Layout::new(w, h);
    let r = lay.rip_window();
    let scale = win::system_scale();
    let now = now_ms();
    let today = day_start(now);
    let t = local(now);
    let (week_start, dark) = shared.lock().map(|s| (s.settings.week_start.min(1), dark_for(s.settings.theme))).unwrap_or((1, false));
    if let Ok(s) = shared.lock() {
        crate::tradition::set(&s.settings.cal_style);
    }
    // Yesterday's page (or the last one you saw) stays up until it's torn off.
    let shown = match load_torn() {
        Some(d) => crate::time::from_local(d.and_hms_opt(0, 0, 0).unwrap()).min(today),
        None => add_days(today, -1), // first run: show the tear once
    };
    let st = CardState {
        tab: Tab::Day,
        day: shown,
        tab_fade: None,
        rip: None,
        month: (t.year(), t.month()),
        sel: today,
        hover: None,
        slide: None,
        glide: None,
        week_start,
        live: true,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Memory Desk")
            .with_app_id("MemoryDesk")
            .with_decorations(false)
            .with_taskbar(false)
            .with_resizable(false)
            .with_active(false)
            .with_window_level(egui::WindowLevel::AlwaysOnBottom)
            .with_position([r.x / scale, r.y / scale])
            .with_inner_size([r.w / scale, r.h / scale]),
        ..Default::default()
    };
    eframe::run_native(
        "Memory Desk",
        options,
        Box::new(move |cc| {
            if let Ok(mut slot) = ctx_slot.lock() {
                *slot = Some(cc.egui_ctx.clone());
            }
            Ok(Box::new(Desk {
                shared,
                fonts,
                lay,
                st,
                today,
                hits: Hits::default(),
                tex: None,
                key: String::new(),
                paper: HashMap::new(),
                hwnd: None,
                last_check: Instant::now(),
                last_click: None,
                pending: shown < today,
                present_since: None,
                anim: None,
                dark,
                bg: None,
                frame_dts: vec![],
                last_frame: None,
                shrink: false,
            }))
        }),
    )
    .map_err(|e| e.to_string())
}
