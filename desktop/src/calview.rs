//! Calendar view + calendar / wallpaper settings (child module of `app`, so it sees MemoryApp's fields).

use super::*;
use crate::cal::{self, add_days, bucket, day_start, grid_days, Entry, Source, DAY};
use crate::time::local;
use crate::wall;
use chrono::Datelike;
use eframe::egui::text::TextWrapping;
use eframe::egui::Painter;

pub(super) const I_CAL: &str = "\u{E787}";
const I_LEFT: &str = "\u{E76B}";
const I_RIGHT: &str = "\u{E76C}";
const I_DOT: &str = "\u{E91F}";
const I_WALL: &str = "\u{E8B9}"; // Picture

const EASE_S: f32 = 0.46;

/// Smooth start and stop (cubic ease-in-out), like the phone app's cubic-bezier(0.65, 0, 0.35, 1).
fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 }
}

#[derive(Default)]
pub(super) struct SrcForm {
    kind: &'static str,
    name: String,
    url: String,
    token: String,
    database: String,
    date_prop: String,
}

pub(super) struct CalView {
    month: (i32, u32),
    sel: i64,
    /// Month slide: (previous month, direction, started).
    slide: Option<((i32, u32), f32, Instant)>,
    /// Selection highlight glides between days: (from rect, started).
    glide: Option<(Rect, Instant)>,
    last_sel_rect: Option<Rect>,
    add: String,
    form: Option<SrcForm>,
    msg: String,
    preview_msg: String,
    /// The event whose details are open.
    open_ev: Option<Entry>,
    /// Put the cursor in "Add to …" (from the desktop card's + button).
    focus_add: bool,
}

impl Default for CalView {
    fn default() -> Self {
        let now = local(now_ms());
        CalView {
            month: (now.year(), now.month()),
            sel: day_start(now_ms()),
            slide: None,
            glide: None,
            last_sel_rect: None,
            add: String::new(),
            form: None,
            msg: String::new(),
            preview_msg: String::new(),
            open_ev: None,
            focus_add: false,
        }
    }
}

fn shift_month((y, m): (i32, u32), n: i32) -> (i32, u32) {
    let k = y * 12 + m as i32 - 1 + n;
    (k.div_euclid(12), (k.rem_euclid(12) + 1) as u32)
}

