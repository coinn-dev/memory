//! Headless end-to-end UI test (egui_kittest): drives the real app through its accessibility tree.

use super::*;
use crate::model::Kind;
use eframe::egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;

/// The UI tests share one APPDATA env var: run them one at a time.
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn harness() -> (Harness<'static, MemoryApp>, std::path::PathBuf) {
    harness_sized(vec2(1040.0, 720.0))
}

fn harness_sized(size: egui::Vec2) -> (Harness<'static, MemoryApp>, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("memory-ui-{}", crate::model::uid()));
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("APPDATA", &dir); // isolated data folder, set before the store loads
    let mut app = MemoryApp::new(&egui::Context::default());
    app.settings.signin_asked = true; // the sign-in question is tested on its own
    let mut b = Harness::builder().with_size(size);
    if !cfg!(windows) {
        b = b.allow_missing_glyphs(); // Segoe MDL2 icons only exist on Windows (Linux CI draws boxes)
    }
    let h = b
        .with_context_setup(|ctx| {
            ctx.set_fonts(crate::fonts());
            crate::style(ctx, false, None);
        })
        .build_ui_state(
            |ui, app: &mut MemoryApp| {
                let ctx = ui.ctx().clone();
                app.tick(&ctx);
                app.draw(ui);
                app.signin_ask(&ctx);
            },
            app,
        );
    (h, dir)
}

fn step(h: &mut Harness<'static, MemoryApp>) {
    h.run_steps(4);
}

fn typed(h: &mut Harness<'static, MemoryApp>, s: &str) {
    h.event(egui::Event::Text(s.into()));
    step(h);
}

fn key(h: &mut Harness<'static, MemoryApp>, k: Key) {
    h.key_press(k);
    step(h);
}

fn open_note(h: &Harness<'static, MemoryApp>) -> Note {
    match &h.state().view {
        View::Note(id) => h.state().store.get(id).unwrap().clone(),
        v => panic!("expected editor, got {v:?}"),
    }
}

