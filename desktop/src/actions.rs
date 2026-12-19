//! AI tool calls applied to the store (same behaviour as the web app's actions.ts).

use crate::ai::notes_to_text;
use crate::model::{new_item, slot_hour, switch_kind, uid, EventLink, Item, Kind, Note, Repeat, Store, COLORS};
use crate::time::{from_local, now_ms};
use chrono::{NaiveDate, NaiveDateTime};
use serde_json::{json, Value};

/// Note state before the AI first touched it in a reply (None = it didn't exist).
pub type Undo = Vec<(String, Option<Note>)>;

fn parse_due(v: &Value) -> Result<Option<i64>, String> {
    let s = v.as_str().unwrap_or_default().trim();
    if v.is_null() || s.is_empty() {
        return Ok(None);
    }
    for f in ["%Y-%m-%dT%H:%M", "%Y-%m-%d %H:%M"] {
        if let Ok((dt, _)) = NaiveDateTime::parse_and_remainder(s, f) {
            return Ok(Some(from_local(dt)));
        }
    }
    match NaiveDate::parse_and_remainder(s, "%Y-%m-%d") {
        Ok((d, _)) => Ok(Some(from_local(d.and_hms_opt(9, 0, 0).unwrap()))),
        Err(_) => Err(format!("Bad time \"{s}\", use YYYY-MM-DDTHH:MM")),
    }
}

fn parse_repeat(v: &Value) -> Repeat {
    match v.as_str() {
        Some("day") => Repeat::Day,
        Some("week") => Repeat::Week,
        Some("month") => Repeat::Month,
        _ => Repeat::None,
    }
}

fn parse_kind(v: &Value) -> Option<Kind> {
    match v.as_str()? {
        "note" => Some(Kind::Note),
        "check" => Some(Kind::Check),
        "bullet" => Some(Kind::Bullet),
        "number" => Some(Kind::Number),
        _ => None,
    }
}

fn has(a: &Value, k: &str) -> bool {
    a.get(k).is_some()
}

/// The user's "About me" note: lasting facts the assistant keeps (same id on every device).
pub const ABOUT_ID: &str = "about-me";

/// Same day at the slot's hour.
pub fn at_slot(t: i64, slot: &str) -> i64 {
    let h = slot_hour(slot).unwrap_or(9);
    from_local(crate::time::local(t).date_naive().and_hms_opt(h, 0, 0).unwrap())
}

/// Apply due/repeat/slot from `a` (if present). A slot keeps the day and uses the slot's hour.
fn timing(due: &mut Option<i64>, repeat: &mut Repeat, slot: &mut Option<String>, a: &Value) -> Result<(), String> {
    if has(a, "due") {
        *due = parse_due(&a["due"])?;
    }
    if has(a, "repeat") {
        *repeat = parse_repeat(&a["repeat"]);
    }
    if has(a, "slot") || has(a, "due") {
        let want = match a["slot"].as_str() {
            Some(x) if slot_hour(x).is_some() => Some(x.to_string()),
            _ if has(a, "slot") => None,
            _ => slot.clone(),
        };
        match (want, *due) {
            (Some(sl), Some(d)) => {
                *due = Some(at_slot(d, &sl));
                *slot = Some(sl);
            }
            _ => *slot = None,
        }
    }
    if due.is_none() {
        *repeat = Repeat::None;
        *slot = None;
    }
    Ok(())
}

/// Colour / important / spare / event fields of `a` onto a note.
fn looks(n: &mut Note, a: &Value) -> Result<(), String> {
    if let Some(c) = a["color"].as_str() {
        if !COLORS.iter().any(|x| x.0 == c) {
            return Err(format!("Unknown colour {c}"));
        }
        n.set_color(c);
    }
    if let Some(i) = a["important"].as_bool() {
        if i {
            n.set_color("red");
        } else if n.color_key() == "red" {
            n.set_color("ink");
        }
    }
    if let Some(sp) = a["spare"].as_bool() {
        n.spare = sp;
    }
    if let Some(ev) = a["event"].as_str() {
        if ev.is_empty() {
            n.event = None;
        } else {
            let mut parts = ev.rsplitn(2, '|');
            let start = parts.next().and_then(|x| x.parse::<i64>().ok()).ok_or("event must be the event: key from the calendar list")?;
            let rest = parts.next().ok_or("event must be the event: key from the calendar list")?;
            let (src, uid) = rest.split_once('|').ok_or("event must be the event: key from the calendar list")?;
            n.event = Some(EventLink { src: src.into(), uid: uid.into(), start, title: n.title.clone() });
        }
    }
    Ok(())
}

