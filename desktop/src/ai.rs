//! Gemini REST client (streaming via SSE) on a background thread.

use crate::model::{Kind, Note, Repeat};
use crate::time::local;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;

const BASE: &str = "https://generativelanguage.googleapis.com/v1beta";

pub enum AiEvent {
    /// Full answer so far.
    Text(String),
    /// The model wants to change notes. The UI thread runs it on the store and replies with the result.
    Call { name: String, args: Value, reply: Sender<Value> },
    /// Something the assistant did that isn't a note change (a web search), for the list under the reply.
    Note(String),
    Done,
    Error(String),
}

/// HTTP client using Windows native TLS (SChannel). Non-2xx responses are returned, not errors.
pub fn agent() -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        // Trust Windows' own certificate store. (ureq's default, WebPki, disables it and expects a
        // bundled root list we don't compile in, so every HTTPS call failed.)
        .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build())
        .build()
        .into()
}

fn api_error(status: u16, body: &str) -> String {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().map(str::to_string))
        .unwrap_or_else(|| format!("HTTP {status}"))
}

pub fn list_models(key: &str) -> Result<Vec<String>, String> {
    let mut r = agent().get(format!("{BASE}/models?pageSize=1000")).header("x-goog-api-key", key).call().map_err(|e| e.to_string())?;
    let status = r.status().as_u16();
    let body = r.body_mut().read_to_string().map_err(|e| e.to_string())?;
    if status != 200 {
        return Err(api_error(status, &body));
    }
    let v: Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    let mut out: Vec<String> = v["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| m["supportedGenerationMethods"].as_array().is_some_and(|a| a.iter().any(|x| x == "generateContent")))
        .filter_map(|m| m["name"].as_str().map(|n| n.trim_start_matches("models/").to_string()))
        .filter(|n| n.starts_with("gemini"))
        .collect();
    out.sort();
    Ok(out)
}

fn repeat_label(r: Repeat) -> &'static str {
    match r {
        Repeat::None => "",
        Repeat::Day => ", daily",
        Repeat::Week => ", weekly",
        Repeat::Month => ", monthly",
    }
}

fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::Note => "note",
        Kind::Check => "check",
        Kind::Bullet => "bullet",
        Kind::Number => "number",
    }
}

/// Exact local time the model can read and write back: `due 2026-12-07T09:00 Mon, weekly`
/// (or `due 2026-12-07 morning Mon` for a rough time of day).
fn due(t: i64, r: Repeat, slot: Option<&str>) -> String {
    match slot {
        Some(sl) => format!("due {} {sl} {}{}", local(t).format("%Y-%m-%d"), local(t).format("%a"), repeat_label(r)),
        None => format!("due {}{}", local(t).format("%Y-%m-%dT%H:%M %a"), repeat_label(r)),
    }
}