#[test]
fn ui_end_to_end() {
    let _one = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, dir) = harness();
    step(&mut h);

    // Sidebar: exactly the five sections.
    for l in ["Home", "Calendar", "Notes", "AI", "Settings"] {
        h.get_by_label(l);
    }

    // Home: quick capture.
    h.get_by_role(Role::TextInput).click();
    step(&mut h);
    typed(&mut h, "Call mom");
    key(&mut h, Key::Enter);
    assert!(h.state().store.live().iter().any(|n| n.title == "Call mom"), "quick capture creates a note");
    h.get_by_label("Call mom");

    // Notes → + → Checklist opens the editor with the title focused.
    h.get_by_label("Notes").click();
    step(&mut h);
    h.get_by_label("New note").click();
    step(&mut h);
    h.get_by_label("Checklist").click();
    step(&mut h);
    typed(&mut h, "Groceries");
    key(&mut h, Key::Enter); // → first item
    typed(&mut h, "Eggs");
    key(&mut h, Key::Enter); // → new item
    typed(&mut h, "Bread");
    key(&mut h, Key::Enter);
    typed(&mut h, "Milk");
    for _ in 0..5 {
        key(&mut h, Key::Backspace); // 4 deletes "Milk", 5th removes the empty item
    }
    let n = open_note(&h);
    assert_eq!(n.title, "Groceries");
    assert_eq!(n.kind, Kind::Check);
    assert_eq!(n.items.iter().map(|i| i.text.as_str()).collect::<Vec<_>>(), ["Eggs", "Bread"], "Enter adds, Backspace on empty removes");

    // Time the focused item ("Bread") with a preset.
    let reminders = h.get_all_by_label("Remind me").count();
    assert!(reminders >= 2, "header + focused item have a clock");
    h.get_all_by_label("Remind me").last().unwrap().click();
    step(&mut h);
    h.get_by_label("In 1 hour").click();
    step(&mut h);
    let n = open_note(&h);
    assert!(n.items[1].due.is_some_and(|d| d > now_ms()), "item timed");

    // Time the whole note, repeating daily.
    h.get_all_by_label("Remind me").next().unwrap().click();
    step(&mut h);
    h.get_by_label("Daily").click();
    step(&mut h);
    h.get_by_label("Save").click();
    step(&mut h);
    let n = open_note(&h);
    assert!(n.due.is_some() && n.repeat == Repeat::Day, "note timed + daily");

    // Check off "Eggs".
    h.get_all_by_role(Role::CheckBox).next().unwrap().click();
    step(&mut h);
    assert!(open_note(&h).items[0].done, "checkbox marks done");

    // Switch list type and back.
    h.get_by_label("Numbered").click();
    step(&mut h);
    assert_eq!(open_note(&h).kind, Kind::Number);
    h.get_by_label("Checklist").click();
    step(&mut h);

    // Colour it red (important), then indigo, then red again.
    h.get_by_label("Dot colour").click();
    step(&mut h);
    h.get_by_label("Red").click();
    step(&mut h);
    assert!(open_note(&h).important && open_note(&h).color_key() == "red", "red = important");
    h.get_by_label("Dot colour").click();
    step(&mut h);
    h.get_by_label("Indigo").click();
    step(&mut h);
    assert!(!open_note(&h).important && open_note(&h).color_key() == "indigo");
    h.get_by_label("Dot colour").click();
    step(&mut h);
    h.get_by_label("Red").click();
    step(&mut h);

    // On the Spare list, and off again.
    h.get_by_label("+ Spare").click();
    step(&mut h);
    assert!(open_note(&h).spare, "spare");
    h.get_by_label("✓ Spare").click();
    step(&mut h);
    assert!(!open_note(&h).spare);

    // Home: today's three things, the rest behind "… later" / "… more today".
    h.get_by_label("Home").click();
    step(&mut h);
    h.get_by_label("TODAY");
    if h.query_by_label_contains("Bread  ·  Groceries").is_none() {
        h.get_by_label_contains("later").click();
        step(&mut h);
    }
    h.get_by_label_contains("Bread  ·  Groceries"); // timed item, with its note

    // Search on Notes.
    h.get_by_label("Notes").click();
    step(&mut h);
    h.get_all_by_role(Role::TextInput).next().unwrap().click();
    step(&mut h);
    typed(&mut h, "bread");
    assert!(h.query_by_label("Call mom").is_none(), "search filters");
    h.get_by_label("Groceries");

    // Delete "Groceries" with confirmation.
    h.get_by_label("Groceries").click();
    step(&mut h);
    h.get_by_label("Delete").click();
    step(&mut h);
    h.get_all_by_label("Delete").last().unwrap().click();
    step(&mut h);
    assert!(h.state().store.live().iter().all(|n| n.title != "Groceries"), "deleted");
    assert!(h.state().store.notes.iter().any(|n| n.deleted), "tombstone kept for sync");

    // AI without a key points to Settings.
    h.get_by_label("AI").click();
    step(&mut h);
    h.get_by_label_contains("Add your Gemini API key");

    // Settings: theme switch persists.
    h.get_by_label("Settings").click();
    step(&mut h);
    h.get_by_label("Dark").click();
    step(&mut h);
    assert_eq!(h.state().settings.theme, ThemeChoice::Dark);

    // Pasting into the (password) API key field.
    h.get_all_by_role(Role::PasswordInput).next().unwrap().scroll_to_me();
    step(&mut h);
    h.get_all_by_role(Role::PasswordInput).next().unwrap().click();
    step(&mut h);
    h.event(egui::Event::Paste("AIzaPASTED".into()));
    step(&mut h);
    assert_eq!(h.state().settings.gemini_key, "AIzaPASTED");

    // Data reaches disk.
    h.state_mut().store.dirty = true;
    h.state_mut().store.save();
    let saved = crate::model::Store::load_from(dir.join("Memory").join("notes.json"));
    assert!(saved.notes.iter().any(|n| n.title == "Call mom"));
}