fn patch_item(mut it: Item, a: &Value) -> Result<Item, String> {
    if let Some(t) = a["text"].as_str() {
        it.text = t.to_string();
    }
    if let Some(d) = a["done"].as_bool() {
        it.done = d;
    } else if a["due"].as_str().is_some_and(|s| !s.is_empty()) {
        it.done = false; // scheduling an item reopens it
    }
    timing(&mut it.due, &mut it.repeat, &mut it.slot, a)?;
    Ok(it)
}

fn apply_items(mut items: Vec<Item>, patches: &Value) -> Result<Vec<Item>, String> {
    for p in patches.as_array().into_iter().flatten() {
        match p["id"].as_str().filter(|s| !s.is_empty()) {
            None => items.push(patch_item(new_item(), p)?),
            Some(id) => {
                let i = items.iter().position(|x| x.id == id).ok_or(format!("No item with id {id} in this note"))?;
                if p["remove"] == true {
                    items.remove(i);
                } else {
                    items[i] = patch_item(items[i].clone(), p)?;
                }
            }
        }
    }
    Ok(items)
}

fn name(n: &Note) -> String {
    format!("“{}”", n.display_title())
}

/// Run one AI tool call. Records undo state and a human summary into `done`.
/// Returns the response sent back to the model.
pub fn run(store: &mut Store, tool: &str, a: &Value, undo: &mut Undo, done: &mut Vec<String>) -> Value {
    match try_run(store, tool, a, undo, done) {
        Ok(v) => v,
        Err(e) => json!({ "error": e }),
    }
}

