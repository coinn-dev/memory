//! Notes model + on-disk store. The JSON shape matches the Android/web app exactly,
//! so both sync through the same GitHub Gist.

use crate::time::{next_after, now_ms};
use serde::{Deserialize, Deserializer, Serialize};
use std::{fs, path::PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Note,
    Check,
    Bullet,
    Number,
}

pub const KINDS: [(Kind, &str); 4] = [
    (Kind::Note, "Text"),
    (Kind::Check, "Checklist"),
    (Kind::Bullet, "Bullets"),
    (Kind::Number, "Numbered"),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    #[default]
    #[serde(rename = "")]
    None,
    Day,
    Week,
    Month,
}

impl Repeat {
    pub fn is_none(&self) -> bool {
        *self == Repeat::None
    }
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// JS numbers may arrive as floats; accept both.
fn de_ts<'de, D: Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
    Ok(f64::deserialize(d)? as i64)
}
fn de_ts_opt<'de, D: Deserializer<'de>>(d: D) -> Result<Option<i64>, D::Error> {
    Ok(Option::<f64>::deserialize(d)?.map(|x| x as i64))
}
fn de_repeat<'de, D: Deserializer<'de>>(d: D) -> Result<Repeat, D::Error> {
    Ok(match Option::<String>::deserialize(d)?.as_deref() {
        Some("day") => Repeat::Day,
        Some("week") => Repeat::Week,
        Some("month") => Repeat::Month,
        _ => Repeat::None,
    })
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    #[serde(default)]
    pub text: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub done: bool,
    #[serde(default, deserialize_with = "de_ts_opt", skip_serializing_if = "Option::is_none")]
    pub due: Option<i64>,
    #[serde(default, deserialize_with = "de_repeat", skip_serializing_if = "Repeat::is_none")]
    pub repeat: Repeat,
    /// "morning" / "afternoon" / "evening" instead of an exact time (due keeps the slot's hour).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<String>,
    /// Fields from newer versions of the app, kept as they are.
    #[serde(flatten, default)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// A note written onto a calendar event (that event's details).
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct EventLink {
    #[serde(default)]
    pub src: String,
    #[serde(default)]
    pub uid: String,
    #[serde(default, deserialize_with = "de_ts")]
    pub start: i64,
    #[serde(default)]
    pub title: String,
}

/// Dot colours: ink is the default, red means important.
pub const COLORS: [(&str, &str); 7] = [("ink", "Ink"), ("red", "Red"), ("indigo", "Indigo"), ("gold", "Gold"), ("green", "Green"), ("teal", "Teal"), ("plum", "Plum")];
pub const SLOTS: [(&str, &str, u32); 3] = [("morning", "Morning", 9), ("afternoon", "Afternoon", 14), ("evening", "Evening", 19)];

/// The slot's hour (morning 9, afternoon 14, evening 19).
pub fn slot_hour(s: &str) -> Option<u32> {
    SLOTS.iter().find(|x| x.0 == s).map(|x| x.2)
}

/// "Morning" etc.
pub fn slot_label(s: &str) -> &'static str {
    SLOTS.iter().find(|x| x.0 == s).map(|x| x.1).unwrap_or("")
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Note {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(rename = "type", default)]
    pub kind: Kind,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub items: Vec<Item>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub pinned: bool,
    /// Shown with a red dot on the calendar and wallpaper.
    #[serde(default, skip_serializing_if = "is_false")]
    pub important: bool,
    /// Dot colour (unset: ink, or red when important).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// On the Spare list: someday notes with no date needed.
    #[serde(default, skip_serializing_if = "is_false")]
    pub spare: bool,
    /// Details for a calendar event.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event: Option<EventLink>,
    #[serde(default, deserialize_with = "de_ts_opt", skip_serializing_if = "Option::is_none")]
    pub due: Option<i64>,
    #[serde(default, deserialize_with = "de_repeat", skip_serializing_if = "Repeat::is_none")]
    pub repeat: Repeat,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<String>,
    #[serde(deserialize_with = "de_ts")]
    pub created: i64,
    #[serde(deserialize_with = "de_ts")]
    pub updated: i64,
    #[serde(default, skip_serializing_if = "is_false")]
    pub deleted: bool,
    /// Fields from newer versions of the app, kept as they are.
    #[serde(flatten, default)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Note {
    /// The dot colour this note shows with.
    pub fn color_key(&self) -> &str {
        match self.color.as_deref() {
            Some(c) if COLORS.iter().any(|x| x.0 == c) => c,
            _ if self.important => "red",
            _ => "ink",
        }
    }
    /// Set the dot colour (red also marks it important).
    pub fn set_color(&mut self, c: &str) {
        self.important = c == "red";
        self.color = if c == "ink" { None } else { Some(c.to_string()) };
    }
    pub fn is_empty(&self) -> bool {
        self.title.trim().is_empty() && self.body.trim().is_empty() && self.items.iter().all(|i| i.text.trim().is_empty())
    }
    /// A private note (encrypted with the private-notes password on the phone or Chromebook). The PC keeps
    /// and syncs it untouched but never shows it: not in lists, the calendar, the desk card or the wallpaper.
    pub fn private(&self) -> bool {
        self.extra.get("vault").and_then(|v| v.as_bool()).unwrap_or(false)
    }

    /// Not shown anywhere: deleted, or private.
    pub fn hidden(&self) -> bool {
        self.deleted || self.private()
    }

    pub fn display_title(&self) -> &str {
        if self.title.trim().is_empty() { "Untitled" } else { &self.title }
    }
    pub fn preview(&self) -> String {
        match self.kind {
            Kind::Note => self.body.trim().lines().next().unwrap_or("").to_string(),
            Kind::Check => {
                let done = self.items.iter().filter(|i| i.done).count();
                let open: Vec<&str> = self.items.iter().filter(|i| !i.done && !i.text.is_empty()).map(|i| i.text.as_str()).collect();
                format!("{}/{} · {}", done, self.items.len(), open.join(" · "))
            }
            _ => self.items.iter().filter(|i| !i.text.is_empty()).map(|i| i.text.as_str()).collect::<Vec<_>>().join(" · "),
        }
    }
}

