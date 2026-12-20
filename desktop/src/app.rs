use crate::actions::{self, Undo};
use crate::ai::{self, AiEvent};
use crate::model::{data_dir, new_item, switch_kind, toggle, Doc, Kind, Note, Repeat, Store, KINDS};
use crate::settings::{Settings, ThemeChoice};
use crate::sync::{self, SyncEvent};
use crate::time::{ago, current_occurrence, fmt_due_slot, from_local, next_after, now_ms, parts, presets};
use crate::cal::{CalStore, FetchResult, Source};
use crate::wall;
use std::collections::HashSet;
use std::sync::mpsc::Sender;
use chrono::{Local, NaiveDate};
use eframe::egui::{
    self, pos2, text::LayoutJob, vec2, Align, Align2, Button, Color32, DragValue, FontFamily, FontId, Frame, Id, Key, Layout,
    Margin, Rect, RichText, Sense, Stroke, TextEdit, TextFormat, Ui, UiBuilder,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

// Segoe MDL2 Assets glyphs (ship with Windows).
const I_HOME: &str = "\u{E80F}";
const I_NOTES: &str = "\u{E70B}";
const I_AI: &str = "\u{E945}";
const I_SETTINGS: &str = "\u{E713}";
const I_ADD: &str = "\u{E710}";
const I_BACK: &str = "\u{E72B}";
const I_CLOCK: &str = "\u{E823}";
const I_PIN: &str = "\u{E718}";
const I_DELETE: &str = "\u{E74D}";
const I_SEND: &str = "\u{E724}";
const I_STOP: &str = "\u{E71A}";
const I_SEARCH: &str = "\u{E721}";
const I_CLOSE: &str = "\u{E711}";

#[path = "calview.rs"]
mod calview;
use calview::{CalView, I_CAL};

const REPEATS: [(Repeat, &str); 4] = [(Repeat::None, "Once"), (Repeat::Day, "Daily"), (Repeat::Week, "Weekly"), (Repeat::Month, "Monthly")];

#[derive(Clone, PartialEq, Debug)]
enum View {
    Home,
    Calendar,
    Notes,
    Note(String),
    Ai,
    Settings,
}

struct Picker {
    note: String,
    item: Option<String>,
    date: NaiveDate,
    hour: u32,
    minute: u32,
    repeat: Repeat,
    slot: Option<String>,
    had_due: bool,
}

#[derive(Default)]
struct Msg {
    user: bool,
    text: String,
    /// Changes the AI made in this reply, and how to undo / redo them.
    acts: Vec<String>,
    undo: Undo,
    redo: Option<Undo>,
}

impl Msg {
    fn new(user: bool, text: String) -> Self {
        Msg { user, text, ..Default::default() }
    }
    /// What the model sees of this message in later turns.
    fn history(&self) -> (bool, String) {
        let undone = if self.redo.is_some() { "undone: " } else { "" };
        let mut lines: Vec<String> = self.acts.iter().map(|a| format!("({undone}{a})")).collect();
        if !self.text.is_empty() {
            lines.push(self.text.clone());
        }
        (self.user, if lines.is_empty() { "…".into() } else { lines.join("
") })
    }
}

#[derive(Default)]
struct Chat {
    msgs: Vec<Msg>,
    input: String,
    scope: Option<String>,
    rx: Option<Receiver<AiEvent>>,
    cancel: Arc<AtomicBool>,
    error: String,
}

struct Timed {
    color: String,
    slot: Option<String>,
    text: String,
    sub: String,
    at: i64,
    late: bool,
    note: String,
    item: Option<String>,
    check: bool,
    repeating: bool,
}

/// The day's page shows three things; the rest wait behind "more".
const TODAY_MAX: usize = 3;

pub struct MemoryApp {
    ctx: egui::Context,
    store: Store,
    settings: Settings,
    view: View,
    history: Vec<View>,
    capture: String,
    search: String,
    filter: Option<Kind>,
    adding: bool,
    picker: Option<Picker>,
    palette: bool,
    pair_in: String,
    pair_msg: String,
    show_qr: bool,
    /// Home: show everything, not just today's three.
    home_more: bool,
    /// Colour picker showing all seven inks (not just the first three).
    all_inks: bool,
    /// Pencil suggestions rubbed out (kept for this run).
    rubbed: Vec<String>,
    /// When the current screen opened (it eases in).
    view_at: Instant,
    started: Instant,
    ready_marked: bool,
    update_rx: Option<Receiver<Result<Option<String>, String>>>,
    update_ready: Option<String>,
    /// What the last update check found (Settings → Updates).
    update_msg: String,
    update_next: Instant,
    crash_note: Option<String>,
    /// Google sign-in running in the browser: (refresh token, email) or an error.
    google_rx: Option<Receiver<Result<(String, String), String>>>,
    google_msg: String,
    backups: Option<Vec<(String, String)>>,
    backups_rx: Option<Receiver<Result<Backups, String>>>,
    restore_rx: Option<Receiver<Result<Vec<Note>, String>>>,
    backup_msg: String,
    confirm_delete: Option<String>,
    focus: Option<Id>,
    chat: Chat,
    models: Vec<String>,
    models_rx: Option<Receiver<Result<Vec<String>, String>>>,
    model_msg: String,
    sync_rx: Option<Receiver<SyncEvent>>,
    synced_rev: u64,
    next_sync: Instant,
    last_change: Option<Instant>,
    reminder_mark: i64,
    data_msg: String,
    cal: CalStore,
    cal_tx: Sender<(String, FetchResult)>,
    cal_rx: Receiver<(String, FetchResult)>,
    cal_fetching: HashSet<String>,
    next_cal_fetch: Instant,
    cal_synced_rev: u64,
    cv: CalView,
}

/* ---------------- small widgets ---------------- */

fn late_color(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode { Color32::from_rgb(255, 107, 107) } else { Color32::from_rgb(211, 51, 51) }
}
fn line_color(ui: &Ui) -> Color32 {
    ui.visuals().widgets.noninteractive.bg_stroke.color
}
fn weak(ui: &Ui) -> Color32 {
    ui.visuals().weak_text_color()
}
fn icon_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icons".into()))
}

/// Borderless square icon button.
fn icon_btn(ui: &mut Ui, icon: &str, tip: &str, on: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
    let v = ui.visuals();
    if on || resp.hovered() {
        ui.painter().rect_filled(rect, 8.0, v.faint_bg_color);
    }
    let c = if on || resp.hovered() { v.text_color() } else { v.weak_text_color() };
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, icon, icon_font(15.0), c);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
    resp.on_hover_text(tip)
}

/// Vermilion, for things marked important.
pub(crate) fn red(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode { Color32::from_rgb(214, 82, 62) } else { Color32::from_rgb(192, 52, 40) }
}

/// A note's dot colour on screen.
pub(crate) fn note_color(ui: &Ui, key: &str) -> Color32 {
    let dark = ui.visuals().dark_mode;
    let (l, d) = match key {
        "red" => return red(ui),
        "indigo" => ((51, 85, 140), (132, 162, 216)),
        "gold" => ((184, 134, 11), (224, 180, 67)),
        "green" => ((61, 125, 77), (116, 192, 136)),
        "teal" => ((34, 128, 140), (92, 195, 205)),
        "plum" => ((125, 66, 119), (200, 137, 192)),
        _ => return ui.visuals().text_color(),
    };
    let (r, g, b) = if dark { d } else { l };
    Color32::from_rgb(r, g, b)
}

/// A calendar's soft highlight and its stronger bar colour.
pub(crate) fn hl_colors(ui: &Ui, key: &str) -> (Color32, Color32) {
    let dark = ui.visuals().dark_mode;
    let (soft_l, soft_d, bar) = match key {
        "sage" => ((225, 235, 220), (31, 42, 29), (143, 176, 127)),
        "rose" => ((246, 223, 226), (55, 32, 42), (214, 138, 150)),
        "sand" => ((241, 231, 209), (50, 42, 27), (200, 168, 101)),
        "lilac" => ((231, 224, 243), (40, 34, 54), (160, 140, 201)),
        "mint" => ((216, 239, 233), (24, 46, 41), (111, 184, 166)),
        "peach" => ((248, 227, 213), (54, 38, 28), (224, 160, 122)),
        _ => ((221, 233, 246), (28, 42, 58), (122, 163, 212)),
    };
    let (r, g, b) = if dark { soft_d } else { soft_l };
    (Color32::from_rgb(r, g, b), Color32::from_rgb(bar.0, bar.1, bar.2))
}

/// The dot-colour button: the note's colour, a ring for plain ink.
fn color_btn(ui: &mut Ui, key: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 8.0, ui.visuals().faint_bg_color);
    }
    if key == "ink" {
        ui.painter().circle_stroke(rect.center(), 5.0, Stroke::new(1.5, if resp.hovered() { ui.visuals().text_color() } else { weak(ui) }));
    } else {
        ui.painter().circle_filled(rect.center(), 5.5, note_color(ui, key));
    }
    let tip = "Dot colour";
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
    resp.on_hover_text(tip)
}

fn chip(ui: &mut Ui, selected: bool, label: &str) -> egui::Response {
    let text = RichText::new(label).size(13.5).color(if selected { ui.visuals().text_color() } else { weak(ui) });
    let stroke = if selected { Stroke::new(1.0, ui.visuals().text_color()) } else { Stroke::new(1.0, line_color(ui)) };
    ui.add(Button::new(text).corner_radius(99.0).stroke(stroke).fill(Color32::TRANSPARENT))
}

/// Daily Drive snapshots: (file id, "yyyy-mm-dd").
type Backups = Vec<(String, String)>;

fn section(ui: &mut Ui, title: &str) {
    ui.add_space(18.0);
    ui.label(RichText::new(title.to_uppercase()).size(11.5).color(weak(ui)).extra_letter_spacing(1.0));
    ui.add_space(2.0);
}

fn due_text(ui: &Ui, t: i64, repeat: Repeat, slot: Option<&str>, late: bool) -> RichText {
    let s = format!("{}{}", fmt_due_slot(t, slot), if repeat.is_none() { "" } else { " ↻" });
    RichText::new(s).size(13.0).color(if late { late_color(ui) } else { weak(ui) })
}

/// Full-width clickable row with a hairline under it.
fn row(ui: &mut Ui, id: Id, add: impl FnOnce(&mut Ui)) -> egui::Response {
    let bg = ui.painter().add(egui::Shape::Noop);
    let inner = Frame::new().inner_margin(Margin::symmetric(6, 9)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    });
    let r = ui.interact(inner.response.rect, id, Sense::click());
    if r.hovered() {
        ui.painter().set(bg, egui::Shape::rect_filled(r.rect, 6.0, ui.visuals().faint_bg_color));
    }
    ui.painter().hline(r.rect.x_range(), r.rect.bottom(), Stroke::new(1.0, line_color(ui)));
    r
}