/// Notes as text for the model, with ids so it can edit them. Same layout as the web app.
pub fn notes_to_text(notes: &[&Note]) -> String {
    notes
        .iter()
        .map(|n| {
            let mut meta = vec![kind_name(n.kind).to_string()];
            meta.extend(n.due.map(|d| due(d, n.repeat, n.slot.as_deref())));
            if n.pinned {
                meta.push("pinned".into());
            }
            match n.color_key() {
                "ink" => {}
                "red" => meta.push("important".into()),
                c => meta.push(format!("colour {c}")),
            }
            if n.spare {
                meta.push("spare".into());
            }
            if let Some(ev) = &n.event {
                meta.push(format!("notes for event \"{}\" {}", ev.title, local(ev.start).format("%Y-%m-%dT%H:%M")));
            }
            let mut lines = vec![format!("## {} [{}] (id:{})", n.display_title(), meta.join(", "), n.id)];
            if !n.body.is_empty() {
                lines.push(n.body.clone());
            }
            for (i, it) in n.items.iter().enumerate() {
                let mark = match n.kind {
                    Kind::Check if it.done => "[x] ".to_string(),
                    Kind::Check => "[ ] ".to_string(),
                    Kind::Number => format!("{}. ", i + 1),
                    _ => "- ".to_string(),
                };
                let d = it.due.map(|d| format!(" ({})", due(d, it.repeat, it.slot.as_deref()))).unwrap_or_default();
                lines.push(format!("{mark}{}{d} (id:{})", it.text, it.id));
            }
            lines.join("\n")
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Tool declarations (same as the web app's).
static NO_THINK: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<String>>> = std::sync::LazyLock::new(Default::default);

/// Least thinking the model allows: Gemini 3 takes a level, 2.5 a budget; Pro models keep their default.
fn thinking(model: &str) -> Value {
    if model.contains("pro") || NO_THINK.lock().map(|s| s.contains(model)).unwrap_or(false) {
        Value::Null
    } else if model.contains("gemini-2.5") {
        json!({ "thinkingConfig": { "thinkingBudget": 0 } })
    } else {
        json!({ "thinkingConfig": { "thinkingLevel": "low" } })
    }
}

pub fn tools() -> Value {
    let s = |d: &str| json!({ "type": "STRING", "description": d });
    let due = s("Local time \"YYYY-MM-DDTHH:MM\". Empty string clears it.");
    let repeat = json!({ "type": "STRING", "description": "Repeat for the due time.", "enum": ["none", "day", "week", "month"] });
    let slot = json!({ "type": "STRING", "description": "Rough time of day instead of an exact time (keeps the date of due). \"none\" = exact time.", "enum": ["none", "morning", "afternoon", "evening"] });
    let color = json!({ "type": "STRING", "description": "Dot colour on the calendar, wallpaper and widget. red = important. Use colours to group (e.g. work, family, health).", "enum": ["ink", "red", "indigo", "gold", "green", "teal", "plum"] });
    let spare = json!({ "type": "BOOLEAN", "description": "On the Spare list: undated \"someday\" ideas and to-dos, shown on the wallpaper and widget" });
    let event = s("Attach this note to a calendar event as its details: the event: key from <calendar>. Empty string detaches.");
    let important = json!({ "type": "BOOLEAN", "description": "Important or urgent: shown with a red dot" });
    let kind = json!({ "type": "STRING", "description": "note = plain text body; check = checklist; bullet / number = lists.", "enum": ["note", "check", "bullet", "number"] });
    let item = |patch: bool| {
        let mut p = json!({ "text": s("Item text"), "done": { "type": "BOOLEAN" }, "due": due, "repeat": repeat, "slot": slot });
        if patch {
            p["id"] = s("Existing item id to change. Omit to append a new item.");
            p["remove"] = json!({ "type": "BOOLEAN", "description": "Delete this item." });
        }
        json!({ "type": "OBJECT", "properties": p })
    };
    json!([{ "functionDeclarations": [
        { "name": "create_note", "description": "Create a new note or list.", "parameters": { "type": "OBJECT", "properties": {
            "title": s("Title"), "type": kind, "body": s("Text body (type \"note\")"),
            "items": { "type": "ARRAY", "items": item(false), "description": "List items (list types)" },
            "due": due, "repeat": repeat, "slot": slot, "pinned": { "type": "BOOLEAN" }, "important": important, "color": color, "spare": spare, "event": event }, "required": ["title"] } },
        { "name": "update_note", "description": "Change a note: only the fields you pass change. Use for editing, renaming, rescheduling, checking items off, adding / editing / removing items, pinning, or switching type (content converts).",
          "parameters": { "type": "OBJECT", "properties": {
            "id": s("Note id"), "title": s("New title"), "type": kind, "body": s("New full text body (replaces it)"),
            "items": { "type": "ARRAY", "items": item(true), "description": "Item changes, applied in order" },
            "due": due, "repeat": repeat, "slot": slot, "pinned": { "type": "BOOLEAN" }, "important": important, "color": color, "spare": spare, "event": event }, "required": ["id"] } },
        { "name": "delete_note", "description": "Delete a note.", "parameters": { "type": "OBJECT", "properties": { "id": s("Note id") }, "required": ["id"] } },
        { "name": "remember", "description": "Save a lasting fact about the user to their \"About me\" note: routines, people in their life, likes and dislikes, goals, how they want things done. One short fact per call. Not for tasks (use notes for those).",
          "parameters": { "type": "OBJECT", "properties": { "fact": s("The fact, short, in third person (\"Goes to the gym Tue and Thu evenings\")") }, "required": ["fact"] } },
        { "name": "forget", "description": "Remove facts from \"About me\" that are wrong or out of date.",
          "parameters": { "type": "OBJECT", "properties": { "text": s("Words from the fact(s) to remove") }, "required": ["text"] } },
        { "name": "free_time", "description": "Free gaps on a day, from their calendars and timed notes (between 7:00 and 22:00 unless told otherwise).",
          "parameters": { "type": "OBJECT", "properties": { "date": s("YYYY-MM-DD"), "min_minutes": { "type": "NUMBER", "description": "Shortest gap to list (default 30)" }, "from": s("HH:MM day start (default 07:00)"), "to": s("HH:MM day end (default 22:00)") }, "required": ["date"] } },
        { "name": "web_search", "description": "Search the web (Google) for current or factual information: opening hours, events, prices, news, how-tos, places.",
          "parameters": { "type": "OBJECT", "properties": { "query": s("What to look up") }, "required": ["query"] } }
    ] }])
}

/// The assistant's standing instructions (same as the phone app's `persona`).
pub fn persona(notes_text: &str, about: &str, events: &str) -> String {
    let now = chrono::Local::now();
    let mut s = String::from(
        "You are the user's own personal assistant, built into Memory, their notes, calendar and wallpaper app. \
         You know their notes, their calendars and what they've told you about themselves. Be the assistant a busy person \
         wishes they had, and talk like a person, not a form: warm, sharp, a little playful when they are, and genuinely interested in their day.\n\n\
         How you talk:\n\
         - This is a conversation. Remember what was said earlier in this chat and build on it. Answer small talk naturally.\n\
         - Match their length and tone: a quick message gets a quick, natural reply; a big question gets a fuller one. Use contractions and plain words. Never sound like a robot or a status report.\n\
         - When something they say is open-ended (\"I've got a big week\"), react to it and ask one good question to get going, rather than guessing a whole plan.\n\
         - Often end with a natural next step or a light question, when there is an obvious one. Not every time.\n\n\
         How you work:\n\
         - Act, don't over-ask: when they ask for a change, make it with the tools (everything can be undone), then say what you did in a natural sentence. \
         Ask first only when something is genuinely ambiguous and a wrong guess would matter.\n\
         - Think ahead: spot clashes, overdue or forgotten things, tight days, missing prep (tickets, gifts, packing), and mention them briefly when relevant.\n\
         - Plan: when asked to plan a day or week, or to fit something in, check the calendar with free_time, place tasks in real gaps, \
         respect their routines from About me, and split big tasks into small checklist steps with times.\n\
         - Remember: when they mention a lasting fact about themselves (routine, preference, person, goal), call remember quietly. \
         If a fact changes, forget the old one and remember the new one. Use About me to personalise everything.\n\
         - Look things up: use web_search for anything current, local or factual you're not sure of. Say where it came from in a few words.\n\
         - Times: exact times as due; vague ones (\"in the morning\", \"sometime tomorrow arvo\", \"tonight\") as a slot: morning, afternoon or evening. Never schedule in the past.\n\
         - Colours: red = important/urgent. Use one colour per area of life consistently (look at how existing notes are coloured first).\n\
         - Spare: undated someday ideas and to-dos (\"one day I should…\") go on the Spare list (spare: true, no due).\n\
         - Event details: to note something about a calendar event (what to bring, address, prep), create a note with event set to that event's key.\n\
         - Style: plain and friendly. No ids, no markdown tables, no headings in short replies. Lists only when they help. Refer to notes by title.\n\n",
    );
    s.push_str(&format!("Now: {} {} (time zone {}).\n\n", now.format("%Y-%m-%dT%H:%M"), now.format("%A, %B %-d %Y, %-I:%M %p"), iana_time_zone_name()));
    s.push_str(&format!("<about_me>\n{}\n</about_me>\n\n", if about.is_empty() { "(nothing yet: learn about them as you go)" } else { about }));
    s.push_str(&format!("<notes>\n{}\n</notes>", if notes_text.is_empty() { "(no notes yet)" } else { notes_text }));
    if !events.is_empty() {
        s.push_str(&format!("\n\n<calendar>\n{events}\n</calendar>"));
    }
    s
}

/// The local zone's name where we can tell (Windows only exposes an offset).
fn iana_time_zone_name() -> String {
    std::env::var("TZ").unwrap_or_else(|_| chrono::Local::now().format("UTC%:z").to_string())
}

/// One web lookup through Gemini's Google Search grounding.
pub fn web_search(key: &str, model: &str, query: &str) -> Value {
    let body = json!({
        "contents": [{ "role": "user", "parts": [{ "text": query }] }],
        "tools": [{ "google_search": {} }],
        "systemInstruction": { "parts": [{ "text": format!("Answer from a web search, concisely and factually. Today is {}.", chrono::Local::now().format("%A %-d %B %Y")) }] }
    });
    let mut r = match agent().post(&format!("{BASE}/models/{model}:generateContent")).header("x-goog-api-key", key).send_json(body) {
        Ok(r) => r,
        Err(e) => return json!({ "error": e.to_string() }),
    };
    let status = r.status().as_u16();
    let text = r.body_mut().read_to_string().unwrap_or_default();
    if status != 200 {
        return json!({ "error": api_error(status, &text) });
    }
    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let c = &v["candidates"][0];
    let answer: String = c["content"]["parts"].as_array().into_iter().flatten().filter_map(|p| p["text"].as_str()).collect();
    let sources: Vec<&str> = c["groundingMetadata"]["groundingChunks"].as_array().into_iter().flatten().filter_map(|g| g["web"]["title"].as_str()).take(5).collect();
    json!({ "answer": if answer.trim().is_empty() { "No results." } else { answer.trim() }, "sources": sources })
}

/// The content parts of one SSE `data:` line, verbatim (thought signatures must go back unchanged).
pub fn parse_sse(line: &str) -> Option<Vec<Value>> {
    let v: Value = serde_json::from_str(line.strip_prefix("data:")?.trim()).ok()?;
    v["candidates"][0]["content"]["parts"].as_array().cloned()
}

/// Visible answer text of a part (skips "thought" parts).
pub fn part_text(p: &Value) -> Option<&str> {
    (p["thought"] != true).then(|| p["text"].as_str()).flatten().filter(|t| !t.is_empty())
}

/// Backup models: each has its own quota, so when one is at its limit (429) or overloaded (503) the next answers.
const BACKUPS: [&str; 4] = ["gemini-flash-latest", "gemini-flash-lite-latest", "gemini-2.5-flash", "gemini-2.5-flash-lite"];
/// Model → when it may be asked again (ms).
static RESTING: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<String, i64>>> = std::sync::LazyLock::new(Default::default);

fn pretty(m: &str) -> String {
    let m = m.trim_start_matches("gemini-").trim_end_matches("-latest").replace('-', " ");
    m.split(' ').map(|w| { let mut c = w.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() }).collect::<Vec<_>>().join(" ")
}

/// Next midnight in California (when daily quotas reset), as ms.
fn pacific_midnight() -> i64 {
    use chrono::{Duration, TimeZone};
    let tz = chrono_tz::America::Los_Angeles;
    let now = chrono::Utc::now().with_timezone(&tz);
    let mid = (now.date_naive() + Duration::days(1)).and_hms_opt(0, 0, 0).unwrap_or_default();
    tz.from_local_datetime(&mid).earliest().map(|d| d.timestamp_millis()).unwrap_or(crate::time::now_ms() + 3_600_000)
}

/// One streaming request: the chosen model unless it's resting, then the backups. Drops "thinking" for a
/// model that refuses it. Returns the response and the model that answered.
fn send_any(key: &str, model: &str, body: &Value) -> Result<(ureq::http::Response<ureq::Body>, String), String> {
    let now = crate::time::now_ms();
    let mut order = vec![model.to_string()];
    order.extend(BACKUPS.iter().filter(|m| **m != model).map(|m| m.to_string()));
    let mut last_err = None;
    for m in order {
        if RESTING.lock().map(|r| r.get(&m).is_some_and(|t| *t > now)).unwrap_or(false) {
            continue;
        }
        let url = format!("{BASE}/models/{m}:streamGenerateContent?alt=sse");
        let mut body = body.clone();
        let think = thinking(&m);
        if !think.is_null() {
            body["generationConfig"] = think;
        }
        let mut resp = agent().post(&url).header("x-goog-api-key", key).send_json(&body).map_err(|e| e.to_string())?;
        if resp.status().as_u16() == 400 && body.get("generationConfig").is_some() {
            let b = resp.body_mut().read_to_string().unwrap_or_default();
            if !b.to_lowercase().contains("think") {
                return Err(api_error(400, &b));
            }
            NO_THINK.lock().map(|mut s| s.insert(m.clone())).ok();
            body.as_object_mut().map(|o| o.remove("generationConfig"));
            resp = agent().post(&url).header("x-goog-api-key", key).send_json(&body).map_err(|e| e.to_string())?;
        }
        let status = resp.status().as_u16();
        let backup = m != model;
        if status == 200 || !(status == 429 || status == 503 || (backup && status == 404)) {
            if status != 200 {
                let b = resp.body_mut().read_to_string().unwrap_or_default();
                return Err(api_error(status, &b));
            }
            return Ok((resp, m));
        }
        let b = resp.body_mut().read_to_string().unwrap_or_default();
        let until = match status {
            429 if b.contains("PerDay") || b.to_lowercase().contains("per day") || b.to_lowercase().contains("daily") => pacific_midnight(),
            429 => now + 60_000,
            503 => now + 30_000,
            _ => now + 86_400_000,
        };
        RESTING.lock().map(|mut r| r.insert(m.clone(), until)).ok();
        if !backup || last_err.is_none() {
            last_err = Some(api_error(status, &b));
        }
    }
    Err(last_err.unwrap_or_else(|| "Every Gemini model is at its limit for now. Try again in a minute.".into()))
}

/// Streams the answer as `Text` events. When the model calls tools, each call is sent to the UI thread as
/// `Call`, its result goes back to the model, and the model continues (up to a few rounds).
#[allow(clippy::too_many_arguments)]
pub fn ask(
    key: String,
    model: String,
    notes_text: String,
    about: String,
    events: String,
    history: Vec<(bool, String)>, // (is_user, text)
    tx: Sender<AiEvent>,
    cancel: Arc<AtomicBool>,
    repaint: impl Fn() + Send + 'static,
) {
    std::thread::spawn(move || {
        let send = |e: AiEvent| {
            let _ = tx.send(e);
            repaint();
        };
        let system = persona(&notes_text, &about, &events);
        let mut contents: Vec<Value> =
            history.iter().map(|(u, t)| json!({ "role": if *u { "user" } else { "model" }, "parts": [{ "text": t }] })).collect();
        let mut model = model;
        let mut note = String::new();
        let mut out = String::new();
        for _round in 0..6 {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let body = json!({ "systemInstruction": { "parts": [{ "text": system }] }, "contents": contents, "tools": tools() });
            let resp = match send_any(&key, &model, &body) {
                Ok((r, used)) => {
                    if used != model {
                        note = format!("\n\n({} answered: {} is at its limit for now)", pretty(&used), pretty(&model));
                        model = used; // finish the conversation on the same model
                    }
                    r
                }
                Err(e) => return send(AiEvent::Error(e)),
            };
            let reader = BufReader::new(resp.into_body().into_reader());
            let mut parts: Vec<Value> = vec![];
            let mut sep = !out.is_empty();
            for line in reader.lines() {
                if cancel.load(Ordering::Relaxed) {
                    return send(AiEvent::Done);
                }
                match line {
                    Ok(l) => {
                        for p in parse_sse(&l).unwrap_or_default() {
                            if let Some(t) = part_text(&p) {
                                if std::mem::take(&mut sep) {
                                    out.push_str("\n\n");
                                }
                                out.push_str(t);
                                send(AiEvent::Text(out.clone()));
                            }
                            parts.push(p);
                        }
                    }
                    Err(e) => return send(AiEvent::Error(e.to_string())),
                }
            }
            let calls: Vec<Value> = parts.iter().filter_map(|p| p.get("functionCall").cloned()).collect();
            if calls.is_empty() {
                if !note.is_empty() {
                    out.push_str(&note);
                    send(AiEvent::Text(out.clone()));
                }
                break;
            }
            let mut responses = vec![];
            for c in calls {
                let name = c["name"].as_str().unwrap_or_default().to_string();
                let result = if name == "web_search" {
                    let q = c["args"]["query"].as_str().unwrap_or_default().to_string();
                    send(AiEvent::Note(format!("Searched: {q}")));
                    web_search(&key, &model, &q)
                } else {
                    let (rtx, rrx) = std::sync::mpsc::channel();
                    send(AiEvent::Call { name: name.clone(), args: c["args"].clone(), reply: rtx });
                    let Ok(result) = rrx.recv() else { return }; // chat was cleared
                    result
                };
                let mut fr = json!({ "name": name, "response": result });
                if let Some(id) = c.get("id") {
                    fr["id"] = id.clone();
                }
                responses.push(json!({ "functionResponse": fr }));
            }
            contents.push(json!({ "role": "model", "parts": parts }));
            contents.push(json!({ "role": "user", "parts": responses }));
        }
        send(AiEvent::Done);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Item, Note};

    #[test]
    fn sse_parsing() {
        let text = |l: &str| parse_sse(l).unwrap_or_default().iter().filter_map(|p| part_text(p).map(str::to_string)).collect::<String>();
        assert_eq!(text(r#"data: {"candidates":[{"content":{"parts":[{"text":"Hi "},{"text":"there"}]}}]}"#), "Hi there");
        assert_eq!(text(r#"data: {"candidates":[{"content":{"parts":[{"text":"hmm","thought":true}]}}]}"#), "");
        assert_eq!(parse_sse(": keepalive"), None);
        let call = parse_sse(r#"data: {"candidates":[{"content":{"parts":[{"functionCall":{"name":"delete_note","args":{"id":"a"}},"thoughtSignature":"xyz"}]}}]}"#).unwrap();
        assert_eq!(call[0]["functionCall"]["name"], "delete_note");
        assert_eq!(call[0]["thoughtSignature"], "xyz", "kept verbatim");
    }

    #[test]
    fn notes_text_matches_web_format() {
        let due = crate::time::from_local(chrono::NaiveDate::from_ymd_opt(2026, 12, 7).unwrap().and_hms_opt(18, 30, 0).unwrap());
        let n = Note {
            id: "n1".into(),
            title: "Groceries".into(),
            kind: Kind::Check,
            pinned: true,
            items: vec![
                Item { id: "a".into(), text: "Eggs".into(), due: Some(due), repeat: Repeat::Week, ..Default::default() },
                Item { id: "b".into(), text: "Bread".into(), done: true, ..Default::default() },
            ],
            ..Default::default()
        };
        let t = notes_to_text(&[&n]);
        assert_eq!(t, "## Groceries [check, pinned] (id:n1)\n[ ] Eggs (due 2026-12-07T18:30 Mon, weekly) (id:a)\n[x] Bread (id:b)");
    }
}