#[derive(Serialize, Deserialize, Default)]
pub struct Doc {
    #[serde(default)]
    pub v: u32,
    #[serde(default)]
    pub notes: Vec<Note>,
}

pub fn uid() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_i64(now_ms());
    format!("{:x}{:016x}", now_ms(), h.finish())
}

pub fn new_item() -> Item {
    Item { id: uid(), ..Default::default() }
}

pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("Memory");
    let _ = fs::create_dir_all(&dir);
    dir
}

/// Write via temp file + rename so a crash can never leave a half-written file.
pub fn write_atomic(path: &PathBuf, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path)
}

pub struct Store {
    pub notes: Vec<Note>,
    path: PathBuf,
    pub dirty: bool,
    /// Bumped on every local (non-sync) change; used to schedule sync.
    pub local_rev: u64,
}

impl Store {
    pub fn load() -> Self {
        Self::load_from(data_dir().join("notes.json"))
    }

    pub fn load_from(path: PathBuf) -> Self {
        let notes = fs::read(&path).ok().and_then(|b| serde_json::from_slice::<Doc>(&b).ok()).map(|d| d.notes).unwrap_or_default();
        Store { notes, path, dirty: false, local_rev: 0 }
    }

    pub fn save(&mut self) {
        if !self.dirty {
            return;
        }
        let doc = Doc { v: 1, notes: self.notes.clone() };
        if let Ok(bytes) = serde_json::to_vec(&doc) {
            if write_atomic(&self.path, &bytes).is_ok() {
                self.dirty = false;
            }
        }
    }