fn underline(ui: &Ui, r: &egui::Response) {
    let c = if r.has_focus() { ui.visuals().text_color() } else { line_color(ui) };
    ui.painter().hline(r.rect.x_range(), r.rect.bottom(), Stroke::new(1.0, c));
}

/// Minimal markdown → styled text for AI answers.
fn md_job(text: &str, ui: &Ui) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = ui.available_width();
    let fg = ui.visuals().text_color();
    let soft = ui.visuals().faint_bg_color;
    let normal = TextFormat { font_id: FontId::proportional(15.0), color: fg, line_height: Some(23.0), ..Default::default() };
    let bold = TextFormat { font_id: FontId::new(15.0, FontFamily::Name("bold".into())), ..normal.clone() };
    let code = TextFormat { font_id: FontId::monospace(13.5), background: soft, ..normal.clone() };
    let mut in_block = false;
    let mut first = true;
    for raw in text.lines() {
        if raw.trim_start().starts_with("```") {
            in_block = !in_block;
            continue;
        }
        if !first {
            job.append("\n", 0.0, normal.clone());
        }
        first = false;
        if in_block {
            job.append(raw, 0.0, code.clone());
            continue;
        }
        let mut line = raw.to_string();
        let heading = line.starts_with('#');
        if heading {
            line = line.trim_start_matches('#').trim_start().to_string();
        }
        for p in ["- ", "* "] {
            if let Some(rest) = line.trim_start().strip_prefix(p) {
                let indent = line.len() - line.trim_start().len();
                line = format!("{}• {}", " ".repeat(indent), rest);
                break;
            }
        }
        let (mut b, mut c) = (heading, false);
        let mut buf = String::new();
        let mut chars = line.chars().peekable();
        let flush = |job: &mut LayoutJob, buf: &mut String, b: bool, c: bool| {
            if !buf.is_empty() {
                job.append(buf, 0.0, if c { code.clone() } else if b { bold.clone() } else { normal.clone() });
                buf.clear();
            }
        };
        while let Some(ch) = chars.next() {
            if ch == '*' && chars.peek() == Some(&'*') && !c {
                chars.next();
                flush(&mut job, &mut buf, b, c);
                b = !b || heading;
            } else if ch == '`' {
                flush(&mut job, &mut buf, b, c);
                c = !c;
            } else {
                buf.push(ch);
            }
        }
        flush(&mut job, &mut buf, b, c);
    }
    job
}

/* ---------------- app ---------------- */

impl MemoryApp {
    pub fn new(ctx: &egui::Context) -> Self {
        let settings = Settings::load();
        if settings.wallpaper {
            wall::enable(); // make sure the background mode runs (and starts with this .exe)
        }
        let (cal_tx, cal_rx) = channel();
        let app = MemoryApp {
            ctx: ctx.clone(),
            store: Store::load(),
            settings,
            view: View::Home,
            history: vec![],
            capture: String::new(),
            search: String::new(),
            filter: None,
            adding: false,
            picker: None,
            palette: false,
            pair_in: String::new(),
            pair_msg: String::new(),
            show_qr: false,
            home_more: false,
            all_inks: false,
            rubbed: vec![],
            view_at: Instant::now(),
            started: Instant::now(),
            ready_marked: false,
            update_rx: None,
            update_ready: None,
            update_msg: String::new(),
            update_next: Instant::now() + Duration::from_secs(15),
            crash_note: crate::update::take_crash(),
            google_rx: None,
            google_msg: String::new(),
            backups: None,
            backups_rx: None,
            restore_rx: None,
            backup_msg: String::new(),
            confirm_delete: None,
            focus: None,
            chat: Chat::default(),
            models: vec![],
            models_rx: None,
            model_msg: String::new(),
            sync_rx: None,
            synced_rev: 0,
            next_sync: Instant::now() + Duration::from_millis(800),
            last_change: None,
            reminder_mark: now_ms(),
            data_msg: String::new(),
            cal: CalStore::load(),
            cal_tx,
            cal_rx,
            cal_fetching: HashSet::new(),
            next_cal_fetch: Instant::now() + Duration::from_millis(1500),
            cal_synced_rev: 0,
            cv: CalView::default(),
        };
        app.apply_theme();
        crate::tradition::set(&app.settings.cal_style);
        quick_add_hotkey(ctx.clone());
        app
    }

    fn apply_theme(&self) {
        crate::style(&self.ctx, self.settings.contrast, self.settings.accent_color());
        let z = self.settings.text_size;
        self.ctx.set_zoom_factor(if (0.8..=2.0).contains(&z) { z } else { 1.0 });
        self.ctx.set_theme(match self.settings.theme {
            ThemeChoice::System => egui::ThemePreference::System,
            ThemeChoice::Light => egui::ThemePreference::Light,
            ThemeChoice::Dark => egui::ThemePreference::Dark,
        });
    }

    fn touch(&mut self) {
        self.last_change = Some(Instant::now());
    }

    fn put(&mut self, n: Note) {
        self.store.put(n);
        self.touch();
    }

    fn navigate(&mut self, v: View) {
        if v == self.view {
            return;
        }
        self.leave_editor();
        self.view_at = Instant::now();
        let prev = std::mem::replace(&mut self.view, v);
        self.history.push(prev);
        if self.history.len() > 50 {
            self.history.remove(0);
        }
    }

    fn back(&mut self) {
        self.leave_editor();
        self.view = self.history.pop().unwrap_or(View::Notes);
        if matches!(&self.view, View::Note(id) if self.store.get(id).is_none_or(|n| n.deleted)) {
            self.view = View::Notes;
        }
    }

    /// Leaving an untouched new note discards it.
    fn leave_editor(&mut self) {
        if let View::Note(id) = &self.view {
            if self.store.get(id).is_some_and(|n| !n.deleted && n.is_empty()) {
                let id = id.clone();
                self.store.remove(&id);
            }
        }
    }

    fn open_new(&mut self, kind: Kind, title: &str) {
        let id = self.store.create(kind, title);
        self.touch();
        self.focus = Some(Id::unique(("title", &id)));
        self.adding = false;
        self.navigate(View::Note(id));
    }

    fn open_picker(&mut self, note: &str, item: Option<&str>, due: Option<i64>, repeat: Repeat, slot: Option<String>) {
        let (date, hour, minute) = parts(due.unwrap_or_else(|| presets()[2].1));
        self.picker = Some(Picker { note: note.into(), item: item.map(Into::into), date, hour, minute, repeat, slot, had_due: due.is_some() });
    }

    fn start_sync(&mut self) {
        if !self.settings.sync_on() || self.sync_rx.is_some() {
            return;
        }
        let (tx, rx) = channel();
        self.sync_rx = Some(rx);
        self.synced_rev = self.store.local_rev;
        self.cal_synced_rev = self.cal.local_rev;
        self.next_sync = Instant::now() + Duration::from_secs(120);
        let ctx = self.ctx.clone();
        sync::run(self.settings.sync_job(), self.store.notes.clone(), self.cal.sources.clone(), tx, move || ctx.request_repaint());
    }

    fn fire_reminders(&mut self) {
        let now = now_ms();
        let from = std::mem::replace(&mut self.reminder_mark, now);
        if now <= from {
            return;
        }
        let hit = |t: i64, r: Repeat| {
            let o = current_occurrence(t, r, now);
            o > from && o <= now
        };
        let mut toasts: Vec<(String, String)> = vec![];
        for n in self.store.live() {
            if n.due.is_some_and(|d| hit(d, n.repeat)) {
                let body: String = n.body.chars().take(120).collect();
                toasts.push((n.display_title().into(), if body.is_empty() { "Reminder".into() } else { body }));
            }
            for it in n.items.iter().filter(|i| !i.done) {
                if it.due.is_some_and(|d| hit(d, it.repeat)) {
                    toasts.push((if it.text.is_empty() { "Reminder".into() } else { it.text.clone() }, n.display_title().into()));
                }
            }
        }
        for (title, body) in toasts {
            std::thread::spawn(move || {
                let _ = notify_rust::Notification::new().appname("Memory").summary(&title).body(&body).show();
            });
        }
    }

    fn import(&mut self, path: &std::path::Path) {
        self.data_msg = match std::fs::read(path).ok().and_then(|b| serde_json::from_slice::<Doc>(&b).ok()) {
            Some(d) => {
                let n = self.store.merge(d.notes);
                self.store.local_rev += 1; // push imported notes on next sync
                self.touch();
                format!("Imported {n} note{}.", if n == 1 { "" } else { "s" })
            }
            None => "That file is not a Memory backup.".into(),
        };
    }

    fn export(&mut self) {
        let dir = std::env::var_os("USERPROFILE").map(|p| std::path::PathBuf::from(p).join("Documents")).filter(|p| p.exists()).unwrap_or_else(data_dir);
        let path = dir.join(format!("memory-backup-{}.json", Local::now().format("%Y-%m-%d")));
        let doc = Doc { v: 1, notes: self.store.notes.clone() };
        self.data_msg = match serde_json::to_vec(&doc).map_err(|e| e.to_string()).and_then(|b| std::fs::write(&path, b).map_err(|e| e.to_string())) {
            Ok(()) => format!("Saved to {}", path.display()),
            Err(e) => format!("Export failed: {e}"),
        };
    }

    /* ---------------- views ---------------- */