fn try_run(store: &mut Store, tool: &str, a: &Value, undo: &mut Undo, done: &mut Vec<String>) -> Result<Value, String> {
    let mut keep = |store: &Store, id: &str| {
        if !undo.iter().any(|(k, _)| k == id) {
            undo.push((id.to_string(), store.get(id).cloned()));
        }
    };
    let live = |store: &Store| -> Result<Note, String> {
        let id = a["id"].as_str().unwrap_or_default();
        store.get(id).filter(|n| !n.deleted).cloned().ok_or(format!("No note with id {id}"))
    };
    let id = match tool {
        "create_note" => {
            let items = &a["items"];
            let has_items = items.as_array().is_some_and(|v| !v.is_empty());
            let kind = parse_kind(&a["type"]).unwrap_or(if has_items { Kind::Check } else { Kind::Note });
            let now = now_ms();
            let mut n = Note { id: uid(), title: a["title"].as_str().unwrap_or_default().into(), kind, pinned: a["pinned"] == true, created: now, updated: now, ..Default::default() };
            looks(&mut n, a)?;
            timing(&mut n.due, &mut n.repeat, &mut n.slot, a)?;
            let body = a["body"].as_str();
            if kind == Kind::Note {
                n.body = body.map(str::to_string).unwrap_or_else(|| {
                    items.as_array().into_iter().flatten().filter_map(|i| i["text"].as_str()).collect::<Vec<_>>().join("\n")
                });
            } else {
                n.items = body.unwrap_or_default().lines().filter(|l| !l.trim().is_empty()).map(|t| Item { text: t.into(), ..new_item() }).collect();
                n.items.extend(apply_items(vec![], items)?);
                if n.items.is_empty() {
                    n.items.push(new_item());
                }
            }
            keep(store, &n.id);
            done.push(format!("Created {}", name(&n)));
            let id = n.id.clone();
            store.put(n);
            id
        }
        "update_note" => {
            let mut n = live(store)?;
            if let Some(k) = parse_kind(&a["type"]) {
                switch_kind(&mut n, k);
            }
            if let Some(t) = a["title"].as_str() {
                n.title = t.into();
            }
            if let Some(b) = a["body"].as_str() {
                n.body = b.into();
            }
            if let Some(p) = a["pinned"].as_bool() {
                n.pinned = p;
            }
            looks(&mut n, a)?;
            timing(&mut n.due, &mut n.repeat, &mut n.slot, a)?;
            if a["items"].as_array().is_some_and(|v| !v.is_empty()) {
                if n.kind == Kind::Note {
                    return Err("This is a text note: edit its body, or also pass type to make it a list".into());
                }
                let items = apply_items(std::mem::take(&mut n.items), &a["items"])?;
                // drop the blank placeholder item a conversion may have left
                let single = items.len() == 1;
                n.items = items.into_iter().filter(|i| single || !i.text.trim().is_empty()).collect();
            }
            let keys = |v: &Value| v.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()).unwrap_or_default();
            let only = |v: &Value, ok: &[&str]| keys(v).iter().all(|k| k == "id" || ok.contains(&k.as_str()));
            let resched = only(a, &["due", "repeat"])
                || (only(a, &["items"]) && a["items"].as_array().into_iter().flatten().all(|p| only(p, &["due", "repeat"])));
            keep(store, &n.id);
            done.push(format!("{} {}", if resched { "Rescheduled" } else { "Edited" }, name(&n)));
            let id = n.id.clone();
            store.put(n);
            id
        }
        "delete_note" => {
            let n = live(store)?;
            keep(store, &n.id);
            store.remove(&n.id);
            done.push(format!("Deleted {}", name(&n)));
            return Ok(json!({ "ok": true }));
        }
        "remember" | "forget" => {
            let now = now_ms();
            let mut n = store.get(ABOUT_ID).filter(|n| !n.deleted).cloned().unwrap_or(Note {
                id: ABOUT_ID.into(),
                title: "About me".into(),
                kind: Kind::Bullet,
                created: now,
                updated: now,
                ..Default::default()
            });
            n.deleted = false;
            if n.kind == Kind::Note {
                switch_kind(&mut n, Kind::Bullet);
            }
            keep(store, ABOUT_ID);
            if tool == "remember" {
                let fact = a["fact"].as_str().unwrap_or_default().trim().to_string();
                if fact.is_empty() {
                    return Err("Empty fact".into());
                }
                n.items.retain(|i| !i.text.trim().is_empty());
                if !n.items.iter().any(|i| i.text.trim().eq_ignore_ascii_case(&fact)) {
                    n.items.push(Item { text: fact.clone(), ..new_item() });
                }
                done.push(format!("Remembered: {fact}"));
            } else {
                let q = a["text"].as_str().unwrap_or_default().trim().to_lowercase();
                let gone: Vec<String> = n.items.iter().filter(|i| !q.is_empty() && i.text.to_lowercase().contains(&q)).map(|i| i.text.clone()).collect();
                if gone.is_empty() {
                    return Ok(json!({ "error": "Nothing in About me matches that" }));
                }
                n.items.retain(|i| !gone.contains(&i.text));
                done.push(format!("Forgot: {}", gone.join("; ")));
            }
            store.put(n);
            return Ok(json!({ "ok": true }));
        }
        _ => return Err(format!("Unknown tool {tool}")),
    };
    let n = store.get(&id).unwrap();
    Ok(json!({ "ok": true, "note": notes_to_text(&[n]) }))
}