    /// Live notes: pinned first, then most recently edited.
    pub fn live(&self) -> Vec<&Note> {
        let mut v: Vec<&Note> = self.notes.iter().filter(|n| !n.hidden()).collect();
        v.sort_by(|a, b| b.pinned.cmp(&a.pinned).then(b.updated.cmp(&a.updated)));
        v
    }

    /// How many private notes there are (kept and synced, opened on the phone or Chromebook).
    pub fn private_count(&self) -> usize {
        self.notes.iter().filter(|n| n.private() && !n.deleted).count()
    }

    pub fn get(&self, id: &str) -> Option<&Note> {
        self.notes.iter().find(|n| n.id == id)
    }

    pub fn put(&mut self, mut n: Note) {
        n.updated = now_ms().max(self.get(&n.id).map(|o| o.updated + 1).unwrap_or(0));
        match self.notes.iter_mut().find(|o| o.id == n.id) {
            Some(o) => *o = n,
            None => self.notes.push(n),
        }
        self.dirty = true;
        self.local_rev += 1;
    }

    /// Merge notes from sync/import: newest `updated` wins. Returns how many changed.
    pub fn merge(&mut self, incoming: Vec<Note>) -> usize {
        let mut changed = 0;
        for n in incoming {
            if n.id.is_empty() {
                continue;
            }
            match self.notes.iter_mut().find(|o| o.id == n.id) {
                Some(o) if o.updated >= n.updated => {}
                Some(o) => (*o = n, changed += 1).1,
                None => (self.notes.push(n), changed += 1).1,
            }
        }
        if changed > 0 {
            self.dirty = true;
        }
        changed
    }

    pub fn create(&mut self, kind: Kind, title: &str) -> String {
        let now = now_ms();
        let id = uid();
        let items = if kind == Kind::Note { vec![] } else { vec![new_item()] };
        self.put(Note { id: id.clone(), title: title.to_string(), kind, items, created: now, updated: now, ..Default::default() });
        id
    }

    pub fn remove(&mut self, id: &str) {
        if let Some(n) = self.get(id).cloned() {
            self.put(Note { deleted: true, title: String::new(), body: String::new(), items: vec![], due: None, event: None, spare: false, ..n });
        }
    }

    /// Check/uncheck an item. Repeating items roll forward instead of staying done.
    pub fn toggle_item(&mut self, note_id: &str, item_id: &str) {
        if let Some(mut n) = self.get(note_id).cloned() {
            if let Some(it) = n.items.iter_mut().find(|i| i.id == item_id) {
                toggle(it);
            }
            self.put(n);
        }
    }
}

pub fn toggle(it: &mut Item) {
    match (it.repeat, it.due, it.done) {
        (r, Some(d), false) if !r.is_none() => it.due = Some(next_after(d, r, now_ms())),
        _ => it.done = !it.done,
    }
}