    fn nav(&mut self, ui: &mut Ui, narrow: bool) {
        for (v, icon, label) in [(View::Home, I_HOME, "Home"), (View::Calendar, I_CAL, "Calendar"), (View::Notes, I_NOTES, "Notes"), (View::Ai, I_AI, "AI"), (View::Settings, I_SETTINGS, "Settings")] {
            let active = matches!((&self.view, &v), (View::Note(_), View::Notes)) || self.view == v;
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
            let vis = ui.visuals();
            if active || resp.hovered() {
                ui.painter().rect_filled(rect, 8.0, vis.faint_bg_color);
            }
            let c = if active || resp.hovered() { vis.text_color() } else { vis.weak_text_color() };
            let ix = if narrow { rect.center().x } else { rect.left() + 18.0 };
            ui.painter().text(pos2(ix, rect.center().y), Align2::CENTER_CENTER, icon, icon_font(16.0), c);
            if !narrow {
                ui.painter().text(rect.left_center() + vec2(40.0, 0.0), Align2::LEFT_CENTER, label, FontId::proportional(15.0), c);
            }
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
            let resp = if narrow { resp.on_hover_text(label) } else { resp };
            if resp.clicked() {
                self.history.clear();
                self.navigate(v);
            }
            ui.add_space(2.0);
        }
        if let Some(v) = self.update_ready.clone() {
            ui.add_space(10.0);
            let label = if narrow { "↻".to_string() } else { format!("Restart for {v}") };
            if ui.add(Button::new(RichText::new(label).size(13.0)).corner_radius(999.0)).on_hover_text(format!("Memory {v} is installed. Restart to use it.")).clicked() {
                self.store.save();
                self.settings.save();
                crate::update::restart();
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn note_row(&mut self, ui: &mut Ui, n: &Note) {
        let r = row(ui, Id::unique(("row", &n.id)), |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width() - 150.0);
                    let title = if n.title.trim().is_empty() { RichText::new("Untitled").color(weak(ui)) } else { RichText::new(&n.title) };
                    let l = ui.add(egui::Label::new(title).truncate().selectable(false));
                    if n.color_key() != "ink" {
                        ui.painter().circle_filled(pos2(l.rect.left() - 9.0, l.rect.center().y), 3.0, note_color(ui, n.color_key()));
                    }
                    let p = n.preview();
                    if !p.is_empty() {
                        ui.add(egui::Label::new(RichText::new(p).size(13.5).color(weak(ui))).truncate().selectable(false));
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some(d) = n.due {
                        ui.label(due_text(ui, d, n.repeat, n.slot.as_deref(), n.repeat.is_none() && d < now_ms()));
                    }
                });
            });
        });
        if r.clicked() {
            self.navigate(View::Note(n.id.clone()));
        }
    }

    /// One to-do on Home, with a pencilled suggestion when it's over an hour late.
    fn timed_row(&mut self, ui: &mut Ui, t: &Timed, now: i64) {
        Frame::new().inner_margin(Margin::symmetric(6, 7)).show(ui, |ui| {
            ui.horizontal(|ui| {
                if t.check {
                    let mut done = false;
                    if ui.checkbox(&mut done, "").changed() {
                        self.store.toggle_item(&t.note, t.item.as_deref().unwrap_or_default());
                        self.touch();
                    }
                } else {
                    let (rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                    ui.painter().circle_filled(rect.center(), 3.0, if t.color == "ink" { weak(ui) } else { note_color(ui, &t.color) });
                }
                let mut job = LayoutJob::default();
                job.append(&t.text, 0.0, TextFormat { font_id: FontId::proportional(15.0), color: ui.visuals().text_color(), ..Default::default() });
                if !t.sub.is_empty() {
                    job.append(&format!("  ·  {}", t.sub), 0.0, TextFormat { font_id: FontId::proportional(14.0), color: weak(ui), ..Default::default() });
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(due_text(ui, t.at, Repeat::None, t.slot.as_deref(), t.late));
                    let l = ui.add(egui::Label::new(job).truncate().sense(Sense::click()).selectable(false));
                    if l.clicked() {
                        self.navigate(View::Note(t.note.clone()));
                    }
                    ui.add_space(ui.available_width());
                });
            });
        });
        let key = format!("{}:{}", t.item.as_deref().unwrap_or(&t.note), t.at);
        if t.late && !t.repeating && now - t.at > 3_600_000 && !self.rubbed.contains(&key) {
            // pencil: quiet, italic, kept or rubbed out with one click
            ui.horizontal(|ui| {
                ui.add_space(30.0);
                ui.label(RichText::new("move to tomorrow morning?").italics().size(13.0).color(weak(ui)));
                let link = |ui: &mut Ui, s: &str| ui.add(egui::Label::new(RichText::new(s).size(12.0).color(weak(ui)).underline()).sense(Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
                if link(ui, "keep") {
                    self.reschedule_tomorrow(t);
                }
                if link(ui, "rub out") {
                    self.rubbed.push(key.clone());
                }
            });
        }
        let r = ui.min_rect();
        ui.painter().hline(r.x_range(), ui.cursor().top() - 3.0, Stroke::new(1.0, line_color(ui)));
    }

    fn reschedule_tomorrow(&mut self, t: &Timed) {
        let Some(mut n) = self.store.get(&t.note).cloned() else { return };
        let when = crate::actions::at_slot(now_ms() + 86_400_000, "morning");
        match &t.item {
            Some(id) => {
                if let Some(it) = n.items.iter_mut().find(|i| &i.id == id) {
                    it.due = Some(when);
                    it.slot = Some("morning".into());
                }
            }
            None => {
                n.due = Some(when);
                n.slot = Some("morning".into());
            }
        }
        self.store.put(n);
        self.touch();
    }

    /// Every note as plain text (Markdown) in Documents: readable anywhere, forever.
    fn export_text(&mut self) {
        let dir = std::env::var_os("USERPROFILE").map(|p| std::path::PathBuf::from(p).join("Documents")).filter(|p| p.exists()).unwrap_or_else(data_dir);
        let path = dir.join(format!("memory-notes-{}.md", Local::now().format("%Y-%m-%d")));
        let fmt = |t: i64| chrono::DateTime::from_timestamp_millis(t).map(|d| d.with_timezone(&Local).format("%-d %b %Y %H:%M").to_string()).unwrap_or_default();
        let mut out = format!("# Memory notes\nExported {}\n\n", Local::now().format("%-d %b %Y %H:%M"));
        for n in self.store.live() {
            out += &format!("## {}\n", if n.title.trim().is_empty() { "Untitled" } else { &n.title });
            let mut meta = vec![];
            if let Some(d) = n.due {
                meta.push(format!("Due {}", fmt(d)));
            }
            if n.pinned {
                meta.push("Pinned".into());
            }
            if n.spare {
                meta.push("Spare".into());
            }
            if !meta.is_empty() {
                out += &format!("_{}_\n", meta.join(" · "));
            }
            if !n.body.trim().is_empty() {
                out += &format!("\n{}\n", n.body.trim());
            }
            for it in n.items.iter().filter(|i| !i.text.trim().is_empty()) {
                out += &format!("- [{}] {}{}\n", if it.done { "x" } else { " " }, it.text, it.due.map(|d| format!(" ({})", fmt(d))).unwrap_or_default());
            }
            out += "\n";
        }
        self.data_msg = match std::fs::write(&path, out) {
            Ok(()) => format!("Saved to {}", path.display()),
            Err(e) => format!("Export failed: {e}"),
        };
    }

    fn home(&mut self, ui: &mut Ui) {
        ui.label(RichText::new(Local::now().format("%A, %B %-d").to_string()).heading());
        if self.settings.sync_on() {
            // a quiet mark that sync is alive
            ui.horizontal(|ui| {
                let err = !self.settings.sync_error.is_empty();
                let (rect, _) = ui.allocate_exact_size(vec2(8.0, 14.0), Sense::hover());
                ui.painter().circle_filled(rect.center(), 3.0, if err { late_color(ui) } else { note_color(ui, "green").gamma_multiply(0.75) });
                let txt = if err { "not synced".to_string() } else if self.settings.last_sync > 0 { format!("synced {}", ago(self.settings.last_sync)) } else { "syncing…".into() };
                let l = ui.label(RichText::new(txt).size(12.0).color(weak(ui)));
                if err {
                    l.on_hover_text(&self.settings.sync_error);
                }
            });
        }
        ui.add_space(8.0);
        let r = ui.add(
            TextEdit::singleline(&mut self.capture)
                .hint_text("Capture a thought…")
                .frame(Frame::NONE)
                .font(FontId::proportional(17.0))
                .desired_width(f32::INFINITY)
                .margin(vec2(0.0, 10.0)),
        );
        underline(ui, &r);
        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            let t = self.capture.trim().to_string();
            if !t.is_empty() {
                self.store.create(Kind::Note, &t);
                self.touch();
                self.capture.clear();
            }
            r.request_focus();
        }

        let now = now_ms();
        let notes: Vec<Note> = self.store.live().into_iter().cloned().collect();
        let mut timed: Vec<Timed> = vec![];
        for n in &notes {
            if let Some(d) = n.due {
                let at = if !n.repeat.is_none() && d < now { next_after(d, n.repeat, now) } else { d };
                timed.push(Timed { color: n.color_key().into(), slot: n.slot.clone(), text: n.display_title().into(), sub: String::new(), at, late: at < now, note: n.id.clone(), item: None, check: false, repeating: !n.repeat.is_none() });
            }
            for it in n.items.iter().filter(|i| !i.done) {
                if let Some(d) = it.due {
                    timed.push(Timed {
                        color: n.color_key().into(),
                        slot: it.slot.clone(),
                        text: if it.text.is_empty() { "…".into() } else { it.text.clone() },
                        sub: n.title.clone(),
                        at: d,
                        late: d < now,
                        note: n.id.clone(),
                        item: Some(it.id.clone()),
                        check: n.kind == Kind::Check,
                        repeating: !it.repeat.is_none(),
                    });
                }
            }
        }
        timed.retain(|t| t.at < now + 14 * 86_400_000);
        timed.sort_by_key(|t| t.at);
        timed.truncate(30);

        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            let end = Local::now().date_naive().and_hms_opt(23, 59, 59).and_then(|d| d.and_local_timezone(Local).single()).map(|d| d.timestamp_millis()).unwrap_or(now);
            let (today, later): (Vec<&Timed>, Vec<&Timed>) = timed.iter().partition(|t| t.at <= end);
            section(ui, "Today");
            if today.is_empty() {
                ui.label(RichText::new("Nothing due today.").color(weak(ui)));
            }
            let shown = if self.home_more { today.len() } else { today.len().min(TODAY_MAX) };
            for t in &today[..shown] {
                self.timed_row(ui, t, now);
            }
            if self.home_more && !later.is_empty() {
                ui.add_space(10.0);
                section(ui, "Next two weeks");
                for t in &later {
                    self.timed_row(ui, t, now);
                }
            }
            let hidden = today.len() - shown;
            if !self.home_more && (hidden > 0 || !later.is_empty()) {
                let parts: Vec<String> = [(hidden > 0).then(|| format!("{hidden} more today")), (!later.is_empty()).then(|| format!("{} later", later.len()))].into_iter().flatten().collect();
                if ui.add(egui::Label::new(RichText::new(parts.join(" · ")).size(13.0).color(weak(ui))).sense(Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.home_more = true;
                }
            }
            let spare: Vec<&Note> = notes.iter().filter(|n| n.spare).collect();
            if !spare.is_empty() {
                section(ui, "Spare");
                for n in spare {
                    self.note_row(ui, n);
                }
            }
            let pinned: Vec<&Note> = notes.iter().filter(|n| n.pinned).collect();
            if !pinned.is_empty() {
                section(ui, "Pinned");
                for n in pinned {
                    self.note_row(ui, n);
                }
            }
            let recent: Vec<&Note> = notes.iter().filter(|n| !n.pinned).take(5).collect();
            if !recent.is_empty() {
                section(ui, "Recent");
                for n in recent {
                    self.note_row(ui, n);
                }
            }
            if notes.is_empty() {
                ui.add_space(40.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("Nothing yet. Capture a thought above, or").color(weak(ui)));
                    if ui.link("start a list").clicked() {
                        self.open_new(Kind::Check, "");
                    }
                });
            }
        });
    }

    fn notes(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new(I_SEARCH).font(icon_font(14.0)).color(weak(ui)));
            let r = ui.add(TextEdit::singleline(&mut self.search).id(Id::unique("notes-search")).hint_text("Search").frame(Frame::NONE).desired_width(ui.available_width() - 44.0).margin(vec2(0.0, 8.0)));
            if icon_btn(ui, if self.adding { I_CLOSE } else { I_ADD }, "New note", self.adding).clicked() {
                self.adding = !self.adding;
            }
            let _ = r;
        });
        let r = ui.min_rect();
        ui.painter().hline(r.x_range(), ui.cursor().top(), Stroke::new(1.0, line_color(ui)));
        ui.add_space(10.0);
        let private = self.store.private_count();
        if private > 0 && self.search.is_empty() {
            ui.label(RichText::new(format!("{private} private note{} · encrypted. Open them in Memory on your phone or Chromebook", if private == 1 { "" } else { "s" })).small().color(weak(ui)));
            ui.add_space(6.0);
        }
        ui.horizontal_wrapped(|ui| {
            if self.adding {
                ui.label(RichText::new("New:").color(weak(ui)));
                for (k, label) in KINDS {
                    if chip(ui, false, label).clicked() {
                        self.open_new(k, "");
                    }
                }
            } else {
                if chip(ui, self.filter.is_none(), "All").clicked() {
                    self.filter = None;
                }
                for (k, label) in KINDS {
                    if chip(ui, self.filter == Some(k), label).clicked() {
                        self.filter = Some(k);
                    }
                }
            }
        });
        ui.add_space(6.0);
        let needle = self.search.trim().to_lowercase();
        let shown: Vec<Note> = self
            .store
            .live()
            .into_iter()
            .filter(|n| self.filter.is_none_or(|k| n.kind == k))
            .filter(|n| {
                needle.is_empty()
                    || format!("{}\n{}\n{}", n.title, n.body, n.items.iter().map(|i| i.text.as_str()).collect::<Vec<_>>().join("\n"))
                        .to_lowercase()
                        .contains(&needle)
            })
            .cloned()
            .collect();
        let total = self.store.live().len();
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            for n in &shown {
                self.note_row(ui, n);
            }
            if shown.is_empty() {
                ui.add_space(40.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(if total > 0 { "No matches." } else { "No notes yet. Click + to create one." }).color(weak(ui)));
                });
            }
        });
    }

    fn editor(&mut self, ui: &mut Ui, id: &str) {
        let Some(orig) = self.store.get(id).filter(|n| !n.deleted).cloned() else {
            ui.label("Note not found.");
            return;
        };
        let mut n = orig.clone();
        let now = now_ms();

        // Header
        ui.horizontal(|ui| {
            if icon_btn(ui, I_BACK, "Back", false).clicked() {
                self.back();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_btn(ui, I_DELETE, "Delete", false).clicked() {
                    self.confirm_delete = Some(n.id.clone());
                }
                if icon_btn(ui, I_PIN, if n.pinned { "Unpin" } else { "Pin" }, n.pinned).clicked() {
                    n.pinned = !n.pinned;
                }
                if color_btn(ui, n.color_key()).clicked() {
                    self.palette = !self.palette;
                }
                if icon_btn(ui, I_CLOCK, "Remind me", false).clicked() {
                    self.open_picker(&n.id, None, n.due, n.repeat, n.slot.clone());
                }
                if let Some(d) = n.due {
                    let late = n.repeat.is_none() && d < now;
                    if ui.add(Button::new(due_text(ui, d, n.repeat, n.slot.as_deref(), late)).frame(false)).clicked() {
                        self.open_picker(&n.id, None, n.due, n.repeat, n.slot.clone());
                    }
                }
            });
        });
        if !matches!(&self.view, View::Note(v) if v == id) {
            return; // navigated back
        }
        if self.palette {
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    // three inks to start with; the rest one click away
                    let basic = ["ink", "red", "indigo"];
                    let all = self.all_inks || !basic.contains(&n.color_key());
                    if !all {
                        let (rect, r) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
                        ui.painter().circle_stroke(rect.center(), 8.0, Stroke::new(1.0, line_color(ui)));
                        ui.painter().text(rect.center(), Align2::CENTER_CENTER, "+", FontId::proportional(14.0), weak(ui));
                        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "More colours"));
                        if r.on_hover_text("More colours").clicked() {
                            self.all_inks = true;
                        }
                    }
                    for (key, label) in crate::model::COLORS.iter().rev().filter(|(k, _)| all || basic.contains(k)) {
                        let (rect, r) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
                        let on = n.color_key() == *key;
                        if on {
                            ui.painter().circle_stroke(rect.center(), 11.0, Stroke::new(1.5, ui.visuals().text_color()));
                        }
                        ui.painter().circle_filled(rect.center(), if r.hovered() { 8.0 } else { 7.0 }, note_color(ui, key));
                        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, *label));
                        if r.on_hover_text(*label).clicked() {
                            n.set_color(key);
                            self.palette = false;
                        }
                    }
                    ui.label(RichText::new("Dot colour (red = important)").size(12.5).color(weak(ui)));
                });
            });
        }
        ui.add_space(6.0);

        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            // Title
            let title_id = Id::unique(("title", &n.id));
            let r = ui.add(
                TextEdit::singleline(&mut n.title)
                    .id(title_id)
                    .hint_text("Title")
                    .frame(Frame::NONE)
                    .font(FontId::new(26.0, FontFamily::Name("bold".into())))
                    .desired_width(f32::INFINITY)
                    .margin(vec2(0.0, 4.0)),
            );
            if self.focus == Some(title_id) {
                r.request_focus();
                self.focus = None;
            }
            let title_enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));

            // Type switcher, Spare, event link
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                for (k, label) in KINDS {
                    if chip(ui, n.kind == k, label).clicked() {
                        switch_kind(&mut n, k);
                    }
                }
                ui.add_space(10.0);
                if chip(ui, n.spare, if n.spare { "✓ Spare" } else { "+ Spare" }).on_hover_text("Someday: on the Spare list, no date needed").clicked() {
                    n.spare = !n.spare;
                }
                if let Some(ev) = &n.event {
                    let (soft, _) = hl_colors(ui, self.cal.hl_of(&ev.src));
                    Frame::new().fill(soft).corner_radius(99.0).inner_margin(Margin::symmetric(10, 4)).show(ui, |ui| {
                        ui.label(RichText::new(format!("✎ {} · {}", ev.title, crate::time::local(ev.start).format("%a %-d %b"))).size(13.0).color(weak(ui)));
                    });
                }
            });
            ui.add_space(10.0);

            let is_list = n.kind != Kind::Note;
            let body_id = Id::unique(("body", &n.id));
            if !is_list || !n.body.is_empty() {
                let r = ui.add(
                    TextEdit::multiline(&mut n.body)
                        .id(body_id)
                        .hint_text("Write…")
                        .frame(Frame::NONE)
                        .desired_width(f32::INFINITY)
                        .desired_rows(if is_list { 2 } else { 16 })
                        .font(FontId::proportional(15.5)),
                );
                if self.focus == Some(body_id) {
                    r.request_focus();
                    self.focus = None;
                }
            }
            if title_enter {
                if !is_list {
                    self.focus = Some(body_id);
                } else {
                    if n.items.is_empty() {
                        n.items.push(new_item());
                    }
                    self.focus = Some(Id::unique(("item", &n.items[0].id)));
                }
            }

            if is_list {
                enum Op {
                    Insert(usize),
                    Remove(usize),
                    Focus(usize),
                    Toggle(usize),
                    Pick(usize),
                }
                let mut ops: Vec<Op> = vec![];
                let count = n.items.len();
                for (i, it) in n.items.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.set_min_height(32.0);
                        match n.kind {
                            Kind::Check => {
                                let mut d = it.done;
                                if ui.checkbox(&mut d, "").changed() {
                                    ops.push(Op::Toggle(i));
                                }
                            }
                            Kind::Number => {
                                ui.add_sized([22.0, 20.0], egui::Label::new(RichText::new(format!("{}.", i + 1)).color(weak(ui))));
                            }
                            _ => {
                                ui.add_sized([22.0, 20.0], egui::Label::new(RichText::new("•").color(weak(ui))));
                            }
                        }
                        let tid = Id::unique(("item", &it.id));
                        let was_empty = it.text.is_empty();
                        let mut te = TextEdit::singleline(&mut it.text).id(tid).hint_text("List item").frame(Frame::NONE).desired_width(ui.available_width() - 150.0);
                        if it.done {
                            te = te.text_color(weak(ui));
                        }
                        let r = ui.add(te);
                        if self.focus == Some(tid) {
                            r.request_focus();
                            self.focus = None;
                        }
                        let (enter, bksp, up, down) =
                            ui.input(|inp| (inp.key_pressed(Key::Enter), inp.key_pressed(Key::Backspace), inp.key_pressed(Key::ArrowUp), inp.key_pressed(Key::ArrowDown)));
                        if r.lost_focus() && enter {
                            ops.push(Op::Insert(i + 1));
                        } else if r.has_focus() && was_empty && bksp {
                            ops.push(Op::Remove(i));
                        } else if r.has_focus() && up && i > 0 {
                            ops.push(Op::Focus(i - 1));
                        } else if r.has_focus() && down && i + 1 < count {
                            ops.push(Op::Focus(i + 1));
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| match it.due {
                            Some(d) => {
                                if ui.add(Button::new(due_text(ui, d, it.repeat, it.slot.as_deref(), !it.done && d < now)).frame(false)).clicked() {
                                    ops.push(Op::Pick(i));
                                }
                            }
                            None => {
                                let row_hot = ui.rect_contains_pointer(ui.max_rect().expand2(vec2(600.0, 0.0))) || r.has_focus();
                                if row_hot && icon_btn(ui, I_CLOCK, "Remind me", false).clicked() {
                                    ops.push(Op::Pick(i));
                                }
                            }
                        });
                    });
                }
                for op in ops {
                    match op {
                        Op::Insert(at) => {
                            let it = new_item();
                            self.focus = Some(Id::unique(("item", &it.id)));
                            n.items.insert(at.min(n.items.len()), it);
                        }
                        Op::Remove(at) => {
                            n.items.remove(at);
                            if let Some(p) = n.items.get(at.saturating_sub(1)) {
                                self.focus = Some(Id::unique(("item", &p.id)));
                            }
                        }
                        Op::Focus(at) => self.focus = Some(Id::unique(("item", &n.items[at].id))),
                        Op::Toggle(at) => toggle(&mut n.items[at]),
                        Op::Pick(at) => {
                            let it = &n.items[at];
                            self.open_picker(&n.id, Some(&it.id), it.due, it.repeat, it.slot.clone());
                        }
                    }
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("+ Add item").clicked() {
                        let it = new_item();
                        self.focus = Some(Id::unique(("item", &it.id)));
                        n.items.push(it);
                    }
                    let done = n.items.iter().filter(|i| i.done).count();
                    if done > 0 && ui.add(Button::new(RichText::new(format!("Clear {done} done")).color(weak(ui))).frame(false)).clicked() {
                        n.items.retain(|i| !i.done);
                    }
                });
            }
        });

        if n != orig {
            self.put(n);
        }
    }

    fn ai(&mut self, ui: &mut Ui) {
        if self.settings.gemini_key.is_empty() {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("Add your Gemini API key in Settings to ask questions about your notes.").color(weak(ui)));
                ui.add_space(8.0);
                if ui.button("Open Settings").clicked() {
                    self.navigate(View::Settings);
                }
            });
            return;
        }
        let notes: Vec<Note> = self.store.live().into_iter().cloned().collect();
        ui.horizontal(|ui| {
            let label = match &self.chat.scope {
                Some(id) => notes.iter().find(|n| &n.id == id).map(|n| n.display_title().to_string()).unwrap_or_else(|| "All notes".into()),
                None => format!("All notes ({})", notes.len()),
            };
            egui::ComboBox::from_id_salt("scope").selected_text(label).width(260.0).show_ui(ui, |ui| {
                ui.selectable_value(&mut self.chat.scope, None, format!("All notes ({})", notes.len()));
                for n in &notes {
                    ui.selectable_value(&mut self.chat.scope, Some(n.id.clone()), n.display_title());
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !self.chat.msgs.is_empty() && ui.add(Button::new(RichText::new("Clear").color(weak(ui))).frame(false)).clicked() {
                    self.chat.cancel.store(true, Ordering::Relaxed);
                    self.chat = Chat { scope: self.chat.scope.take(), ..Default::default() };
                }
            });
        });

        let busy = self.chat.rx.is_some();
        let mut send = false;
        egui::Panel::bottom("ask").resizable(false).show_separator_line(false).frame(Frame::new().inner_margin(Margin { left: 0, right: 0, top: 8, bottom: 16 })).show(ui, |ui| {
            Frame::new().stroke(Stroke::new(1.0, line_color(ui))).corner_radius(14.0).inner_margin(Margin { left: 14, right: 6, top: 6, bottom: 6 }).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let r = ui.add(
                        TextEdit::multiline(&mut self.chat.input)
                            .id(Id::unique("ask"))
                            .hint_text("Ask or tell me what to do…")
                            .frame(Frame::NONE)
                            .desired_rows(1)
                            .desired_width(ui.available_width() - 40.0)
                            .return_key(Some(egui::KeyboardShortcut::new(egui::Modifiers::SHIFT, Key::Enter))),
                    );
                    if r.has_focus() && ui.input(|i| i.key_pressed(Key::Enter) && !i.modifiers.shift) {
                        send = true;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Max), |ui| {
                        if busy {
                            if icon_btn(ui, I_STOP, "Stop", false).clicked() {
                                self.chat.cancel.store(true, Ordering::Relaxed);
                            }
                        } else if icon_btn(ui, I_SEND, "Send (Enter)", false).clicked() {
                            send = true;
                        }
                    });
                });
            });
        });

        egui::ScrollArea::vertical().auto_shrink([false; 2]).stick_to_bottom(true).show(ui, |ui| {
            ui.add_space(12.0);
            if self.chat.msgs.is_empty() {
                ui.add_space(40.0);
                ui.vertical_centered(|ui| ui.label(RichText::new("Ask about your notes, or tell me what to change.").color(weak(ui))));
            }
            let w = ui.available_width();
            let last = self.chat.msgs.len().saturating_sub(1);
            let mut toggle_undo = None;
            for (i, m) in self.chat.msgs.iter().enumerate() {
                let text = &m.text;
                if !m.acts.is_empty() {
                    let undone = m.redo.is_some();
                    let top = ui.cursor().top();
                    ui.horizontal(|ui| {
                        ui.add_space(12.0);
                        ui.vertical(|ui| {
                            for a in &m.acts {
                                let mut t = RichText::new(format!("✓ {a}")).color(weak(ui)).size(14.0);
                                if undone {
                                    t = t.strikethrough();
                                }
                                ui.label(t);
                            }
                            let label = RichText::new(if undone { "Redo" } else { "Undo" }).underline().color(weak(ui)).size(13.0);
                            if (!busy || i < last) && ui.add(Button::new(label).frame(false)).clicked() {
                                toggle_undo = Some(i);
                            }
                        });
                    });
                    let x = ui.min_rect().left() + 1.0;
                    ui.painter().vline(x, top..=ui.cursor().top(), Stroke::new(2.0, line_color(ui)));
                    ui.add_space(4.0);
                    if text.is_empty() {
                        ui.add_space(8.0);
                        continue;
                    }
                }
                if m.user {
                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                        Frame::new().fill(ui.visuals().faint_bg_color).corner_radius(14.0).inner_margin(Margin::symmetric(14, 8)).show(ui, |ui| {
                            ui.set_max_width(w * 0.8);
                            ui.label(text);
                        });
                    });
                } else if text.is_empty() {
                    ui.label(RichText::new("…").color(weak(ui)));
                } else {
                    let job = md_job(text, ui);
                    ui.add(egui::Label::new(job).selectable(true));
                }
                ui.add_space(12.0);
            }
            if !self.chat.error.is_empty() {
                ui.label(RichText::new(&self.chat.error).color(late_color(ui)).size(13.5));
            }
            if let Some(i) = toggle_undo {
                let m = &mut self.chat.msgs[i];
                match m.redo.take() {
                    Some(redo) => m.undo = actions::revert(&mut self.store, &redo),
                    None => m.redo = Some(actions::revert(&mut self.store, &m.undo)),
                }
                self.touch();
            }
        });

        let text = self.chat.input.trim().to_string();
        if send && !busy && !text.is_empty() {
            self.chat.input.clear();
            self.chat.error.clear();
            self.chat.msgs.push(Msg::new(true, text));
            let history = self.chat.msgs.iter().map(Msg::history).collect();
            self.chat.msgs.push(Msg::new(false, String::new()));
            let scoped: Vec<&Note> = match &self.chat.scope {
                Some(id) => notes.iter().filter(|n| &n.id == id).collect(),
                None => notes.iter().collect(),
            };
            let (tx, rx) = channel();
            self.chat.rx = Some(rx);
            self.chat.cancel = Arc::new(AtomicBool::new(false));
            let ctx = self.ctx.clone();
            let scoped: Vec<&Note> = scoped.into_iter().filter(|n| n.id != actions::ABOUT_ID).collect();
            let events = if self.chat.scope.is_some() { String::new() } else { self.cal.events_text(56) };
            ai::ask(
                self.settings.gemini_key.clone(),
                self.settings.model.clone(),
                ai::notes_to_text(&scoped),
                actions::about_text(&self.store),
                events,
                history,
                tx,
                self.chat.cancel.clone(),
                move || ctx.request_repaint(),
            );
        }
    }

    fn settings_view(&mut self, ui: &mut Ui) {
        let mut changed = false;
        let ai_before = (self.settings.gemini_key.clone(), self.settings.model.clone());
        let field = |ui: &mut Ui, label: &str, value: &mut String, secret: bool, hint: &str| -> bool {
            ui.label(RichText::new(label).size(13.0).color(weak(ui)));
            let r = ui.add(TextEdit::singleline(value).password(secret).hint_text(hint).frame(Frame::NONE).desired_width(f32::INFINITY).margin(vec2(0.0, 6.0)));
            underline(ui, &r);
            ui.add_space(8.0);
            r.changed()
        };
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            section(ui, "Appearance");
            ui.horizontal(|ui| {
                for (t, label) in [(ThemeChoice::System, "System"), (ThemeChoice::Light, "Light"), (ThemeChoice::Dark, "Dark")] {
                    if chip(ui, self.settings.theme == t, label).clicked() {
                        self.settings.theme = t;
                        self.settings.ai_at = now_ms(); // synced preference: newest wins across devices
                        self.apply_theme();
                        changed = true;
                    }
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Text size").color(weak(ui)));
                for (z, label) in [(1.0f32, "Normal"), (1.15, "Large"), (1.3, "Larger")] {
                    if chip(ui, (self.settings.text_size - z).abs() < 0.01, label).clicked() {
                        self.settings.text_size = z;
                        self.apply_theme();
                        changed = true;
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Button colour").color(weak(ui)));
                for (name, hex) in [("Ink", ""), ("Red", "#c0342a"), ("Indigo", "#33558c"), ("Teal", "#22808c"), ("Green", "#3d7d4d"), ("Gold", "#b8860b"), ("Plum", "#7d4277")] {
                    let on = self.settings.accent.eq_ignore_ascii_case(hex);
                    let fill = if hex.is_empty() { ui.visuals().strong_text_color() } else { Settings { accent: hex.into(), ..Default::default() }.accent_color().unwrap_or_default() };
                    let (r, resp) = ui.allocate_exact_size(vec2(24.0, 24.0), egui::Sense::click());
                    ui.painter().circle_filled(r.center(), 10.0, fill);
                    if on {
                        ui.painter().circle_stroke(r.center(), 12.0, egui::Stroke::new(1.5, ui.visuals().strong_text_color()));
                    }
                    if resp.on_hover_text(name).clicked() {
                        self.settings.accent = hex.into();
                        self.settings.ai_at = now_ms(); // synced preference
                        self.apply_theme();
                        changed = true;
                    }
                }
                // any colour
                let mut c = self.settings.accent_color().unwrap_or(egui::Color32::from_rgb(192, 52, 42));
                if egui::color_picker::color_edit_button_srgba(ui, &mut c, egui::color_picker::Alpha::Opaque).on_hover_text("Pick any colour").changed() {
                    self.settings.accent = format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b());
                    self.settings.ai_at = now_ms();
                    self.apply_theme();
                    changed = true;
                }
            });
            if ui.checkbox(&mut self.settings.contrast, "High contrast").changed() {
                self.apply_theme();
                changed = true;
            }
            ui.label(RichText::new("Shortcuts: Ctrl+Alt+M new note from anywhere · Ctrl+N new note · Ctrl+K search · Ctrl+1–5 switch pages · Esc back").small().color(weak(ui)));

            changed |= self.calendar_settings(ui);

            section(ui, "AI · Gemini");
            changed |= field(ui, "API key", &mut self.settings.gemini_key, true, "From aistudio.google.com/apikey");
            changed |= field(ui, "Model", &mut self.settings.model, false, "gemini-flash-latest");
            ui.horizontal_wrapped(|ui| {
                let loading = self.models_rx.is_some();
                if ui.add_enabled(!self.settings.gemini_key.is_empty() && !loading, Button::new(if loading { "Checking…" } else { "Test key & load models" })).clicked() {
                    let (tx, rx) = channel();
                    self.models_rx = Some(rx);
                    let key = self.settings.gemini_key.clone();
                    let ctx = self.ctx.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(ai::list_models(&key));
                        ctx.request_repaint();
                    });
                }
                if !self.models.is_empty() {
                    egui::ComboBox::from_id_salt("models").selected_text("Pick a model").show_ui(ui, |ui| {
                        for m in &self.models {
                            if ui.selectable_label(self.settings.model == *m, m).clicked() {
                                self.settings.model = m.clone();
                                changed = true;
                            }
                        }
                    });
                }
                ui.label(RichText::new(&self.model_msg).color(weak(ui)));
            });

            section(ui, "Sync");
            if crate::settings::locked::LOST.load(std::sync::atomic::Ordering::Relaxed) {
                ui.label(RichText::new("Windows couldn't unlock the keys Memory saved on this PC (this happens when the Windows password is reset by someone else). Sign in to sync again to get your Gemini key back, or paste it under AI · Gemini.").color(late_color(ui)).size(13.5));
                ui.add_space(4.0);
            }
            if self.settings.google() {
                ui.horizontal(|ui| {
                    ui.label("Signed in with Google");
                    if !self.settings.google_email.is_empty() {
                        ui.label(RichText::new(format!("· {}", self.settings.google_email)).color(weak(ui)));
                    }
                });
                if ui.button("Sign out").clicked() {
                    let refresh = self.settings.google_refresh();
                    std::thread::spawn(move || crate::google::revoke(&refresh));
                    self.settings.google_token.clear();
                    self.settings.google_email.clear();
                    self.settings.sync_error.clear();
                    self.backups = None;
                    changed = true;
                }
            } else {
                ui.label(RichText::new("Your notes on every device. They're kept in a hidden Memory folder in your own Google Drive that only Memory can open, with a snapshot saved every day.").color(weak(ui)).size(13.5));
                ui.add_space(6.0);
                let signing = self.google_rx.is_some();
                let label = RichText::new(if signing { "Finish signing in in your browser…" } else { "Sign in with Google" }).color(ui.visuals().panel_fill);
                if ui.add_enabled(!signing, Button::new(label).fill(self.settings.accent_color().unwrap_or(ui.visuals().strong_text_color())).corner_radius(999.0).min_size(vec2(0.0, 34.0))).clicked() {
                    self.start_google_signin();
                }
                if signing && ui.small_button("Cancel").clicked() {
                    self.google_rx = None; // the browser tab just stops mattering; the wait times out
                }
                if !self.google_msg.is_empty() {
                    ui.label(RichText::new(&self.google_msg).color(late_color(ui)).size(13.5));
                }
            }
            if self.settings.sync_on() {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let syncing = self.sync_rx.is_some();
                    if ui.add_enabled(!syncing, Button::new(if syncing { "Syncing…" } else { "Sync now" })).clicked() {
                        self.start_sync();
                    }
                    let (txt, c) = if !self.settings.sync_error.is_empty() {
                        (self.settings.sync_error.clone(), late_color(ui))
                    } else if self.settings.last_sync > 0 {
                        (format!("Synced {}", ago(self.settings.last_sync)), weak(ui))
                    } else {
                        (String::new(), weak(ui))
                    };
                    ui.label(RichText::new(txt).color(c));
                });
            }
            if self.settings.google() {
                ui.add_space(6.0);
                let open = egui::CollapsingHeader::new(RichText::new("Daily snapshots").color(weak(ui))).id_salt("snapshots").show(ui, |ui| {
                    ui.label(RichText::new("One a day, the last 30 days. Restoring brings back anything deleted or missing since; nothing you've changed is overwritten.").color(weak(ui)).size(13.0));
                    match &self.backups {
                        None => {
                            ui.label(RichText::new("Loading…").color(weak(ui)));
                        }
                        Some(list) if list.is_empty() => {
                            ui.label(RichText::new("The first one is made on the next sync.").color(weak(ui)));
                        }
                        Some(list) => {
                            let mut pick: Option<String> = None;
                            for (id, day) in list {
                                ui.horizontal(|ui| {
                                    let nice = chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").map(|d| d.format("%a %-d %b %Y").to_string()).unwrap_or(day.clone());
                                    ui.label(nice);
                                    if ui.add_enabled(self.restore_rx.is_none(), Button::new("Restore")).clicked() {
                                        pick = Some(id.clone());
                                    }
                                });
                            }
                            if let Some(id) = pick {
                                let (tx, rx) = channel();
                                self.restore_rx = Some(rx);
                                let refresh = self.settings.google_refresh();
                                let local = self.store.notes.clone();
                                let ctx = self.ctx.clone();
                                std::thread::spawn(move || {
                                    let _ = tx.send(sync::restore(&refresh, &id, &local));
                                    ctx.request_repaint();
                                });
                            }
                        }
                    }
                    if !self.backup_msg.is_empty() {
                        ui.label(RichText::new(&self.backup_msg).size(13.5));
                    }
                });
                if open.body_returned.is_some() && self.backups.is_none() && self.backups_rx.is_none() {
                    let (tx, rx) = channel();
                    self.backups_rx = Some(rx);
                    let refresh = self.settings.google_refresh();
                    let ctx = self.ctx.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(sync::backups(&refresh));
                        ctx.request_repaint();
                    });
                }
            }
            ui.add_space(6.0);
            let gist_open = !self.settings.gh_token.is_empty() && !self.settings.google();
            egui::CollapsingHeader::new(RichText::new("Advanced: sync through a GitHub Gist").color(weak(ui))).id_salt("gist").default_open(gist_open).show(ui, |ui| {
                ui.label(RichText::new("The older way, for people who already use it. Create a GitHub token (the gist permission is already ticked) and paste it below, or paste a pairing code from a device that already syncs this way.").color(weak(ui)).size(13.5));
                if self.settings.gh_token.is_empty() && ui.button("Create a GitHub token…").clicked() {
                    let _ = std::process::Command::new("explorer").arg(crate::pair::TOKEN_URL).spawn();
                }
                ui.add_space(6.0);
                changed |= field(ui, "GitHub token", &mut self.settings.gh_token, true, "ghp_…");
                ui.horizontal(|ui| {
                    let r = ui.add(TextEdit::singleline(&mut self.pair_in).hint_text("Paste a pairing code (MEM1-…)").frame(Frame::NONE).desired_width(ui.available_width() - 80.0).margin(vec2(0.0, 6.0)));
                    underline(ui, &r);
                    let go = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    if (ui.add_enabled(!self.pair_in.trim().is_empty(), Button::new("Pair")).clicked() || go) && !self.pair_in.trim().is_empty() {
                        match crate::pair::apply(&self.pair_in, &mut self.settings) {
                            Ok(()) => {
                                self.pair_in.clear();
                                self.pair_msg = "Paired. Syncing now…".into();
                                changed = true;
                                self.next_sync = Instant::now();
                            }
                            Err(e) => self.pair_msg = e,
                        }
                    }
                });
                if !self.settings.gh_token.is_empty() {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if ui.button(if self.show_qr { "Hide QR code" } else { "Pair your phone (QR code)" }).clicked() {
                            self.show_qr = !self.show_qr;
                        }
                        if ui.button("Copy pairing code").clicked() {
                            ui.ctx().copy_text(crate::pair::code(&self.settings));
                            self.pair_msg = "Pairing code copied. It unlocks your notes: keep it to yourself.".into();
                        }
                    });
                    if self.show_qr {
                        if let Some((mods, n)) = crate::pair::qr(&crate::pair::link(&crate::pair::code(&self.settings))) {
                            ui.add_space(8.0);
                            let quiet = 4;
                            let side = (n + 2 * quiet) as f32;
                            let px = (260.0 / side).floor().max(2.0);
                            let (rect, _) = ui.allocate_exact_size(vec2(px * side, px * side), Sense::hover());
                            let p = ui.painter();
                            p.rect_filled(rect, 6.0, Color32::WHITE);
                            for y in 0..n {
                                for x in 0..n {
                                    if mods[y * n + x] {
                                        let r = Rect::from_min_size(pos2(rect.left() + px * (x + quiet) as f32, rect.top() + px * (y + quiet) as f32), vec2(px, px));
                                        p.rect_filled(r, 0.0, Color32::BLACK);
                                    }
                                }
                            }
                            ui.label(RichText::new("Scan with your phone's camera. Anyone with this code can read your notes, so don't share it.").color(weak(ui)).size(13.0));
                        }
                    }
                }
                if !self.pair_msg.is_empty() {
                    ui.label(RichText::new(&self.pair_msg).size(13.5));
                }
            });

            section(ui, "Reminders");
            ui.label(RichText::new("Timed notes and items show a Windows notification while Memory is open.").color(weak(ui)).size(13.5));
            ui.add_space(4.0);
            if ui.button("Send a test notification").clicked() {
                std::thread::spawn(|| {
                    let _ = notify_rust::Notification::new().appname("Memory").summary("Memory").body("Reminders are working.").show();
                });
            }

            section(ui, "Data");
            ui.horizontal_wrapped(|ui| {
                if ui.button("Export backup").clicked() {
                    self.export();
                }
                if ui.button("Export as text").on_hover_text("Every note as plain text, readable anywhere, forever").clicked() {
                    self.export_text();
                }
                if ui.button("Open data folder").clicked() {
                    let _ = std::process::Command::new("explorer").arg(data_dir()).spawn();
                }
            });
            ui.label(RichText::new("To import, drop a Memory backup (.json) onto this window.").color(weak(ui)).size(13.5));
            if !self.data_msg.is_empty() {
                ui.label(RichText::new(&self.data_msg).size(13.5));
            }
            ui.add_space(4.0);
            ui.label(RichText::new("Everything is stored on this PC and works offline.").color(weak(ui)).size(13.0));
            ui.add_space(16.0);
            // Updates: one line, one button
            ui.label(RichText::new("Updates").strong());
            ui.horizontal(|ui| {
                let status = match &self.update_ready {
                    Some(v) => format!("Memory {v} is ready"),
                    None if self.update_rx.is_some() => "Checking…".into(),
                    None if !self.update_msg.is_empty() => self.update_msg.clone(),
                    None => format!("Memory {} · updates install by themselves", crate::update::shown_version()),
                };
                ui.label(RichText::new(status).color(weak(ui)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some(v) = self.update_ready.clone() {
                        if ui.add(Button::new(RichText::new(format!("Restart for {v}")).strong())).clicked() {
                            self.store.save();
                            self.settings.save();
                            crate::update::restart();
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    } else if crate::update::update_url().is_some() && ui.add_enabled(self.update_rx.is_none(), Button::new("Check now")).clicked() {
                        self.update_msg.clear();
                        self.update_next = Instant::now();
                    }
                });
            });
            ui.add_space(24.0);
        });
        if (self.settings.gemini_key.clone(), self.settings.model.clone()) != ai_before {
            self.settings.ai_at = now_ms(); // newest key wins across devices
            changed = true;
        }
        if changed {
            self.settings.save();
        }
    }

    /// "Memory closed unexpectedly last time", with the details ready to copy.
    fn crash_modal(&mut self, ctx: &egui::Context) {
        let Some(text) = self.crash_note.clone() else { return };
        let mut close = false;
        let resp = egui::Modal::new(Id::unique("crash")).frame(Frame::popup(&ctx.global_style()).inner_margin(18).corner_radius(14.0)).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.label(RichText::new("Memory closed unexpectedly last time").size(17.0).strong());
            ui.label(RichText::new("Copy the details and paste them into your chat with Claude to get it fixed. They don't contain any of your notes.").color(weak(ui)));
            ui.add_space(8.0);
            egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                ui.label(RichText::new(&text).monospace().size(11.0));
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Copy").clicked() {
                    ui.ctx().copy_text(text.clone());
                }
                if ui.button("Close").clicked() {
                    close = true;
                }
            });
        });
        if close || resp.should_close() {
            self.crash_note = None;
        }
    }

    fn picker_modal(&mut self, ctx: &egui::Context) {
        let Some(mut p) = self.picker.take() else { return };
        let mut keep = true;
        let mut apply: Option<(Option<i64>, Repeat, Option<String>)> = None;
        let resp = egui::Modal::new(Id::unique("picker")).frame(Frame::popup(&ctx.global_style()).inner_margin(18).corner_radius(14.0)).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(RichText::new("Remind me").size(16.0).family(FontFamily::Name("bold".into())));
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                for (label, t) in presets() {
                    if chip(ui, false, &label).clicked() {
                        apply = Some((Some(t), p.repeat, None));
                    }
                }
                if chip(ui, false, "Tomorrow morning").clicked() {
                    let tm = Local::now().date_naive().succ_opt().unwrap();
                    apply = Some((tm.and_hms_opt(9, 0, 0).map(from_local), p.repeat, Some("morning".into())));
                }
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.small_button("‹").clicked() {
                    p.date = p.date.pred_opt().unwrap_or(p.date);
                }
                ui.label(p.date.format("%a, %b %-d %Y").to_string());
                if ui.small_button("›").clicked() {
                    p.date = p.date.succ_opt().unwrap_or(p.date);
                }
                ui.add_space(10.0);
                if p.slot.is_none() {
                    ui.add(DragValue::new(&mut p.hour).range(0..=23).custom_formatter(|v, _| format!("{:02}", v as i64)));
                    ui.label(":");
                    ui.add(DragValue::new(&mut p.minute).range(0..=59).speed(0.3).custom_formatter(|v, _| format!("{:02}", v as i64)));
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if chip(ui, p.slot.is_none(), "Exact time").clicked() {
                    p.slot = None;
                }
                for (key, label, _) in crate::model::SLOTS {
                    if chip(ui, p.slot.as_deref() == Some(key), label).clicked() {
                        p.slot = Some(key.into());
                    }
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                for (r, label) in REPEATS {
                    if chip(ui, p.repeat == r, label).clicked() {
                        p.repeat = r;
                    }
                }
            });
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                if p.had_due && ui.button("Clear").clicked() {
                    apply = Some((None, Repeat::None, None));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Save").clicked() {
                        let (h, m) = match p.slot.as_deref().and_then(crate::model::slot_hour) {
                            Some(h) => (h, 0),
                            None => (p.hour, p.minute),
                        };
                        let t = p.date.and_hms_opt(h, m, 0).map(from_local);
                        apply = Some((t, p.repeat, p.slot.clone()));
                    }
                    if ui.button("Cancel").clicked() {
                        keep = false;
                    }
                });
            });
        });
        if resp.should_close() {
            keep = false;
        }
        if let Some((due, repeat, slot)) = apply {
            keep = false;
            let repeat = if due.is_some() { repeat } else { Repeat::None };
            let slot = if due.is_some() { slot } else { None };
            if let Some(mut n) = self.store.get(&p.note).cloned() {
                match &p.item {
                    Some(iid) => {
                        if let Some(it) = n.items.iter_mut().find(|i| &i.id == iid) {
                            it.due = due;
                            it.repeat = repeat;
                            it.slot = slot;
                            it.done = false;
                        }
                    }
                    None => {
                        n.due = due;
                        n.repeat = repeat;
                        n.slot = slot;
                    }
                }
                self.put(n);
            }
        }
        if keep {
            self.picker = Some(p);
        }
    }

    fn delete_modal(&mut self, ctx: &egui::Context) {
        let Some(id) = self.confirm_delete.clone() else { return };
        let mut close = false;
        let resp = egui::Modal::new(Id::unique("delete")).frame(Frame::popup(&ctx.global_style()).inner_margin(18).corner_radius(14.0)).show(ctx, |ui| {
            ui.set_width(300.0);
            ui.label("Delete this note?");
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(RichText::new("Delete").color(late_color(ui))).clicked() {
                    self.store.remove(&id);
                    self.touch();
                    self.back();
                    close = true;
                }
                if ui.button("Cancel").clicked() {
                    close = true;
                }
            });
        });
        if close || resp.should_close() {
            self.confirm_delete = None;
        }
    }
}