/// "About me" as plain lines for the prompt.
pub fn about_text(store: &Store) -> String {
    match store.get(ABOUT_ID).filter(|n| !n.deleted) {
        None => String::new(),
        Some(n) => std::iter::once(n.body.trim().to_string())
            .chain(n.items.iter().map(|i| i.text.trim().to_string()))
            .filter(|t| !t.is_empty())
            .map(|t| format!("- {t}"))
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

/// Free gaps on one day from calendars and timed notes (the `free_time` tool).
pub fn free_time(store: &Store, cal: &mut crate::cal::CalStore, a: &Value) -> Value {
    let Some(day) = a["date"].as_str().and_then(|d| NaiveDate::parse_from_str(d.trim(), "%Y-%m-%d").ok()) else {
        return json!({ "error": "date must be YYYY-MM-DD" });
    };
    let hhmm = |v: &Value, d: i64| -> i64 {
        v.as_str().and_then(|s| s.split_once(':')).and_then(|(h, m)| Some(h.trim().parse::<i64>().ok()? * 60 + m.trim().parse::<i64>().ok()?)).unwrap_or(d)
    };
    let (from, to) = (hhmm(&a["from"], 7 * 60), hhmm(&a["to"], 22 * 60));
    let min = a["min_minutes"].as_i64().or_else(|| a["min_minutes"].as_f64().map(|f| f as i64)).unwrap_or(30).max(5);
    let d0 = from_local(day.and_hms_opt(0, 0, 0).unwrap());
    let notes = store.live();
    let mut busy: Vec<(i64, i64, String)> = vec![];
    let mut all_day = vec![];
    for e in cal.entries(&notes, d0, d0 + crate::cal::DAY) {
        if e.all_day {
            all_day.push(e.title.clone());
            continue;
        }
        let s = (e.start - d0) / 60_000;
        let end = if e.end > e.start { (e.end - d0) / 60_000 } else { s + if e.slot.is_some() { 120 } else { 30 } };
        busy.push((s.max(0), end.min(24 * 60), e.title.clone()));
    }
    busy.sort();
    let fmt = |m: i64| format!("{:02}:{:02}", m / 60, m % 60);
    let mut free = vec![];
    let mut t = from;
    for (s, e, _) in &busy {
        if *s > t && s - t >= min {
            free.push(format!("{}–{}", fmt(t), fmt((*s).min(to))));
        }
        t = t.max(*e);
        if t >= to {
            break;
        }
    }
    if to - t >= min {
        free.push(format!("{}–{}", fmt(t), fmt(to)));
    }
    json!({ "free": free, "busy": busy.iter().map(|(s, e, n)| format!("{}–{} {n}", fmt(*s), fmt(*e))).collect::<Vec<_>>(), "all_day": all_day })
}

/// Put every touched note back the way it was. Returns the state it replaced (for redo).
pub fn revert(store: &mut Store, undo: &Undo) -> Undo {
    let mut redo = vec![];
    for (id, prev) in undo {
        redo.push((id.clone(), store.get(id).cloned()));
        match prev {
            Some(n) => store.put(n.clone()),
            None => store.remove(id),
        }
    }
    redo
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::local;
    use chrono::Timelike;

    fn store() -> Store {
        Store::load_from(std::env::temp_dir().join(format!("never-written-{}.json", uid())))
    }

    #[test]
    fn create_edit_reschedule_delete_undo() {
        let mut s = store();
        let (mut undo, mut done) = (vec![], vec![]);
        let r = run(&mut s, "create_note", &json!({ "title": "Groceries", "items": [{ "text": "Eggs" }, { "text": "Milk", "due": "2026-12-07T18:30 Mon", "repeat": "week" }] }), &mut undo, &mut done);
        assert_eq!(r["ok"], true, "{r}");
        let n = s.live()[0].clone();
        assert_eq!(n.kind, Kind::Check);
        assert_eq!(local(n.items[1].due.unwrap()).hour(), 18);
        assert_eq!(n.items[1].repeat, Repeat::Week);

        let patch = json!({ "id": n.id, "due": "2026-12-08", "items": [{ "id": n.items[0].id, "done": true }, { "id": n.items[1].id, "remove": true }, { "text": "Bread" }] });
        assert_eq!(run(&mut s, "update_note", &patch, &mut undo, &mut done)["ok"], true);
        let m = s.get(&n.id).unwrap();
        assert!(m.items[0].done && m.items[1].text == "Bread" && m.items.len() == 2);
        assert_eq!(local(m.due.unwrap()).hour(), 9, "date-only → 9:00");

        run(&mut s, "update_note", &json!({ "id": n.id, "due": "" }), &mut undo, &mut done);
        assert!(s.get(&n.id).unwrap().due.is_none());

        run(&mut s, "create_note", &json!({ "title": "Idea", "body": "a\nb" }), &mut undo, &mut done);
        let idea = s.live().into_iter().find(|x| x.title == "Idea").unwrap().id.clone();
        run(&mut s, "update_note", &json!({ "id": idea, "type": "bullet", "items": [{ "text": "c" }] }), &mut undo, &mut done);
        assert_eq!(s.get(&idea).unwrap().items.iter().map(|i| i.text.as_str()).collect::<Vec<_>>(), ["a", "b", "c"]);

        assert!(run(&mut s, "update_note", &json!({ "id": "nope" }), &mut undo, &mut done)["error"].is_string());
        assert!(run(&mut s, "update_note", &json!({ "id": n.id, "due": "tomorrow" }), &mut undo, &mut done)["error"].is_string());

        run(&mut s, "delete_note", &json!({ "id": n.id }), &mut undo, &mut done);
        assert_eq!(s.live().len(), 1);
        assert_eq!(done, ["Created “Groceries”", "Edited “Groceries”", "Rescheduled “Groceries”", "Created “Idea”", "Edited “Idea”", "Deleted “Groceries”"]);

        let redo = revert(&mut s, &undo);
        assert!(s.live().is_empty(), "undo removes what the AI created");
        revert(&mut s, &redo);
        assert_eq!(s.live().len(), 1, "redo brings back the end state");
        assert_eq!(s.live()[0].title, "Idea");
    }

    #[test]
    fn colours_slots_spare_events_and_about_me() {
        let mut s = store();
        let (mut undo, mut done) = (vec![], vec![]);
        let r = run(&mut s, "create_note", &json!({ "title": "Gym", "due": "2026-12-20", "slot": "evening", "color": "green" }), &mut undo, &mut done);
        assert_eq!(r["ok"], true, "{r}");
        let n = s.live()[0].clone();
        assert_eq!(n.slot.as_deref(), Some("evening"));
        assert_eq!(local(n.due.unwrap()).hour(), 19, "evening = 19:00");
        assert_eq!(n.color_key(), "green");
        run(&mut s, "update_note", &json!({ "id": n.id, "important": true }), &mut undo, &mut done);
        assert_eq!(s.get(&n.id).unwrap().color_key(), "red");
        run(&mut s, "update_note", &json!({ "id": n.id, "slot": "none" }), &mut undo, &mut done);
        assert!(s.get(&n.id).unwrap().slot.is_none(), "back to an exact time");
        run(&mut s, "create_note", &json!({ "title": "Learn piano", "spare": true }), &mut undo, &mut done);
        assert!(s.live().iter().any(|x| x.title == "Learn piano" && x.spare && x.due.is_none()));
        run(&mut s, "create_note", &json!({ "title": "Bring forms", "event": "cal1|abc@google.com|1766000000000" }), &mut undo, &mut done);
        let ev = s.live().into_iter().find(|x| x.title == "Bring forms").unwrap().event.clone().unwrap();
        assert_eq!((ev.src.as_str(), ev.uid.as_str(), ev.start), ("cal1", "abc@google.com", 1766000000000));
        assert!(run(&mut s, "update_note", &json!({ "id": n.id, "color": "pink" }), &mut undo, &mut done)["error"].is_string());

        run(&mut s, "remember", &json!({ "fact": "Goes to the gym Tue and Thu evenings" }), &mut undo, &mut done);
        run(&mut s, "remember", &json!({ "fact": "Has a son at school" }), &mut undo, &mut done);
        assert_eq!(about_text(&s).lines().count(), 2);
        run(&mut s, "forget", &json!({ "text": "gym" }), &mut undo, &mut done);
        assert_eq!(about_text(&s), "- Has a son at school");
        revert(&mut s, &undo);
        assert!(s.live().is_empty(), "all undone, About me too");
    }

}