/// Convert content when switching list type (text ⇄ list).
pub fn switch_kind(n: &mut Note, k: Kind) {
    if n.kind == k {
        return;
    }
    if k == Kind::Note && n.body.trim().is_empty() && !n.items.is_empty() {
        n.body = n.items.iter().map(|i| i.text.as_str()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n");
        n.items.clear();
    } else if k != Kind::Note && n.items.is_empty() {
        let lines: Vec<String> = n.body.lines().map(strip_marker).filter(|l| !l.is_empty()).collect();
        n.items = if lines.is_empty() { vec![new_item()] } else { lines.into_iter().map(|text| Item { text, ..new_item() }).collect() };
        n.body.clear();
    }
    n.kind = k;
}

fn strip_marker(l: &str) -> String {
    let t = l.trim();
    for p in ["[ ] ", "[x] ", "[X] ", "- ", "* ", "• "] {
        if let Some(r) = t.strip_prefix(p) {
            return r.trim().to_string();
        }
    }
    let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits > 0 {
        let rest = &t[digits..];
        if let Some(r) = rest.strip_prefix(". ").or(rest.strip_prefix(") ")) {
            return r.trim().to_string();
        }
    }
    t.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Exactly what the web/Android app writes to the gist.
    const JS: &str = r#"{"v":1,"notes":[
      {"id":"a","title":"Groceries","type":"check","body":"","items":[
        {"id":"i1","text":"Eggs","due":1765000000000},
        {"id":"i2","text":"Bread","done":true,"due":1765000000000.0,"repeat":"day"}],
       "pinned":true,"due":1765100000000,"repeat":"week","created":1,"updated":2},
      {"id":"b","title":"","type":"note","body":"x","items":[],"created":1,"updated":3,"repeat":""},
      {"id":"c","title":"","type":"note","body":"","items":[],"created":1,"updated":4,"deleted":true,"extra":"ignored"}]}"#;

    #[test]
    fn reads_js_json_and_round_trips() {
        let d: Doc = serde_json::from_str(JS).unwrap();
        assert_eq!(d.notes.len(), 3);
        let g = &d.notes[0];
        assert_eq!(g.kind, Kind::Check);
        assert_eq!(g.repeat, Repeat::Week);
        assert_eq!(g.items[1].repeat, Repeat::Day);
        assert!(g.items[1].done && g.pinned && d.notes[2].deleted);
        let out = serde_json::to_string(&d).unwrap();
        assert!(out.contains(r#""type":"check""#) && out.contains(r#""repeat":"week""#));
        assert!(!out.contains(r#""repeat":"""#), "empty repeat omitted like JS");
        let back: Doc = serde_json::from_str(&out).unwrap();
        assert_eq!(back.notes, d.notes);
    }

    #[test]
    fn merge_newest_wins_and_tombstones() {
        let dir = std::env::temp_dir().join(format!("memtest-{}", uid()));
        fs::create_dir_all(&dir).unwrap();
        let mut s = Store::load_from(dir.join("n.json"));
        let d: Doc = serde_json::from_str(JS).unwrap();
        assert_eq!(s.merge(d.notes.clone()), 3);
        assert_eq!(s.merge(d.notes.clone()), 0, "same data → no change");
        let mut older = d.notes[0].clone();
        older.title = "old".into();
        older.updated = 1;
        assert_eq!(s.merge(vec![older]), 0, "older remote ignored");
        assert_eq!(s.live().len(), 2, "tombstone hidden");
        assert_eq!(s.live()[0].id, "a", "pinned first");
        s.save();
        assert_eq!(Store::load_from(dir.join("n.json")).notes.len(), 3, "persisted");
    }

    #[test]
    fn put_always_advances_updated() {
        let mut s = Store::load_from(std::env::temp_dir().join("never-written.json"));
        let id = s.create(Kind::Check, "x");
        let u1 = s.get(&id).unwrap().updated;
        let n = s.get(&id).unwrap().clone();
        s.put(n);
        assert!(s.get(&id).unwrap().updated > u1);
    }

    #[test]
    fn switching_kinds_converts_content() {
        let mut n = Note { body: "- milk\n2. eggs\n[x] tea\n\n".into(), ..Default::default() };
        switch_kind(&mut n, Kind::Check);
        assert_eq!(n.items.iter().map(|i| i.text.as_str()).collect::<Vec<_>>(), ["milk", "eggs", "tea"]);
        switch_kind(&mut n, Kind::Number);
        assert_eq!(n.items.len(), 3);
        switch_kind(&mut n, Kind::Note);
        assert_eq!(n.body, "milk\neggs\ntea");
    }

    #[test]
    fn repeating_item_rolls_instead_of_done() {
        let mut it = Item { due: Some(now_ms() - 1000), repeat: Repeat::Day, ..new_item() };
        toggle(&mut it);
        assert!(!it.done && it.due.unwrap() > now_ms());
        let mut once = Item { due: Some(now_ms()), ..new_item() };
        toggle(&mut once);
        assert!(once.done);
    }
}
