//! Clipboard shortcuts, handled by the app instead of egui-winit.
//!
//! egui-winit's built-in Ctrl+V reads the clipboard once and silently drops the paste if that read
//! fails (e.g. another app briefly holds the Windows clipboard open). With `clipboard_shortcuts` off,
//! the raw key presses reach us instead, and we turn them into Paste/Copy/Cut events ourselves,
//! retrying the read for a moment so the paste isn't lost.

use eframe::egui::{Event, Key, RawInput};
use std::time::Duration;

fn is(key: Key, physical: Option<Key>, want: Key) -> bool {
    key == want || physical == Some(want)
}

/// Clipboard text, retrying briefly if the clipboard is busy.
fn read_text() -> Option<String> {
    for _ in 0..10 {
        if let Ok(t) = arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
            return Some(t.replace("\r\n", "\n"));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    None
}

/// Rewrite Ctrl+V / Ctrl+C / Ctrl+X (and Shift+Insert, Ctrl+Insert, Shift+Delete) into clipboard events.
pub fn translate(raw: &mut RawInput) {
    for ev in raw.events.iter_mut() {
        let Event::Key { key, physical_key, pressed: true, modifiers, .. } = *ev else { continue };
        let cmd = modifiers.command_only();
        let shift = modifiers.shift && !modifiers.ctrl && !modifiers.alt;
        let ctrl = modifiers.ctrl && !modifiers.shift && !modifiers.alt;
        *ev = if (cmd && is(key, physical_key, Key::V)) || (shift && key == Key::Insert) {
            match read_text() {
                Some(t) if !t.is_empty() => Event::Paste(t),
                _ => continue,
            }
        } else if (cmd && is(key, physical_key, Key::C)) || (ctrl && key == Key::Insert) {
            Event::Copy
        } else if (cmd && is(key, physical_key, Key::X)) || (shift && key == Key::Delete) {
            Event::Cut
        } else {
            continue;
        };
    }
}