impl eframe::App for MemoryApp {
    /// Background work: runs even while the window is minimized.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.tick(ctx);
        ctx.request_repaint_after(Duration::from_secs(1));
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
        self.signin_ask(ui.ctx());
    }

    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        crate::clip::translate(raw);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.leave_editor();
        self.store.dirty = true;
        self.store.save();
        self.settings.save();
    }
}

impl MemoryApp {
    /// Opens Google's sign-in in the browser; the answer arrives on `google_rx`.
    fn start_google_signin(&mut self) {
        let (tx, rx) = channel();
        self.google_rx = Some(rx);
        self.google_msg.clear();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let r = crate::google::sign_in(|url| {
                #[cfg(windows)]
                let _ = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).spawn();
                #[cfg(not(windows))]
                let _ = std::process::Command::new("xdg-open").arg(url).spawn();
            });
            let _ = tx.send(r);
            ctx.request_repaint();
        });
    }

    /// Asked once (first start, or a PC that isn't signed in): sign in so notes are backed up and on every
    /// device. "Not now" is respected for good; it stays in Settings → Sync.
    fn signin_ask(&mut self, ctx: &egui::Context) {
        if self.settings.signin_asked || self.settings.sync_on() {
            return;
        }
        let mut answer = None;
        egui::Modal::new(Id::unique("signin-ask")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(RichText::new("Sign in with Google?").size(18.0).strong());
            ui.add_space(6.0);
            ui.label("Your notes get backed up every day and appear on your phone, PC and Chromebook. They're kept in a private Memory folder in your own Google Drive that only Memory can open.");
            ui.add_space(4.0);
            ui.label(RichText::new("You can also use Memory without signing in. Your notes then stay only on this PC.").small().color(weak(ui)));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button("Not now").clicked() {
                    answer = Some(false);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = RichText::new("Sign in with Google").color(ui.visuals().panel_fill);
                    if ui.add(Button::new(label).fill(self.settings.accent_color().unwrap_or(ui.visuals().strong_text_color())).corner_radius(999.0).min_size(vec2(0.0, 32.0))).clicked() {
                        answer = Some(true);
                    }
                });
            });
        });
        if let Some(yes) = answer {
            self.settings.signin_asked = true;
            self.settings.save();
            if yes {
                self.navigate(View::Settings);
                self.start_google_signin();
            }
        }
    }
}