#[test]
fn calendar_view() {
    let _one = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, dir) = harness_sized(vec2(1040.0, 1400.0));
    step(&mut h);
    // A timed note and an uploaded calendar.
    let id = h.state_mut().store.create(Kind::Note, "Pay rent");
    let mut n = h.state().store.get(&id).unwrap().clone();
    let at = |d: i64, hr: u32| crate::time::from_local(crate::time::local(crate::cal::add_days(crate::cal::day_start(now_ms()), d)).date_naive().and_hms_opt(hr, 0, 0).unwrap());
    n.due = Some(at(0, 23));
    h.state_mut().put(n);
    let ics = dir.join("Family.ics");
    let start = crate::time::local(at(0, 0)).format("%Y%m%d").to_string();
    std::fs::write(&ics, format!("BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:a\r\nDTSTART;VALUE=DATE:{start}\r\nSUMMARY:School holidays\r\nRRULE:FREQ=DAILY;COUNT=3\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n")).unwrap();
    h.state_mut().add_ics_file(&ics);
    for _ in 0..50 {
        step(&mut h); // fetch thread → cache
        if h.state().cal.cache.values().any(|c| !c.events.is_empty()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(h.state().cal.live().len(), 1);

    h.get_by_label("Calendar").click();
    step(&mut h);
    h.get_by_label_contains("Pay rent");
    h.get_by_label_contains("School holidays  ·  Family");
    // Tomorrow: only the calendar event.
    let tomorrow = crate::time::local(at(1, 0)).format("%A %-d %B").to_string();
    h.get_by_label(&tomorrow).click();
    step(&mut h);
    assert_eq!(h.state().cv_sel(), crate::cal::add_days(crate::cal::day_start(now_ms()), 1));
    assert!(h.query_by_label_contains("Pay rent").is_none());
    h.get_by_label_contains("School holidays");
    // Months slide; Today comes back.
    h.get_by_label("Next month").click();
    h.run_steps(40);
    h.get_by_label("Today").click();
    h.run_steps(40);
    h.get_by_label_contains("Pay rent");
    // Quick add on the selected day.
    h.get_all_by_role(Role::TextInput).last().unwrap().click();
    step(&mut h);
    typed(&mut h, "Buy milk");
    key(&mut h, Key::Enter);
    assert!(h.state().store.live().iter().any(|n| n.title == "Buy milk" && n.due.is_some()), "quick add is timed");

    // Settings lists the calendar, and syncs the same JSON as the phone.
    h.get_by_label("Settings").click();
    step(&mut h);
    h.get_by_label("Family");
    h.get_by_label("Notion").click();
    step(&mut h);
    h.get_by_label("Add").click();
    step(&mut h);
    assert_eq!(h.state().cv_msg(), "Both the secret and the database link are needed.");
    h.state_mut().cal.save();
    let saved: crate::cal::CalDoc = serde_json::from_slice(&std::fs::read(dir.join("Memory").join("calendars.json")).unwrap()).unwrap();
    assert_eq!(saved.sources[0].kind, "file");
}

#[test]
fn clipboard_shortcuts_become_events() {
    let ctrl = egui::Modifiers { ctrl: true, command: true, ..Default::default() };
    let key = |k: Key, m: egui::Modifiers| egui::Event::Key { key: k, physical_key: Some(k), pressed: true, repeat: false, modifiers: m };
    let mut raw = egui::RawInput { events: vec![key(Key::C, ctrl), key(Key::X, ctrl), key(Key::A, egui::Modifiers::NONE)], ..Default::default() };
    crate::clip::translate(&mut raw);
    assert!(matches!(raw.events[..], [egui::Event::Copy, egui::Event::Cut, egui::Event::Key { key: Key::A, .. }]));
}

/// First start without sync: Memory asks to sign in, and "Not now" is remembered.
#[test]
fn signin_question() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, _dir) = harness();
    h.state_mut().settings.signin_asked = false;
    step(&mut h);
    step(&mut h);
    h.get_by_label_contains("Your notes get backed up every day");
    h.get_by_label("Not now").click();
    step(&mut h);
    assert!(h.state().settings.signin_asked);
    assert!(h.query_by_label_contains("Your notes get backed up every day").is_none());
}

/// Private notes from the phone are kept and synced, but never shown on the PC.
#[test]
fn private_notes_hidden() {
    let mut n: crate::model::Note = serde_json::from_str(r#"{"id":"p1","title":"Private note","type":"note","body":"","items":[],"created":1,"updated":2,"vault":true,"sealed":"v1:abc"}"#).unwrap();
    assert!(n.private() && n.hidden());
    let json = serde_json::to_string(&n).unwrap();
    assert!(json.contains("\"sealed\":\"v1:abc\"") && json.contains("\"vault\":true"), "synced untouched");
    n.extra.remove("vault");
    assert!(!n.hidden());
}