fn one_line(p: &Painter, text: &str, font: FontId, color: Color32, max_w: f32) -> Arc<egui::Galley> {
    let mut job = LayoutJob::single_section(text.to_owned(), TextFormat { font_id: font, color, ..Default::default() });
    job.wrap = TextWrapping { max_width: max_w.max(8.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    p.layout_job(job)
}

fn hm(t: i64) -> String {
    local(t).format("%-I:%M %p").to_string()
}

impl MemoryApp {
    #[cfg(test)]
    pub(super) fn cv_sel(&self) -> i64 {
        self.cv.sel
    }

    #[cfg(test)]
    pub(super) fn cv_msg(&self) -> &str {
        &self.cv.msg
    }

    /// `memory.exe --note ID`, `--day YYYY-MM-DD` or `--add YYYY-MM-DD` (from the desktop card).
    pub fn open_from_args(&mut self, args: &[String]) {
        let val = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
        if let Some(id) = val("--note") {
            if self.store.get(&id).is_some_and(|n| !n.deleted) {
                self.navigate(View::Note(id));
            }
        } else if let Some((d, add)) = val("--day").map(|d| (d, false)).or_else(|| val("--add").map(|d| (d, true))) {
            if let Ok(d) = chrono::NaiveDate::parse_from_str(&d, "%Y-%m-%d") {
                let t = from_local(d.and_hms_opt(0, 0, 0).unwrap());
                self.cv.month = (d.year(), d.month());
                self.cv.sel = t;
                self.cv.focus_add = add;
                self.navigate(View::Calendar);
            }
        }
    }

    pub(super) fn notes_snapshot(&self) -> Vec<Note> {
        self.store.live().into_iter().cloned().collect()
    }

    /* ---------------- fetching ---------------- */

    pub(super) fn fetch_calendars(&mut self, list: Vec<Source>) {
        for s in list {
            if s.deleted || s.off || !self.cal_fetching.insert(s.id.clone()) {
                continue;
            }
            let tx = self.cal_tx.clone();
            let ctx = self.ctx.clone();
            std::thread::spawn(move || {
                let res = cal::fetch(&s, &crate::ai::agent());
                let _ = tx.send((s.id.clone(), res));
                ctx.request_repaint();
            });
        }
    }

    pub(super) fn add_source(&mut self, s: Source) {
        self.cal.put(s.clone());
        self.cal.save();
        self.touch();
        self.fetch_calendars(vec![s]);
    }

    /// A dropped .ics file becomes a calendar.
    pub(super) fn add_ics_file(&mut self, path: &std::path::Path) {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        if !text.to_ascii_uppercase().contains("BEGIN:VCALENDAR") {
            self.cv.msg = format!("{} isn't a calendar file.", path.file_name().unwrap_or_default().to_string_lossy());
            return;
        }
        let name = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
        self.cv.msg = format!("Added {name}.");
        self.add_source(Source { id: crate::model::uid(), kind: "file".into(), name, ics: Some(text), ..Default::default() });
    }

    /* ---------------- calendar view ---------------- */

    fn go_month(&mut self, to: (i32, u32), sel: Option<i64>) {
        if to != self.cv.month {
            let dir = if to > self.cv.month { 1.0 } else { -1.0 };
            self.cv.slide = Some((self.cv.month, dir, Instant::now()));
            self.cv.month = to;
        }
        if let Some(d) = sel {
            self.pick(d);
        }
    }

    fn pick(&mut self, d: i64) {
        if d != self.cv.sel {
            self.cv.glide = self.cv.last_sel_rect.map(|r| (r, Instant::now()));
            self.cv.sel = d;
        }
    }

    pub(super) fn calendar(&mut self, ui: &mut Ui) {
        let now = now_ms();
        let today = day_start(now);
        let narrow = ui.available_width() < 600.0;

        // Keys: ← → months, T today (when not typing).
        if ui.ctx().memory(|m| m.focused().is_none()) {
            let (l, r, t) = ui.input(|i| (i.key_pressed(Key::ArrowLeft), i.key_pressed(Key::ArrowRight), i.key_pressed(Key::T)));
            if l {
                self.go_month(shift_month(self.cv.month, -1), None);
            }
            if r {
                self.go_month(shift_month(self.cv.month, 1), None);
            }
            if t {
                let n = local(now);
                self.go_month((n.year(), n.month()), Some(today));
            }
        }

        // Header
        ui.horizontal(|ui| {
            let (y, m) = self.cv.month;
            let name = chrono::NaiveDate::from_ymd_opt(y, m, 1).unwrap().format("%B").to_string();
            let p = self.cv.slide.map(|(_, _, t)| ease(t.elapsed().as_secs_f32() / EASE_S)).unwrap_or(1.0);
            let dir = self.cv.slide.map(|(_, d, _)| d).unwrap_or(0.0);
            let mut job = LayoutJob::default();
            job.append(&name, 0.0, TextFormat { font_id: FontId::new(26.0, FontFamily::Name("bold".into())), color: ui.visuals().text_color().gamma_multiply(p), ..Default::default() });
            job.append(&format!("  {y}"), 0.0, TextFormat { font_id: FontId::proportional(26.0), color: weak(ui).gamma_multiply(p), ..Default::default() });
            ui.add_space((dir * 20.0 * (1.0 - p)).max(0.0));
            ui.add(egui::Label::new(job).selectable(false));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // Wallpaper on/off, right here (also in Settings → Wallpaper).
                let on = self.settings.wallpaper;
                let tip = if on { "Wallpaper is on: click to turn it off" } else { "Use as desktop wallpaper" };
                if icon_btn(ui, I_WALL, tip, on).clicked() {
                    self.set_wallpaper(!on);
                }
                ui.add_space(6.0);
                if icon_btn(ui, I_RIGHT, "Next month", false).clicked() {
                    self.go_month(shift_month(self.cv.month, 1), None);
                }
                if icon_btn(ui, I_DOT, "Today", false).clicked() {
                    let n = local(now);
                    self.go_month((n.year(), n.month()), Some(today));
                }
                if icon_btn(ui, I_LEFT, "Previous month", false).clicked() {
                    self.go_month(shift_month(self.cv.month, -1), None);
                }
            });
        });
        ui.add_space(10.0);

        let notes = self.notes_snapshot();
        let refs: Vec<&Note> = notes.iter().collect();
        let ws = self.settings.week_start.min(1);

        // Weekday labels
        let full = ui.available_rect_before_wrap();
        let cw = full.width() / 7.0;
        let (wr, _) = ui.allocate_exact_size(vec2(full.width(), 22.0), Sense::hover());
        let days0 = grid_days(self.cv.month.0, self.cv.month.1, ws);
        for (i, &d) in days0.iter().take(7).enumerate() {
            let label = local(d).format("%a").to_string();
            let x = if narrow { wr.left() + cw * i as f32 + cw / 2.0 } else { wr.left() + cw * i as f32 + 8.0 };
            let align = if narrow { Align2::CENTER_TOP } else { Align2::LEFT_TOP };
            ui.painter().text(pos2(x, wr.top()), align, label, FontId::proportional(12.5), weak(ui));
        }

        // Grid (current month, plus the previous one sliding out)
        let ch = if narrow { 54.0 } else { ((ui.available_height() - 260.0) / 6.0).clamp(64.0, 104.0) };
        let (grid, _) = ui.allocate_exact_size(vec2(full.width(), ch * 6.0), Sense::hover());
        let p = match self.cv.slide {
            Some((_, _, t)) if t.elapsed().as_secs_f32() < EASE_S => {
                ui.ctx().request_repaint();
                ease(t.elapsed().as_secs_f32() / EASE_S)
            }
            _ => {
                self.cv.slide = None;
                1.0
            }
        };
        if let Some((old, dir, _)) = self.cv.slide {
            let days = grid_days(old.0, old.1, ws);
            let on = bucket(&self.cal.entries(&refs, days[0], add_days(days[41], 1)), &days);
            self.draw_grid(ui, grid, grid.translate(vec2(-dir * 36.0 * p, 0.0)), old, &days, &on, today, narrow, 1.0 - p, false);
        }
        let dir = self.cv.slide.map(|(_, d, _)| d).unwrap_or(0.0);
        let on = bucket(&self.cal.entries(&refs, days0[0], add_days(days0[41], 1)), &days0);
        self.draw_grid(ui, grid, grid.translate(vec2(dir * 36.0 * (1.0 - p), 0.0)), self.cv.month, &days0, &on, today, narrow, p, true);

        // Agenda for the selected day
        ui.add_space(18.0);
        let sel = self.cv.sel;
        let rel = (sel - today) / DAY;
        let head = match rel {
            0 => "Today".to_string(),
            1 => "Tomorrow".to_string(),
            -1 => "Yesterday".to_string(),
            _ => local(sel).format("%A").to_string(),
        };
        let mut job = LayoutJob::default();
        job.append(&head, 0.0, TextFormat { font_id: FontId::new(15.0, FontFamily::Name("bold".into())), color: ui.visuals().text_color(), ..Default::default() });
        job.append(&local(sel).format("  ·  %-d %B").to_string(), 0.0, TextFormat { font_id: FontId::proportional(15.0), color: weak(ui), ..Default::default() });
        ui.label(job);
        ui.add_space(4.0);
        let list = self.cal.entries(&refs, sel, add_days(sel, 1));
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            if list.is_empty() {
                ui.add_space(6.0);
                ui.label(RichText::new("Nothing planned.").color(weak(ui)).size(14.0));
                ui.add_space(6.0);
            }
            for e in &list {
                let (soft, bar) = match &e.hl {
                    Some(h) => hl_colors(ui, h),
                    None => (Color32::TRANSPARENT, weak(ui)),
                };
                let fr = Frame::new().inner_margin(Margin::symmetric(6, 7)).fill(soft).corner_radius(8.0).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let time = if e.all_day {
                            "All day".to_string()
                        } else if e.start < sel {
                            "…".to_string()
                        } else if let Some(sl) = &e.slot {
                            crate::model::slot_label(sl).to_string()
                        } else {
                            hm(e.start)
                        };
                        let (tr, _) = ui.allocate_exact_size(vec2(72.0, 18.0), Sense::hover());
                        ui.painter().text(tr.left_center(), Align2::LEFT_CENTER, time, FontId::proportional(13.0), weak(ui));
                        if e.check {
                            let mut done = false;
                            if ui.checkbox(&mut done, "").changed() {
                                self.store.toggle_item(e.note.as_deref().unwrap_or_default(), e.item.as_deref().unwrap_or_default());
                                self.touch();
                            }
                        } else {
                            let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                            if e.is_memory() {
                                ui.painter().circle_filled(r.center(), 3.5, note_color(ui, &e.color));
                            } else {
                                ui.painter().rect_filled(Rect::from_center_size(r.center(), vec2(3.0, 16.0)), 1.5, bar);
                            }
                        }
                        ui.vertical(|ui| {
                            let mut job = LayoutJob::default();
                            job.append(&e.title, 0.0, TextFormat { font_id: FontId::proportional(15.0), color: ui.visuals().text_color(), ..Default::default() });
                            if !e.sub.is_empty() {
                                job.append(&format!("  ·  {}", e.sub), 0.0, TextFormat { font_id: FontId::proportional(14.0), color: weak(ui), ..Default::default() });
                            }
                            let l = ui.add(egui::Label::new(job).truncate().sense(Sense::click()).selectable(false));
                            if let Some((_, text)) = &e.detail {
                                ui.add(egui::Label::new(RichText::new(format!("✎ {text}")).size(13.0).color(weak(ui))).truncate().selectable(false));
                            }
                            if l.clicked() {
                                match &e.note {
                                    Some(n) => self.navigate(View::Note(n.clone())),
                                    None => self.cv.open_ev = Some(e.clone()),
                                }
                            }
                        });
                    });
                });
                if !e.is_memory() && fr.response.interact(Sense::click()).clicked() {
                    self.cv.open_ev = Some(e.clone());
                }
                if e.hl.is_none() {
                    let y = ui.cursor().top() - 1.0;
                    ui.painter().hline(ui.min_rect().x_range(), y, Stroke::new(1.0, line_color(ui)));
                } else {
                    ui.add_space(2.0);
                }
            }
            let hint = match rel {
                0 => "Add to today…".to_string(),
                1 => "Add to tomorrow…".to_string(),
                _ => format!("Add to {}…", local(sel).format("%a %-d %b")),
            };
            let r = ui.add(TextEdit::singleline(&mut self.cv.add).hint_text(hint).frame(Frame::NONE).desired_width(f32::INFINITY).margin(vec2(0.0, 10.0)));
            underline(ui, &r);
            if std::mem::take(&mut self.cv.focus_add) {
                r.request_focus();
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                let t = self.cv.add.trim().to_string();
                if !t.is_empty() {
                    let mut due = local(sel).date_naive().and_hms_opt(9, 0, 0).map(from_local).unwrap_or(sel);
                    if due < now {
                        due = ((now + 30 * 60_000) / 3_600_000 + 1) * 3_600_000; // today after 9: the next full hour
                    }
                    let id = self.store.create(Kind::Note, &t);
                    if let Some(mut n) = self.store.get(&id).cloned() {
                        n.due = Some(due);
                        self.put(n);
                    }
                    self.cv.add.clear();
                }
                r.request_focus();
            }
            ui.add_space(24.0);
        });
        self.event_sheet(ui.ctx());
    }

    /// An event: when, where, its calendar, and your notes on it.
    fn event_sheet(&mut self, ctx: &egui::Context) {
        let Some(e) = self.cv.open_ev.clone() else { return };
        let detail = e.detail.as_ref().and_then(|(id, _)| self.store.get(id).filter(|n| !n.deleted).cloned());
        let mut close = false;
        let mut write = false;
        let resp = egui::Modal::new(Id::unique("event")).frame(Frame::popup(&ctx.global_style()).inner_margin(18).corner_radius(14.0)).show(ctx, |ui| {
            ui.set_width(400.0);
            let (soft, bar) = hl_colors(ui, e.hl.as_deref().unwrap_or("sky"));
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(4.0, 22.0), Sense::hover());
                ui.painter().rect_filled(r, 2.0, bar);
                ui.label(RichText::new(&e.title).size(17.0).family(FontFamily::Name("bold".into())));
            });
            let when = if e.all_day {
                local(e.start).format("%A %-d %B").to_string()
            } else {
                format!("{} · {}–{}", local(e.start).format("%A %-d %B"), hm(e.start), hm(e.end))
            };
            ui.label(RichText::new(when).color(weak(ui)));
            if !e.sub.is_empty() {
                ui.label(RichText::new(&e.sub).color(weak(ui)).size(13.5));
            }
            if let Some(n) = &detail {
                ui.add_space(8.0);
                let text = if n.kind == Kind::Note {
                    n.body.trim().to_string()
                } else {
                    n.items.iter().map(|i| format!("{} {}", if i.done { "✓" } else { "•" }, i.text)).collect::<Vec<_>>().join("\n")
                };
                Frame::new().fill(soft).corner_radius(8.0).inner_margin(Margin::same(10)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(if text.is_empty() { RichText::new("(empty)").color(weak(ui)) } else { RichText::new(text) });
                });
            }
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Close").clicked() {
                        close = true;
                    }
                    if ui.button(if detail.is_some() { "Edit notes" } else { "Add notes" }).clicked() {
                        write = true;
                    }
                });
            });
        });
        if resp.should_close() {
            close = true;
        }
        if write {
            self.cv.open_ev = None;
            let id = match detail {
                Some(n) => n.id,
                None => {
                    let id = self.store.create(Kind::Note, &e.title);
                    if let Some(mut n) = self.store.get(&id).cloned() {
                        n.event = Some(crate::model::EventLink { src: e.src.clone(), uid: e.uid.clone(), start: e.start, title: e.title.clone() });
                        self.put(n);
                    }
                    id
                }
            };
            self.focus = Some(Id::unique(("body", &id)));
            self.navigate(View::Note(id));
        } else if close {
            self.cv.open_ev = None;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_grid(&mut self, ui: &mut Ui, clip: Rect, rect: Rect, month: (i32, u32), days: &[i64], on: &[Vec<Entry>], today: i64, narrow: bool, alpha: f32, live: bool) {
        let mut p = ui.painter_at(clip);
        p.set_opacity(alpha);
        let fg = ui.visuals().text_color();
        let mute = weak(ui);
        let line = line_color(ui);
        let soft = ui.visuals().faint_bg_color;
        let bg = ui.visuals().panel_fill;
        let cw = rect.width() / 7.0;
        let ch = rect.height() / 6.0;
        let cell = |i: usize| Rect::from_min_size(pos2(rect.left() + cw * (i % 7) as f32, rect.top() + ch * (i / 7) as f32), vec2(cw, ch));

        // Selection highlight glides to the picked day.
        if live {
            if let Some(i) = days.iter().position(|&d| d == self.cv.sel) {
                let target = cell(i);
                let r = match self.cv.glide {
                    Some((from, t)) if t.elapsed().as_secs_f32() < 0.32 => {
                        ui.ctx().request_repaint();
                        let k = ease(t.elapsed().as_secs_f32() / 0.32);
                        Rect::from_min_max(from.min.lerp(target.min, k), from.max.lerp(target.max, k))
                    }
                    _ => {
                        self.cv.glide = None;
                        target
                    }
                };
                p.rect_filled(r, 0.0, soft);
                self.cv.last_sel_rect = Some(target);
            } else {
                self.cv.last_sel_rect = None;
            }
        }

        let mut clicked = None;
        for (i, &d) in days.iter().enumerate() {
            let c = cell(i);
            p.hline(c.x_range(), c.top(), Stroke::new(1.0, line));
            if live {
                let resp = ui.interact(c.intersect(clip), Id::unique(("calcell", d)), Sense::click());
                if resp.hovered() && d != self.cv.sel {
                    p.rect_filled(c, 0.0, soft.gamma_multiply(0.6));
                }
                if resp.clicked() {
                    clicked = Some(d);
                }
                let dt = local(d);
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, dt.format("%A %-d %B").to_string()));
            }
            let dt = local(d);
            let out = dt.month() != month.1;
            let num = dt.day().to_string();
            let center = if narrow { pos2(c.center().x, c.top() + 20.0) } else { pos2(c.left() + 18.0, c.top() + 18.0) };
            if d == today {
                p.circle_filled(center, 14.0, fg);
                p.text(center, Align2::CENTER_CENTER, &num, FontId::new(14.0, FontFamily::Name("bold".into())), bg);
            } else {
                if d == self.cv.sel && live {
                    p.circle_stroke(center, 14.0, Stroke::new(1.5, fg));
                }
                p.text(center, Align2::CENTER_CENTER, &num, FontId::proportional(14.0), if out { mute } else { fg });
            }
            let list = &on[i];
            if list.is_empty() {
                continue;
            }
            let fade = if out { 0.45 } else { 1.0 };
            if narrow {
                let n = list.len().min(3);
                let x0 = c.center().x - 4.0 * (n as f32 - 1.0);
                for (k, e) in list.iter().take(3).enumerate() {
                    let col = match &e.hl {
                        Some(h) => hl_colors(ui, h).1,
                        None => note_color(ui, &e.color),
                    };
                    p.circle_filled(pos2(x0 + 8.0 * k as f32, c.top() + 40.0), 2.5, col.gamma_multiply(fade));
                }
            } else {
                let lines = (((ch - 38.0) / 17.0).floor() as usize).max(1);
                let show = if list.len() > lines { lines - 1 } else { lines };
                let mut y = c.top() + 36.0;
                for e in list.iter().take(show) {
                    let x = c.left() + 8.0;
                    match &e.hl {
                        Some(h) => {
                            let (soft, bar) = hl_colors(ui, h);
                            p.rect_filled(Rect::from_min_size(pos2(x - 2.0, y + 0.5), vec2(c.width() - 12.0, 16.0)), 4.0, soft.gamma_multiply(fade));
                            p.rect_filled(Rect::from_min_size(pos2(x + 1.0, y + 3.5), vec2(2.0, 10.0)), 1.0, bar.gamma_multiply(fade));
                        }
                        None => {
                            p.circle_filled(pos2(x + 2.0, y + 8.5), 2.3, note_color(ui, &e.color).gamma_multiply(fade));
                        }
                    }
                    let g = one_line(&p, &e.title, FontId::proportional(12.0), fg.gamma_multiply(fade), c.width() - 22.0);
                    p.galley(pos2(x + 8.0, y), g, fg);
                    y += 17.0;
                }
                if list.len() > show {
                    p.text(pos2(c.left() + 16.0, y), Align2::LEFT_TOP, format!("+{}", list.len() - show), FontId::proportional(12.0), mute);
                }
            }
        }
        if let Some(d) = clicked {
            let dt = local(d);
            if (dt.year(), dt.month()) != month {
                self.go_month((dt.year(), dt.month()), Some(d));
            } else {
                self.pick(d);
            }
        }
    }

    pub(super) fn set_wallpaper(&mut self, on: bool) {
        if self.settings.wallpaper == on {
            return;
        }
        self.settings.wallpaper = on;
        self.settings.save(); // the background mode reads this file
        if on {
            wall::enable()
        } else {
            wall::disable()
        }
    }

    /* ---------------- settings: calendars + wallpaper ---------------- */

    /// Returns true when app settings changed (to save).
    pub(super) fn calendar_settings(&mut self, ui: &mut Ui) -> bool {
        let mut changed = false;
        section(ui, "Wallpaper");
        ui.label(
            RichText::new("Puts this month and your next few days on the desktop, and keeps it current: new notes, calendar changes and things you tell your phone show up within minutes. It runs quietly in the background and starts with Windows.")
                .color(weak(ui))
                .size(13.5),
        );
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            for (on, label) in [(true, "On"), (false, "Off")] {
                if chip(ui, self.settings.wallpaper == on, label).clicked() && self.settings.wallpaper != on {
                    self.set_wallpaper(on);
                    changed = true;
                }
            }
            if ui.add(Button::new("Preview").frame(false)).clicked() {
                let notes = self.notes_snapshot();
                let refs: Vec<&Note> = notes.iter().collect();
                self.cv.preview_msg = match wall::render_now(&refs, &mut self.cal, &self.settings, 9) {
                    Ok(p) => {
                        let _ = std::process::Command::new("explorer").arg(&p).spawn();
                        String::new()
                    }
                    Err(e) => e,
                };
            }
            let status = if self.settings.wallpaper { if wall::is_running() { "Running" } else { "Starting…" } } else { "" };
            ui.label(RichText::new(status).color(weak(ui)).size(13.0));
        });
        if !self.cv.preview_msg.is_empty() {
            ui.label(RichText::new(&self.cv.preview_msg).color(late_color(ui)).size(13.0));
        }

        section(ui, "Calendars");
        ui.label(RichText::new("Shown in Calendar next to your timed notes and on the wallpaper, each with its own soft highlight (click the circle to change it). The list syncs with your phone too.").color(weak(ui)).size(13.5));
        ui.add_space(6.0);

        let sources: Vec<Source> = self.cal.live().into_iter().cloned().collect();
        let mut toggle: Option<Source> = None;
        let mut remove: Option<String> = None;
        for s in &sources {
            let (status, bad) = if s.off {
                ("Hidden".to_string(), false)
            } else if self.cal_fetching.contains(&s.id) {
                ("Loading…".to_string(), false)
            } else {
                match self.cal.cache.get(&s.id) {
                    None => ("Not loaded yet".to_string(), false),
                    Some(c) if !c.err.is_empty() => (c.err.clone(), true),
                    Some(c) => (format!("{} · {} event{} · {}", s.label(), c.events.len(), if c.events.len() == 1 { "" } else { "s" }, ago(c.at)), false),
                }
            };
            Frame::new().inner_margin(Margin::symmetric(2, 6)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let hl = self.cal.hl_of(&s.id);
                    let (soft, bar) = hl_colors(ui, hl);
                    let (r, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
                    ui.painter().circle_filled(r.center(), 10.0, soft);
                    ui.painter().circle_stroke(r.center(), 10.0, Stroke::new(1.0, bar));
                    if resp.on_hover_text("Highlight colour (click to change)").clicked() {
                        let i = cal::HLS.iter().position(|h| *h == hl).unwrap_or(0);
                        toggle = Some(Source { color: Some(cal::HLS[(i + 1) % cal::HLS.len()].to_string()), ..s.clone() });
                    }
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width() - 110.0);
                        let name = if s.name.is_empty() { s.label().to_string() } else { s.name.clone() };
                        ui.add(egui::Label::new(RichText::new(name).color(if s.off { weak(ui) } else { ui.visuals().text_color() })).truncate());
                        ui.add(egui::Label::new(RichText::new(status).size(13.0).color(if bad { late_color(ui) } else { weak(ui) })).truncate());
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_btn(ui, I_DELETE, "Remove", false).clicked() {
                            remove = Some(s.id.clone());
                        }
                        if ui.add(Button::new(if s.off { "Show" } else { "Hide" }).frame(false)).clicked() {
                            toggle = Some(Source { off: !s.off, ..s.clone() });
                        }
                    });
                });
            });
            let y = ui.cursor().top() - 1.0;
            ui.painter().hline(ui.min_rect().x_range(), y, Stroke::new(1.0, line_color(ui)));
        }
        if let Some(s) = toggle {
            let on = !s.off;
            self.cal.put(s.clone());
            self.touch();
            if on {
                self.fetch_calendars(vec![s]);
            }
        }
        if let Some(id) = remove {
            self.cal.remove(&id);
            self.touch();
        }

        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            let kind = self.cv.form.as_ref().map(|f| f.kind);
            if chip(ui, kind == Some("ics"), "Calendar link").clicked() {
                self.cv.form = if kind == Some("ics") { None } else { Some(SrcForm { kind: "ics", ..Default::default() }) };
            }
            if chip(ui, kind == Some("notion"), "Notion").clicked() {
                self.cv.form = if kind == Some("notion") { None } else { Some(SrcForm { kind: "notion", ..Default::default() }) };
            }
            if !sources.is_empty() && ui.add(Button::new("Refresh").frame(false)).clicked() {
                let all: Vec<Source> = self.cal.live().into_iter().cloned().collect();
                self.fetch_calendars(all);
            }
        });
        ui.label(RichText::new("To add an .ics file, drop it onto this window.").color(weak(ui)).size(13.0));

        let mut submit = None;
        let mut cancel = false;
        if let Some(f) = self.cv.form.as_mut() {
            ui.add_space(8.0);
            let field = |ui: &mut Ui, label: &str, value: &mut String, secret: bool, hint: &str| {
                ui.label(RichText::new(label).size(13.0).color(weak(ui)));
                let r = ui.add(TextEdit::singleline(value).password(secret).hint_text(hint).frame(Frame::NONE).desired_width(f32::INFINITY).margin(vec2(0.0, 6.0)));
                underline(ui, &r);
                ui.add_space(8.0);
            };
            field(ui, "Name", &mut f.name, false, if f.kind == "notion" { "Notion" } else { "Personal" });
            if f.kind == "ics" {
                field(ui, "Link", &mut f.url, false, "https://… or webcal://…");
                ui.label(
                    RichText::new(
                        "Google: calendar.google.com → Settings → pick the calendar → Integrate calendar → “Secret address in iCal format”.\n\
                         iCloud: share the calendar as a Public Calendar and copy its webcal link.\n\
                         Outlook: Settings → Calendar → Shared calendars → Publish → ICS link.",
                    )
                    .color(weak(ui))
                    .size(13.0),
                );
            } else {
                field(ui, "Integration secret", &mut f.token, true, "ntn_…");
                field(ui, "Database link", &mut f.database, false, "https://www.notion.so/…");
                field(ui, "Date property (optional)", &mut f.date_prop, false, "Found automatically");
                ui.label(
                    RichText::new("Make an internal integration at notion.so/profile/integrations and copy its secret. Then open your database → ••• → Connections → add the integration, and paste the database's link here.")
                        .color(weak(ui))
                        .size(13.0),
                );
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Add").clicked() {
                    submit = Some(());
                }
                if ui.add(Button::new("Cancel").frame(false)).clicked() {
                    cancel = true;
                }
            });
        }
        if cancel {
            self.cv.msg.clear();
            self.cv.form = None;
        }
        if submit.is_some() {
            let f = self.cv.form.take().unwrap_or_default();
            let named = |n: &str, d: &str| if n.trim().is_empty() { d.to_string() } else { n.trim().to_string() };
            if f.kind == "ics" {
                let url = f.url.trim().to_string();
                let lower = url.to_lowercase();
                if !(lower.starts_with("https://") || lower.starts_with("http://") || lower.starts_with("webcal://")) {
                    self.cv.msg = "Paste a link that starts with https:// or webcal://".into();
                    self.cv.form = Some(f);
                } else {
                    let d = if lower.contains("google") { "Google Calendar" } else if lower.contains("icloud") { "iCloud" } else { "Calendar" };
                    self.add_source(Source { id: crate::model::uid(), kind: "ics".into(), name: named(&f.name, d), url: Some(url), ..Default::default() });
                }
            } else if f.token.trim().is_empty() || f.database.trim().is_empty() {
                self.cv.msg = "Both the secret and the database link are needed.".into();
                self.cv.form = Some(f);
            } else {
                self.add_source(Source {
                    id: crate::model::uid(),
                    kind: "notion".into(),
                    name: named(&f.name, "Notion"),
                    token: Some(f.token.trim().into()),
                    database: Some(f.database.trim().into()),
                    date_prop: Some(f.date_prop.trim().to_string()).filter(|s| !s.is_empty()),
                    ..Default::default()
                });
            }
        }
        if !self.cv.msg.is_empty() {
            ui.label(RichText::new(&self.cv.msg).size(13.5));
        }

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Week starts on").color(weak(ui)));
            for (v, label) in [(1u32, "Monday"), (0, "Sunday")] {
                if chip(ui, self.settings.week_start == v, label).clicked() {
                    self.settings.week_start = v;
                    self.settings.ai_at = crate::time::now_ms(); // synced preference
                    changed = true;
                }
            }
        });
        ui.add_space(8.0);
        ui.label(RichText::new("Calendar style · on the desk card and wallpaper").color(weak(ui)));
        ui.horizontal_wrapped(|ui| {
            for (id, name, what) in crate::tradition::STYLES {
                if chip(ui, self.settings.cal_style == id || (self.settings.cal_style.is_empty() && id == "east"), name).on_hover_text(what).clicked() {
                    self.settings.cal_style = id.into();
                    self.settings.ai_at = crate::time::now_ms(); // synced preference
                    crate::tradition::set(id);
                    changed = true;
                }
            }
        });

        changed
    }
}