static QUICK_ADD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Ctrl+Alt+M from anywhere in Windows: Memory comes forward with a new note, ready to type.
#[cfg(windows)]
fn quick_add_hotkey(ctx: egui::Context) {
    std::thread::spawn(move || unsafe {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT};
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, WM_HOTKEY};
        if RegisterHotKey(std::ptr::null_mut(), 0x4D4D, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, b'M' as u32) == 0 {
            return; // another app already uses Ctrl+Alt+M
        }
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            if msg.message == WM_HOTKEY {
                QUICK_ADD.store(true, std::sync::atomic::Ordering::Relaxed);
                ctx.request_repaint();
            }
        }
    });
}
#[cfg(not(windows))]
fn quick_add_hotkey(_: egui::Context) {}

impl MemoryApp {
    /// Keyboard: Ctrl+N new note, Ctrl+K search, Ctrl+1–5 pages, Esc back (when no text box or menu has it).
    fn shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{KeyboardShortcut as K, Modifiers as M};
        let typing = ctx.memory(|m| m.focused().is_some());
        let take = |k: K| ctx.input_mut(|i| i.consume_shortcut(&k));
        if take(K::new(M::COMMAND, Key::N)) {
            self.open_new(Kind::Note, "");
        }
        if take(K::new(M::COMMAND, Key::K)) || take(K::new(M::COMMAND, Key::F)) {
            if self.view != View::Notes {
                self.navigate(View::Notes);
            }
            ctx.memory_mut(|m| m.request_focus(Id::unique("notes-search")));
        }
        for (k, v) in [(Key::Num1, View::Home), (Key::Num2, View::Calendar), (Key::Num3, View::Notes), (Key::Num4, View::Ai), (Key::Num5, View::Settings)] {
            if take(K::new(M::COMMAND, k)) && self.view != v {
                self.navigate(v);
            }
        }
        if !typing && self.picker.is_none() && matches!(self.view, View::Note(_)) && take(K::new(M::NONE, Key::Escape)) {
            self.back();
        }
    }

    /// Poll background threads, save, sync, fire reminders, accept dropped files.
    pub fn tick(&mut self, ctx: &egui::Context) {
        self.shortcuts(ctx);
        if QUICK_ADD.swap(false, std::sync::atomic::Ordering::Relaxed) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            self.open_new(Kind::Note, "");
        }
        let events: Vec<AiEvent> = self.chat.rx.as_ref().map(|rx| rx.try_iter().collect()).unwrap_or_default();
        {
            for ev in events {
                match ev {
                    AiEvent::Text(t) => {
                        if let Some(last) = self.chat.msgs.last_mut() {
                            last.text = t;
                        }
                    }
                    AiEvent::Call { name, args, reply } => {
                        if name == "free_time" {
                            let _ = reply.send(actions::free_time(&self.store, &mut self.cal, &args));
                        } else if let Some(last) = self.chat.msgs.last_mut() {
                            let res = actions::run(&mut self.store, &name, &args, &mut last.undo, &mut last.acts);
                            let _ = reply.send(res);
                            self.touch();
                        }
                    }
                    AiEvent::Note(t) => {
                        if let Some(last) = self.chat.msgs.last_mut() {
                            last.acts.push(t);
                        }
                    }
                    AiEvent::Done => self.chat.rx = None,
                    AiEvent::Error(e) => {
                        self.chat.error = e;
                        if self.chat.msgs.last().is_some_and(|m| !m.user && m.text.is_empty() && m.acts.is_empty()) {
                            self.chat.msgs.pop();
                        }
                        self.chat.rx = None;
                    }
                }
                if self.chat.rx.is_none() {
                    break;
                }
            }
        }
        if let Some(rx) = &self.models_rx {
            if let Ok(res) = rx.try_recv() {
                match res {
                    Ok(m) => {
                        self.model_msg = format!("Key works · {} models", m.len());
                        self.models = m;
                    }
                    Err(e) => self.model_msg = e,
                }
                self.models_rx = None;
            }
        }
        if let Some(Ok(r)) = self.google_rx.as_ref().map(|rx| rx.try_recv()) {
            self.google_rx = None;
            match r {
                Ok((refresh, email)) => {
                    self.settings.google_token = crate::google::protect(&refresh);
                    self.settings.google_email = email;
                    self.settings.backup_day.clear();
                    self.settings.sync_error.clear();
                    self.settings.save();
                    self.google_msg.clear();
                    self.next_sync = Instant::now();
                }
                Err(e) => self.google_msg = if e.contains("cancelled") { String::new() } else { format!("Couldn't sign in: {e}") },
            }
        }
        if let Some(Ok(r)) = self.backups_rx.as_ref().map(|rx| rx.try_recv()) {
            self.backups_rx = None;
            match r {
                Ok(list) => self.backups = Some(list),
                Err(e) => self.backup_msg = e,
            }
        }
        if let Some(Ok(r)) = self.restore_rx.as_ref().map(|rx| rx.try_recv()) {
            self.restore_rx = None;
            self.backup_msg = match r {
                Ok(back) if back.is_empty() => "Nothing was missing: all of that day is still here.".into(),
                Ok(back) => {
                    let n = back.len();
                    self.store.merge(back);
                    self.store.local_rev += 1;
                    format!("Brought back {n} note{}.", if n == 1 { "" } else { "s" })
                }
                Err(e) => e,
            };
        }
        let mut to_fetch: Vec<Source> = vec![];
        if let Some(rx) = &self.sync_rx {
            let mut done = false;
            while let Ok(ev) = rx.try_recv() {
                match ev {
                    SyncEvent::Remote(notes) => {
                        self.store.merge(notes);
                    }
                    SyncEvent::RemoteCal(sources) => {
                        let changed = self.cal.merge(sources);
                        if !changed.is_empty() {
                            self.cal.save_cache();
                        }
                        to_fetch.extend(changed.iter().filter_map(|id| self.cal.get(id).cloned()));
                    }
                    SyncEvent::Ai { key, model, theme, week_start, cal_style, accent, vault, at } => {
                        if let Some((salt, check)) = vault {
                            self.settings.vault_salt = salt;
                            self.settings.vault_check = check;
                        }
                        if let Some(a) = accent {
                            self.settings.accent = a;
                            self.apply_theme();
                        }
                        if let Some(c) = cal_style {
                            crate::tradition::set(&c);
                            self.settings.cal_style = c;
                        }
                        self.settings.gemini_key = key;
                        self.settings.model = model;
                        if let Some(t) = theme {
                            self.settings.theme = match t.as_str() {
                                "light" => ThemeChoice::Light,
                                "dark" => ThemeChoice::Dark,
                                _ => ThemeChoice::System,
                            };
                            self.apply_theme();
                        }
                        if let Some(w) = week_start {
                            self.settings.week_start = w;
                        }
                        self.settings.ai_at = at;
                        self.settings.save();
                    }
                    SyncEvent::Gist(id) => {
                        self.settings.gist_id = id;
                        self.settings.save();
                    }
                    SyncEvent::BackedUp(day) => {
                        self.settings.backup_day = day;
                        self.settings.save();
                    }
                    SyncEvent::Done { started } => {
                        self.settings.last_sync = started;
                        self.settings.sync_error.clear();
                        self.settings.save();
                        done = true;
                    }
                    SyncEvent::Error(e) => {
                        self.settings.sync_error = e;
                        done = true;
                    }
                }
            }
            if done {
                self.sync_rx = None;
            }
        }

        self.fetch_calendars(to_fetch);

        // Calendars: results from fetch threads; refetch every 15 minutes.
        while let Ok((id, res)) = self.cal_rx.try_recv() {
            self.cal_fetching.remove(&id);
            self.cal.apply(&id, res);
        }
        if Instant::now() >= self.next_cal_fetch {
            self.next_cal_fetch = Instant::now() + Duration::from_secs(15 * 60);
            let due = self.cal.needs_fetch(10 * 60_000);
            self.fetch_calendars(due);
        }
        if self.cal.dirty {
            self.cal.save();
        }

        // Save shortly after edits (and right away after sync merges).
        if self.store.dirty && self.last_change.is_none_or(|t| t.elapsed() > Duration::from_millis(300)) {
            self.store.save();
        }
        // Sync: soon after edits, on start, and every 2 minutes.
        let edited = (self.store.local_rev != self.synced_rev || self.cal.local_rev != self.cal_synced_rev) && self.last_change.is_some_and(|t| t.elapsed() > Duration::from_secs(4));
        if edited || Instant::now() >= self.next_sync {
            self.start_sync();
        }
        // Updates: ran fine for 20 s → a good start (two of those and the old exe is deleted).
        if !self.ready_marked && self.started.elapsed() > Duration::from_secs(20) {
            self.ready_marked = true;
            std::thread::spawn(crate::update::on_ready);
        }
        if self.update_ready.is_none() && self.update_rx.is_none() && Instant::now() >= self.update_next {
            self.update_next = Instant::now() + Duration::from_secs(6 * 3600);
            let (tx, rx) = channel();
            self.update_rx = Some(rx);
            let ctx = self.ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(crate::update::check());
                ctx.request_repaint();
            });
        }
        if let Some(Ok(r)) = self.update_rx.as_ref().map(|rx| rx.try_recv()) {
            self.update_rx = None;
            match r {
                Ok(Some(v)) => self.update_ready = Some(v),
                // offline or a failed download: try again in half an hour, not six
                Err(e) => {
                    self.update_msg = format!("Couldn't check: {e}");
                    self.update_next = Instant::now() + Duration::from_secs(30 * 60);
                }
                Ok(None) => self.update_msg = format!("Memory {} is the newest", crate::update::shown_version()),
            }
        }
        self.fire_reminders();

        for f in ctx.input(|i| i.raw.dropped_files.clone()) {
            let p = f.path().to_path_buf();
            if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("ics")) {
                self.add_ics_file(&p);
            } else if !p.as_os_str().is_empty() {
                self.import(&p);
            }
        }
    }

    pub fn draw(&mut self, ui: &mut Ui) {
        let narrow = ui.available_width() < 640.0;
        let fill = ui.visuals().panel_fill;
        egui::Panel::left("nav")
            .resizable(false)
            .exact_size(if narrow { 60.0 } else { 176.0 })
            .frame(Frame::new().fill(fill).inner_margin(Margin { left: 10, right: 10, top: 22, bottom: 12 }))
            .show(ui, |ui| self.nav(ui, narrow));

        egui::CentralPanel::no_frame().frame(Frame::new().fill(fill)).show(ui, |ui| {
            let full = ui.max_rect();
            let max = if self.view == View::Calendar { 1000.0 } else { 720.0 };
            let w = (full.width() - 48.0).clamp(200.0, max);
            let x = full.center().x - w / 2.0;
            // A new screen settles in: a short fade and an 8 px rise, eased out (repaints only while it moves).
            let t = (self.view_at.elapsed().as_secs_f32() / 0.26).min(1.0);
            let e = 1.0 - (1.0 - t).powi(3);
            if t < 1.0 {
                ui.ctx().request_repaint();
            }
            let rect = Rect::from_min_max(pos2(x, full.top() + 24.0 + (1.0 - e) * 8.0), pos2(x + w, full.bottom()));
            ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                ui.multiply_opacity(0.15 + 0.85 * e);
                match self.view.clone() {
                View::Home => self.home(ui),
                View::Calendar => self.calendar(ui),
                View::Notes => self.notes(ui),
                View::Note(id) => self.editor(ui, &id),
                View::Ai => self.ai(ui),
                View::Settings => self.settings_view(ui),
                }
            });
        });

        let ctx = ui.ctx().clone();
        self.picker_modal(&ctx);
        self.delete_modal(&ctx);
        self.crash_modal(&ctx);
    }
}

#[cfg(test)]
#[path = "ui_tests.rs"]
mod ui_tests;
