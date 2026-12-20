//! Calendars next to your notes: iCal / webcal links (Google "secret address", iCloud public
//! calendars, Outlook…), a Notion database, or an uploaded .ics file.
//! The source list syncs through the Gist (memory-calendars.json, same JSON as the phone app);
//! fetched events are cached in %APPDATA%\Memory\calendars-cache.json.

use crate::model::{data_dir, write_atomic, Note, Repeat};
use crate::time::{from_local, now_ms, step};
use chrono::{DateTime, Datelike, Days, Duration as CDur, Local, Months, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Weekday};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

pub const DAY: i64 = 86_400_000;

fn is_false(b: &bool) -> bool {
    !*b
}
fn de_ts<'de, D: Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
    Ok(f64::deserialize(d)? as i64)
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Source {
    pub id: String,
    /// "ics" | "notion" | "file"
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub database: Option<String>,
    #[serde(default, rename = "dateProp", skip_serializing_if = "Option::is_none")]
    pub date_prop: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ics: Option<String>,
    /// Soft highlight (unset: picked from the id, the same on every device).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub off: bool,
    #[serde(default, deserialize_with = "de_ts")]
    pub updated: i64,
    #[serde(default, skip_serializing_if = "is_false")]
    pub deleted: bool,
}

impl Source {
    pub fn label(&self) -> &'static str {
        match self.kind.as_str() {
            "notion" => "Notion",
            "google" => "Google account",
            "file" => "Uploaded file",
            _ => "Calendar link",
        }
    }
}

#[derive(Serialize, Deserialize, Default)]
pub struct CalDoc {
    #[serde(default)]
    pub v: u32,
    #[serde(default)]
    pub sources: Vec<Source>,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Event {
    pub src: String,
    /// iCal UID / Notion page id: links notes written onto the event.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub uid: String,
    pub title: String,
    pub start: i64,
    /// Exclusive.
    pub end: i64,
    #[serde(rename = "allDay")]
    pub all_day: bool,
    #[serde(default, rename = "where", skip_serializing_if = "String::is_empty")]
    pub place: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Cached {
    pub at: i64,
    pub from: i64,
    pub to: i64,
    #[serde(default)]
    pub err: String,
    #[serde(default)]
    pub events: Vec<Event>,
}

/// Soft highlight colours, one per calendar.
pub const HLS: [&str; 7] = ["sky", "sage", "rose", "sand", "lilac", "mint", "peach"];

/// A calendar's highlight from its id alone (same rule as the phone app).
pub fn hl_hash(id: &str) -> &'static str {
    let mut h: u32 = 0;
    for c in id.encode_utf16() {
        h = h.wrapping_mul(31).wrapping_add(c as u32);
    }
    HLS[(h % HLS.len() as u32) as usize]
}

/// Ties a note to one occurrence of an event (same as the phone app).
pub fn event_key(src: &str, uid: &str, title: &str, start: i64) -> String {
    format!("{src}|{}|{start}", if uid.is_empty() { title } else { uid })
}

/// First line of a note's text, for showing under an event.
pub fn gist(n: &Note) -> String {
    let t = if n.kind == crate::model::Kind::Note {
        n.body.clone()
    } else {
        n.items.iter().filter(|i| !i.done && !i.text.trim().is_empty()).map(|i| i.text.as_str()).collect::<Vec<_>>().join(" · ")
    };
    t.trim().lines().next().map(String::from).filter(|s| !s.is_empty()).unwrap_or_else(|| n.title.clone())
}

/// One calendar entry for a day: an event, or a timed note / list item.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Entry {
    pub title: String,
    pub sub: String,
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
    /// Set for Memory notes / items.
    pub note: Option<String>,
    pub item: Option<String>,
    pub check: bool,
    /// Marked important: a red dot instead of a black one.
    pub important: bool,
    /// Dot colour of a note entry ("ink", "red", …).
    pub color: String,
    /// Soft highlight of a calendar event.
    pub hl: Option<String>,
    /// Rough time of day instead of an exact time.
    pub slot: Option<String>,
    /// Your notes on a calendar event: (note id, first line).
    pub detail: Option<(String, String)>,
    /// Calendar source id and event uid (events only).
    pub src: String,
    pub uid: String,
}

impl Entry {
    pub fn is_memory(&self) -> bool {
        self.note.is_some()
    }
}

/* ---------------- store ---------------- */

pub struct CalStore {
    pub sources: Vec<Source>,
    pub cache: HashMap<String, Cached>,
    parsed: HashMap<String, Vec<VEvent>>,
    pub dirty: bool,
    pub local_rev: u64,
}

fn sources_path() -> PathBuf {
    data_dir().join("calendars.json")
}
pub fn cache_path() -> PathBuf {
    data_dir().join("calendars-cache.json")
}

impl CalStore {
    pub fn load() -> Self {
        let sources = std::fs::read(sources_path()).ok().and_then(|b| serde_json::from_slice::<CalDoc>(&b).ok()).map(|d| d.sources).unwrap_or_default();
        let cache = std::fs::read(cache_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        CalStore { sources, cache, parsed: HashMap::new(), dirty: false, local_rev: 0 }
    }

    pub fn save(&mut self) {
        if !self.dirty {
            return;
        }
        if let Ok(b) = serde_json::to_vec(&CalDoc { v: 1, sources: self.sources.clone() }) {
            if write_atomic(&sources_path(), &b).is_ok() {
                self.dirty = false;
            }
        }
    }

    pub fn save_cache(&self) {
        if let Ok(b) = serde_json::to_vec(&self.cache) {
            let _ = write_atomic(&cache_path(), &b);
        }
    }

    pub fn live(&self) -> Vec<&Source> {
        let mut v: Vec<&Source> = self.sources.iter().filter(|s| !s.deleted).collect();
        v.sort_by_key(|s| s.name.to_lowercase());
        v
    }

    /// A calendar's highlight: chosen, or from its id.
    pub fn hl_of(&self, id: &str) -> &'static str {
        match self.get(id).and_then(|s| s.color.as_deref()) {
            Some(c) => HLS.iter().copied().find(|h| *h == c).unwrap_or_else(|| hl_hash(id)),
            None => hl_hash(id),
        }
    }

    pub fn get(&self, id: &str) -> Option<&Source> {
        self.sources.iter().find(|s| s.id == id)
    }

    pub fn put(&mut self, mut s: Source) {
        s.updated = now_ms().max(self.get(&s.id).map(|o| o.updated + 1).unwrap_or(0));
        match self.sources.iter_mut().find(|o| o.id == s.id) {
            Some(o) => *o = s,
            None => self.sources.push(s),
        }
        self.dirty = true;
        self.local_rev += 1;
    }

    pub fn remove(&mut self, id: &str) {
        if let Some(s) = self.get(id).cloned() {
            self.cache.remove(id);
            self.parsed.remove(id);
            self.save_cache();
            self.put(Source { id: s.id, kind: s.kind, deleted: true, ..Default::default() });
        }
    }

    /// Merge from sync: newest `updated` wins. Returns the ids that changed.
    pub fn merge(&mut self, incoming: Vec<Source>) -> Vec<String> {
        let mut changed = vec![];
        for s in incoming {
            if s.id.is_empty() {
                continue;
            }
            match self.sources.iter_mut().find(|o| o.id == s.id) {
                Some(o) if o.updated >= s.updated => {}
                Some(o) => {
                    changed.push(s.id.clone());
                    *o = s;
                }
                None => {
                    changed.push(s.id.clone());
                    self.sources.push(s);
                }
            }
        }
        for id in &changed {
            self.parsed.remove(id);
            if self.get(id).is_some_and(|s| s.deleted) {
                self.cache.remove(id);
            }
        }
        if !changed.is_empty() {
            self.dirty = true; // callers that own the files save; the wallpaper's merge stays in memory
        }
        changed
    }

    /// Store a fetch result.
    pub fn apply(&mut self, id: &str, res: FetchResult) {
        let prev = self.cache.remove(id).unwrap_or_default();
        let c = match res.events {
            Ok(events) => {
                if let Some(p) = res.parsed {
                    self.parsed.insert(id.to_string(), p);
                }
                Cached { at: now_ms(), from: res.from, to: res.to, err: String::new(), events }
            }
            Err(err) => Cached { at: now_ms(), err, ..prev },
        };
        self.cache.insert(id.to_string(), c);
        self.save_cache();
    }

    /// Events from all visible sources overlapping [from, to).
    pub fn events(&mut self, from: i64, to: i64) -> Vec<(Event, String)> {
        let mut out = vec![];
        let ids: Vec<String> = self.sources.iter().filter(|s| !s.deleted && !s.off).map(|s| s.id.clone()).collect();
        for id in ids {
            let name = self.get(&id).map(|s| s.name.clone()).unwrap_or_default();
            let cached = self.cache.get(&id);
            let covered = cached.is_some_and(|c| c.from <= from && c.to >= to && c.err.is_empty());
            if !covered {
                // Uploaded files can always be expanded for any range.
                if !self.parsed.contains_key(&id) {
                    if let Some(text) = self.get(&id).and_then(|s| s.ics.clone()) {
                        self.parsed.insert(id.clone(), parse_ics(&text));
                    }
                }
                if let Some(p) = self.parsed.get(&id) {
                    out.extend(expand(p, &id, from, to).into_iter().map(|e| (e, name.clone())));
                    continue;
                }
            }
            if let Some(c) = self.cache.get(&id) {
                out.extend(c.events.iter().filter(|e| e.end > from && e.start < to).cloned().map(|e| (e, name.clone())));
            }
        }
        out
    }

    /// Notes and events overlapping [from, to): all-day first, then by time.
    pub fn entries(&mut self, notes: &[&Note], from: i64, to: i64) -> Vec<Entry> {
        let mut out = note_entries(notes, from, to);
        let details: HashMap<String, &Note> =
            notes.iter().filter(|n| !n.hidden()).filter_map(|n| n.event.as_ref().map(|ev| (event_key(&ev.src, &ev.uid, &ev.title, ev.start), *n))).collect();
        for (e, name) in self.events(from, to) {
            let detail = details.get(&event_key(&e.src, &e.uid, &e.title, e.start)).map(|n| (n.id.clone(), gist(n)));
            let hl = Some(self.hl_of(&e.src).to_string());
            out.push(Entry {
                title: e.title,
                sub: [e.place, name].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · "),
                start: e.start,
                end: e.end,
                all_day: e.all_day,
                hl,
                detail,
                src: e.src,
                uid: e.uid,
                ..Default::default()
            });
        }
        out.sort_by(|a, b| b.all_day.cmp(&a.all_day).then(a.start.cmp(&b.start)).then(a.title.cmp(&b.title)));
        out
    }

    /// Upcoming calendar events as text for the assistant, with keys it can attach notes to.
    pub fn events_text(&mut self, days: i64) -> String {
        let now = now_ms();
        let mut evs = self.events(now - DAY, now + days * DAY);
        evs.sort_by_key(|(e, _)| e.start);
        evs.iter()
            .take(150)
            .map(|(e, name)| {
                let when = if e.all_day {
                    crate::time::local(e.start).format("%Y-%m-%d all day").to_string()
                } else {
                    format!("{}–{}", crate::time::local(e.start).format("%Y-%m-%d %H:%M"), crate::time::local(e.end).format("%H:%M"))
                };
                let place = if e.place.is_empty() { String::new() } else { format!(" @ {}", e.place) };
                format!("- {when} {}{place} ({name}) [event:{}]", e.title, event_key(&e.src, &e.uid, &e.title, e.start))
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn needs_fetch(&self, max_age_ms: i64) -> Vec<Source> {
        self.sources
            .iter()
            .filter(|s| !s.deleted && !s.off)
            .filter(|s| self.cache.get(&s.id).is_none_or(|c| now_ms() - c.at > max_age_ms))
            .cloned()
            .collect()
    }
}

pub fn note_entries(notes: &[&Note], from: i64, to: i64) -> Vec<Entry> {
    let mut out = vec![];
    let mut add = |due: i64, repeat: Repeat, e: Entry| {
        let mut t = due;
        for _ in 0..2000 {
            if t >= to {
                break;
            }
            if t >= from {
                out.push(Entry { start: t, end: t, ..e.clone() });
            }
            match step(t, repeat) {
                Some(n) if n > t => t = n,
                _ => break,
            }
        }
    };
    for n in notes.iter().filter(|n| !n.hidden()) {
        if let Some(d) = n.due {
            let color = n.color_key().to_string();
            add(d, n.repeat, Entry { title: n.display_title().into(), note: Some(n.id.clone()), important: color == "red", color, slot: n.slot.clone(), ..Default::default() });
        }
        for it in &n.items {
            if let Some(d) = it.due {
                if it.done {
                    continue;
                }
                let title = if it.text.is_empty() { "…".to_string() } else { it.text.clone() };
                let color = n.color_key().to_string();
                add(
                    d,
                    it.repeat,
                    Entry {
                        title,
                        sub: n.title.clone(),
                        note: Some(n.id.clone()),
                        item: Some(it.id.clone()),
                        check: n.kind == crate::model::Kind::Check,
                        important: color == "red",
                        color,
                        slot: it.slot.clone(),
                        ..Default::default()
                    },
                );
            }
        }
    }
    out
}

/* ---------------- fetching ---------------- */

pub struct FetchResult {
    pub from: i64,
    pub to: i64,
    pub events: Result<Vec<Event>, String>,
    parsed: Option<Vec<VEvent>>,
}

/// Events are fetched and kept until the end of this year (a year and a half ahead at least).
pub const UNTIL_YEAR: i32 = 2030;

/// The window fetched and cached: half a year back, through the end of UNTIL_YEAR.
pub fn window() -> (i64, i64) {
    let today = from_local(Local::now().date_naive().and_time(NaiveTime::MIN));
    let end = from_local(NaiveDate::from_ymd_opt(UNTIL_YEAR + 1, 1, 1).unwrap().and_time(NaiveTime::MIN));
    (today - 183 * DAY, end.max(today + 550 * DAY))
}

fn get_text(agent: &ureq::Agent, url: &str) -> Result<(u16, String), String> {
    let mut r = agent.get(url).header("User-Agent", "Memory").call().map_err(|e| format!("Offline or network error ({e})"))?;
    let status = r.status().as_u16();
    let text = r.body_mut().with_config().limit(30 * 1024 * 1024).read_to_string().map_err(|e| e.to_string())?;
    Ok((status, text))
}

/// Google's "public address" only works for calendars shared publicly; otherwise it's a 404.
fn is_google_public(url: &str) -> bool {
    let u = url.to_ascii_lowercase();
    u.contains("calendar.google.com") && u.contains("/public/")
}

const GOOGLE_PUBLIC: &str = "That's Google's public address, which only works for public calendars. In Google Calendar: Settings → your calendar → Integrate calendar → copy \"Secret address in iCal format\".";

/// Blocking: fetch one source over the cache window.
pub fn fetch(s: &Source, agent: &ureq::Agent) -> FetchResult {
    let (from, to) = window();
    let mut parsed = None;
    let events = (|| -> Result<Vec<Event>, String> {
        match s.kind.as_str() {
            "notion" => notion(s, agent, from, to),
            "google" => Ok(crate::google::calendar_events(agent, from, to)?
                .into_iter()
                .map(|e| Event { src: s.id.clone(), uid: e.id, title: e.title, start: e.start, end: e.end, all_day: e.all_day, place: e.place })
                .collect()),
            kind => {
                let text = if kind == "file" {
                    s.ics.clone().unwrap_or_default()
                } else {
                    let url = s.url.clone().unwrap_or_default();
                    let url = url.trim();
                    let url = if url.to_ascii_lowercase().starts_with("webcal:") { format!("https:{}", &url[7..]) } else { url.to_string() };
                    let (status, text) = get_text(agent, &url)?;
                    match status {
                        200 => text,
                        404 if is_google_public(&url) => return Err(GOOGLE_PUBLIC.into()),
                        404 => return Err("Link not found (404)".into()),
                        s => return Err(format!("Couldn't load ({s})")),
                    }
                };
                if !text.to_ascii_uppercase().contains("BEGIN:VCALENDAR") {
                    return Err("That isn't a calendar (.ics) link.".into());
                }
                let p = parse_ics(&text);
                let ev = expand(&p, &s.id, from, to);
                parsed = Some(p);
                Ok(ev)
            }
        }
    })();
    FetchResult { from, to, events, parsed }
}

/// Accepts a raw id or any notion.so link to the database.
pub fn notion_id(s: &str) -> String {
    let path: String = s.split(['?', '#']).next().unwrap_or("").replace('-', "");
    let bytes: Vec<char> = path.chars().collect();
    let mut last = None;
    let mut run = 0;
    for (i, c) in bytes.iter().enumerate() {
        if c.is_ascii_hexdigit() {
            run += 1;
            if run >= 32 {
                last = Some(i + 1 - 32);
            }
        } else {
            run = 0;
        }
    }
    match last {
        Some(i) => bytes[i..i + 32].iter().collect::<String>().to_lowercase(),
        None => s.trim().to_string(),
    }
}

fn notion(s: &Source, agent: &ureq::Agent, from: i64, to: i64) -> Result<Vec<Event>, String> {
    let db = notion_id(s.database.as_deref().unwrap_or(""));
    let auth = format!("Bearer {}", s.token.as_deref().unwrap_or("").trim());
    let read = |r: Result<ureq::http::Response<ureq::Body>, ureq::Error>| -> Result<Value, String> {
        let mut r = r.map_err(|e| format!("Offline or network error ({e})"))?;
        let status = r.status().as_u16();
        let text = r.body_mut().with_config().limit(30 * 1024 * 1024).read_to_string().map_err(|e| e.to_string())?;
        let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        match status {
            200 => Ok(v),
            401 => Err("Notion secret rejected.".into()),
            404 => Err("Database not found. In Notion, open the database → ••• → Connections → add your integration.".into()),
            s => Err(v["message"].as_str().map(String::from).unwrap_or_else(|| format!("Notion {s}"))),
        }
    };
    let meta = read(agent.get(&format!("https://api.notion.com/v1/databases/{db}")).header("Authorization", &auth).header("Notion-Version", "2022-06-28").call())?;
    let props = meta["properties"].as_object().cloned().unwrap_or_default();
    let title_prop = props.iter().find(|(_, v)| v["type"] == "title").map(|(k, _)| k.clone());
    let date_prop = match s.date_prop.as_deref().filter(|p| props.contains_key(*p)) {
        Some(p) => p.to_string(),
        None => props.iter().find(|(_, v)| v["type"] == "date").map(|(k, _)| k.clone()).ok_or("This database has no Date property.")?,
    };
    let iso = |t: i64| crate::time::local(t).format("%Y-%m-%d").to_string();
    let mut out = vec![];
    let mut cursor: Option<String> = None;
    for _ in 0..60 {
        let mut body = json!({
            "page_size": 100,
            "filter": { "and": [
                { "property": date_prop, "date": { "on_or_after": iso(from) } },
                { "property": date_prop, "date": { "before": iso(to) } }
            ]}
        });
        if let Some(c) = &cursor {
            body["start_cursor"] = json!(c);
        }
        let j = read(
            agent
                .post(&format!("https://api.notion.com/v1/databases/{db}/query"))
                .header("Authorization", &auth)
                .header("Notion-Version", "2022-06-28")
                .send_json(body),
        )?;
        for p in j["results"].as_array().cloned().unwrap_or_default() {
            let d = &p["properties"][&date_prop]["date"];
            let Some(start_s) = d["start"].as_str() else { continue };
            let all_day = start_s.len() <= 10;
            let at = |x: &str| -> Option<i64> {
                if x.len() <= 10 {
                    NaiveDate::parse_from_str(x, "%Y-%m-%d").ok().map(|d| from_local(d.and_time(NaiveTime::MIN)))
                } else {
                    DateTime::parse_from_rfc3339(x).ok().map(|d| d.timestamp_millis())
                }
            };
            let Some(start) = at(start_s) else { continue };
            let end = d["end"].as_str().and_then(at).map(|e| e + if all_day { DAY } else { 0 }).unwrap_or(start + if all_day { DAY } else { 3_600_000 });
            let title = title_prop
                .as_ref()
                .and_then(|t| p["properties"][t]["title"].as_array())
                .map(|a| a.iter().filter_map(|x| x["plain_text"].as_str()).collect::<String>())
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| "Untitled".into());
            let uid = p["id"].as_str().unwrap_or("").to_string();
            out.push(Event { src: s.id.clone(), uid, title, start, end, all_day, place: String::new() });
        }
        if j["has_more"] != true {
            break;
        }
        cursor = j["next_cursor"].as_str().map(String::from);
    }
    Ok(out)
}

/* ---------------- iCalendar ---------------- */

#[derive(Clone, Debug)]
enum Zone {
    Utc,
    Tz(chrono_tz::Tz),
    Local,
}

impl Zone {
    fn of(tzid: Option<&str>) -> Zone {
        let Some(id) = tzid.map(|t| t.trim_matches('"')) else { return Zone::Local };
        if id.eq_ignore_ascii_case("UTC") || id.eq_ignore_ascii_case("GMT") || id == "Etc/UTC" {
            return Zone::Utc;
        }
        // "Australia/Sydney", "/mozilla.org/20050126_1/Australia/Sydney", Windows names.
        let parts: Vec<&str> = id.split('/').collect();
        for i in 0..parts.len() {
            if let Ok(tz) = parts[i..].join("/").parse::<chrono_tz::Tz>() {
                return Zone::Tz(tz);
            }
        }
        windows_zone(id).and_then(|n| n.parse().ok()).map(Zone::Tz).unwrap_or(Zone::Local)
    }

    fn ms(&self, n: NaiveDateTime) -> i64 {
        match self {
            Zone::Utc => n.and_utc().timestamp_millis(),
            Zone::Tz(tz) => tz
                .from_local_datetime(&n)
                .earliest()
                .or_else(|| tz.from_local_datetime(&(n + CDur::hours(1))).earliest())
                .map(|d| d.timestamp_millis())
                .unwrap_or_else(|| n.and_utc().timestamp_millis()),
            Zone::Local => from_local(n),
        }
    }
}

fn windows_zone(id: &str) -> Option<&'static str> {
    const MAP: &[(&str, &str)] = &[
        ("AUS Eastern Standard Time", "Australia/Sydney"),
        ("E. Australia Standard Time", "Australia/Brisbane"),
        ("Cen. Australia Standard Time", "Australia/Adelaide"),
        ("AUS Central Standard Time", "Australia/Darwin"),
        ("W. Australia Standard Time", "Australia/Perth"),
        ("Tasmania Standard Time", "Australia/Hobart"),
        ("New Zealand Standard Time", "Pacific/Auckland"),
        ("Pacific Standard Time", "America/Los_Angeles"),
        ("Mountain Standard Time", "America/Denver"),
        ("Central Standard Time", "America/Chicago"),
        ("Eastern Standard Time", "America/New_York"),
        ("GMT Standard Time", "Europe/London"),
        ("W. Europe Standard Time", "Europe/Berlin"),
        ("Romance Standard Time", "Europe/Paris"),
        ("Central Europe Standard Time", "Europe/Budapest"),
        ("Tokyo Standard Time", "Asia/Tokyo"),
        ("China Standard Time", "Asia/Shanghai"),
        ("Singapore Standard Time", "Asia/Singapore"),
        ("India Standard Time", "Asia/Kolkata"),
    ];
    MAP.iter().find(|(w, _)| w.eq_ignore_ascii_case(id)).map(|(_, i)| *i)
}

#[derive(Clone, Debug)]
struct Prop {
    name: String,
    params: Vec<(String, String)>,
    value: String,
}

impl Prop {
    fn param(&self, k: &str) -> Option<&str> {
        self.params.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)).map(|(_, v)| v.as_str())
    }
}

#[derive(Clone, Debug)]
struct Stamp {
    naive: NaiveDateTime,
    zone: Zone,
    date: bool,
}

impl Stamp {
    fn ms(&self) -> i64 {
        self.zone.ms(self.naive)
    }
    fn parse(p: &Prop) -> Option<Stamp> {
        Self::parse_value(p.value.trim(), p.param("TZID"), p.param("VALUE"))
    }
    fn parse_value(v: &str, tzid: Option<&str>, value: Option<&str>) -> Option<Stamp> {
        let v = v.trim();
        if v.len() == 8 || value.is_some_and(|x| x.eq_ignore_ascii_case("DATE")) {
            let d = NaiveDate::parse_from_str(&v[..8.min(v.len())], "%Y%m%d").ok()?;
            return Some(Stamp { naive: d.and_time(NaiveTime::MIN), zone: Zone::Local, date: true });
        }
        let (body, utc) = match v.strip_suffix('Z').or_else(|| v.strip_suffix('z')) {
            Some(b) => (b, true),
            None => (v, false),
        };
        let naive = NaiveDateTime::parse_from_str(body, "%Y%m%dT%H%M%S").ok()?;
        Some(Stamp { naive, zone: if utc { Zone::Utc } else { Zone::of(tzid) }, date: false })
    }
}

#[derive(Clone, Debug)]
struct VEvent {
    uid: String,
    summary: String,
    location: String,
    start: Stamp,
    /// Length in ms (timed) or days (all-day).
    len: i64,
    rrule: Option<String>,
    exdates: Vec<i64>,
    rdates: Vec<Stamp>,
    recurrence_id: Option<i64>,
    cancelled: bool,
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('n') | Some('N') => out.push('\n'),
                Some(x) => out.push(x),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn split_params(head: &str) -> (String, Vec<(String, String)>) {
    let mut parts = vec![];
    let mut cur = String::new();
    let mut quoted = false;
    for c in head.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                cur.push(c)
            }
            ';' if !quoted => parts.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    parts.push(cur);
    let name = parts.remove(0).to_ascii_uppercase();
    let params = parts
        .into_iter()
        .filter_map(|p| p.split_once('=').map(|(k, v)| (k.to_ascii_uppercase(), v.trim_matches('"').to_string())))
        .collect();
    (name, params)
}

fn parse_duration(s: &str) -> Option<i64> {
    // RFC 5545: [+-]P[nW][nD][T[nH][nM][nS]]
    let s = s.trim();
    let (neg, s) = match s.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, s.strip_prefix('+').unwrap_or(s)),
    };
    let s = s.strip_prefix('P')?;
    let mut ms = 0i64;
    let mut num = String::new();
    let mut time = false;
    for c in s.chars() {
        match c {
            'T' => time = true,
            '0'..='9' => num.push(c),
            u => {
                let n: i64 = num.parse().ok()?;
                num.clear();
                ms += n * match (u, time) {
                    ('W', _) => 7 * DAY,
                    ('D', _) => DAY,
                    ('H', true) => 3_600_000,
                    ('M', true) => 60_000,
                    ('S', true) => 1000,
                    _ => return None,
                };
            }
        }
    }
    Some(if neg { -ms } else { ms })
}

fn parse_ics(text: &str) -> Vec<VEvent> {
    // Unfold continuation lines.
    let mut lines: Vec<String> = vec![];
    for raw in text.split('\n') {
        let l = raw.strip_suffix('\r').unwrap_or(raw);
        if (l.starts_with(' ') || l.starts_with('\t')) && !lines.is_empty() {
            lines.last_mut().unwrap().push_str(&l[1..]);
        } else {
            lines.push(l.to_string());
        }
    }
    let mut out = vec![];
    let mut depth_other = 0;
    let mut cur: Option<Vec<Prop>> = None;
    for l in lines {
        let Some((head, value)) = l.split_once(':') else { continue };
        let (name, params) = split_params(head);
        match (name.as_str(), value.trim().to_ascii_uppercase().as_str()) {
            ("BEGIN", "VEVENT") if depth_other == 0 => cur = Some(vec![]),
            ("END", "VEVENT") => {
                if let Some(props) = cur.take() {
                    if let Some(e) = build_event(props) {
                        out.push(e);
                    }
                }
            }
            ("BEGIN", _) if cur.is_some() => depth_other += 1, // VALARM inside an event
            ("END", _) if cur.is_some() && depth_other > 0 => depth_other -= 1,
            _ => {
                if depth_other == 0 {
                    if let Some(c) = cur.as_mut() {
                        c.push(Prop { name, params, value: value.to_string() });
                    }
                }
            }
        }
    }
    out
}

fn build_event(props: Vec<Prop>) -> Option<VEvent> {
    let get = |n: &str| props.iter().find(|p| p.name == n);
    let start = Stamp::parse(get("DTSTART")?)?;
    let len = if let Some(end) = get("DTEND").and_then(Stamp::parse) {
        if start.date {
            ((end.naive.date() - start.naive.date()).num_days()).max(1)
        } else {
            (end.ms() - start.ms()).max(0)
        }
    } else if let Some(d) = get("DURATION").and_then(|p| parse_duration(&p.value)) {
        if start.date { (d / DAY).max(1) } else { d.max(0) }
    } else if start.date {
        1
    } else {
        0
    };
    let mut exdates = vec![];
    let mut rdates = vec![];
    for p in &props {
        if p.name == "EXDATE" || p.name == "RDATE" {
            for v in p.value.split(',') {
                if let Some(s) = Stamp::parse_value(v, p.param("TZID"), p.param("VALUE")) {
                    if p.name == "EXDATE" {
                        exdates.push(s.ms());
                    } else if !p.param("VALUE").is_some_and(|x| x.eq_ignore_ascii_case("PERIOD")) {
                        rdates.push(s);
                    }
                }
            }
        }
    }
    Some(VEvent {
        uid: get("UID").map(|p| p.value.trim().to_string()).unwrap_or_default(),
        summary: get("SUMMARY").map(|p| unescape(p.value.trim())).filter(|s| !s.is_empty()).unwrap_or_else(|| "Busy".into()),
        location: get("LOCATION").map(|p| unescape(p.value.trim())).unwrap_or_default(),
        rrule: get("RRULE").map(|p| p.value.clone()),
        recurrence_id: get("RECURRENCE-ID").and_then(Stamp::parse).map(|s| s.ms()),
        cancelled: get("STATUS").is_some_and(|p| p.value.trim().eq_ignore_ascii_case("CANCELLED")),
        start,
        len,
        exdates,
        rdates,
    })
}

fn occurrence(e: &VEvent, src: &str, naive: NaiveDateTime) -> Event {
    let start = e.start.zone.ms(naive);
    let end = if e.start.date { e.start.zone.ms(naive + CDur::days(e.len)) } else { start + e.len };
    Event { src: src.into(), uid: e.uid.clone(), title: e.summary.clone(), start, end: if end > start { end } else { start }, all_day: e.start.date, place: e.location.clone() }
}

/// Every occurrence overlapping [from, to).
fn expand(events: &[VEvent], src: &str, from: i64, to: i64) -> Vec<Event> {
    // Moved / cancelled instances of a series, keyed by (uid, original start).
    let overridden: HashSet<(String, i64)> = events.iter().filter_map(|e| e.recurrence_id.map(|r| (e.uid.clone(), r))).collect();
    let mut out = vec![];
    for e in events {
        if e.cancelled {
            continue; // a cancelled series, or a cancelled instance (still listed in `overridden`)
        }
        if e.recurrence_id.is_some() || e.rrule.is_none() {
            let o = occurrence(e, src, e.start.naive);
            if (o.end > from || o.start >= from) && o.start < to {
                out.push(o);
            }
            continue;
        }
        let ex: HashSet<i64> = e.exdates.iter().copied().collect();
        let mut starts = rrule_starts(e, to);
        starts.extend(e.rdates.iter().map(|s| s.naive));
        let mut seen = HashSet::new();
        for n in starts {
            let t = e.start.zone.ms(n);
            if ex.contains(&t) || overridden.contains(&(e.uid.clone(), t)) || !seen.insert(t) {
                continue;
            }
            let o = occurrence(e, src, n);
            if (o.end > from || o.start >= from) && o.start < to {
                out.push(o);
            }
        }
    }
    out
}

fn weekday(s: &str) -> Option<Weekday> {
    Some(match s {
        "MO" => Weekday::Mon,
        "TU" => Weekday::Tue,
        "WE" => Weekday::Wed,
        "TH" => Weekday::Thu,
        "FR" => Weekday::Fri,
        "SA" => Weekday::Sat,
        "SU" => Weekday::Sun,
        _ => return None,
    })
}

struct Rule {
    freq: String,
    interval: u32,
    count: Option<u32>,
    until: Option<i64>,
    by_day: Vec<(i32, Weekday)>,
    by_month_day: Vec<i32>,
    by_month: Vec<u32>,
    by_set_pos: Vec<i32>,
    wkst: Weekday,
}

fn parse_rule(s: &str, start: &Stamp) -> Option<Rule> {
    let mut r = Rule { freq: String::new(), interval: 1, count: None, until: None, by_day: vec![], by_month_day: vec![], by_month: vec![], by_set_pos: vec![], wkst: Weekday::Mon };
    for kv in s.trim().split(';') {
        let Some((k, v)) = kv.split_once('=') else { continue };
        let list = || v.split(',').map(str::trim);
        match k.trim().to_ascii_uppercase().as_str() {
            "FREQ" => r.freq = v.trim().to_ascii_uppercase(),
            "INTERVAL" => r.interval = v.trim().parse().unwrap_or(1).max(1),
            "COUNT" => r.count = v.trim().parse().ok(),
            "UNTIL" => {
                r.until = Stamp::parse_value(v, None, None).map(|u| {
                    if u.date {
                        // Whole last day, in the event's own zone.
                        start.zone.ms(u.naive + CDur::days(1)) - 1
                    } else if matches!(u.zone, Zone::Utc) {
                        u.ms()
                    } else {
                        start.zone.ms(u.naive)
                    }
                })
            }
            "BYDAY" => {
                r.by_day = list()
                    .filter_map(|d| {
                        let d = d.to_ascii_uppercase();
                        let (n, w) = d.split_at(d.len().saturating_sub(2));
                        Some((if n.is_empty() || n == "+" { 0 } else { n.parse().ok()? }, weekday(w)?))
                    })
                    .collect()
            }
            "BYMONTHDAY" => r.by_month_day = list().filter_map(|d| d.parse().ok()).collect(),
            "BYMONTH" => r.by_month = list().filter_map(|d| d.parse().ok()).collect(),
            "BYSETPOS" => r.by_set_pos = list().filter_map(|d| d.parse().ok()).collect(),
            "WKST" => r.wkst = weekday(&v.trim().to_ascii_uppercase()).unwrap_or(Weekday::Mon),
            _ => {}
        }
    }
    matches!(r.freq.as_str(), "DAILY" | "WEEKLY" | "MONTHLY" | "YEARLY").then_some(r)
}

fn days_in_month(y: i32, m: u32) -> u32 {
    let first = NaiveDate::from_ymd_opt(y, m, 1).unwrap();
    let next = first.checked_add_months(Months::new(1)).unwrap();
    (next - first).num_days() as u32
}

/// Days of month (y, m) matching BYDAY (with optional ordinals) and/or BYMONTHDAY.
fn month_days(r: &Rule, y: i32, m: u32, default_day: u32) -> Vec<NaiveDate> {
    let n = days_in_month(y, m);
    let all: Vec<NaiveDate> = (1..=n).filter_map(|d| NaiveDate::from_ymd_opt(y, m, d)).collect();
    let by_md = |d: &NaiveDate| r.by_month_day.iter().any(|&x| if x > 0 { d.day() as i32 == x } else { d.day() as i32 == n as i32 + 1 + x });
    let by_dd = |d: &NaiveDate| {
        r.by_day.iter().any(|&(ord, w)| {
            if d.weekday() != w {
                return false;
            }
            if ord == 0 {
                return true;
            }
            let same: Vec<&NaiveDate> = all.iter().filter(|x| x.weekday() == w).collect();
            let idx = same.iter().position(|x| *x == d).unwrap() as i32;
            if ord > 0 { idx + 1 == ord } else { same.len() as i32 + ord == idx }
        })
    };
    match (r.by_day.is_empty(), r.by_month_day.is_empty()) {
        (true, true) => NaiveDate::from_ymd_opt(y, m, default_day).into_iter().collect(),
        (false, true) => all.iter().copied().filter(|d| by_dd(d)).collect(),
        (true, false) => all.iter().copied().filter(|d| by_md(d)).collect(),
        (false, false) => all.iter().copied().filter(|d| by_dd(d) && by_md(d)).collect(),
    }
}

/// Wall-clock starts generated by the RRULE, from DTSTART until `to` (or COUNT / UNTIL).
fn rrule_starts(e: &VEvent, to: i64) -> Vec<NaiveDateTime> {
    let Some(r) = e.rrule.as_deref().and_then(|s| parse_rule(s, &e.start)) else { return vec![e.start.naive] };
    let d0 = e.start.naive.date();
    let time = e.start.naive.time();
    let iv = r.interval as i64;
    let mut out = vec![e.start.naive]; // DTSTART always counts as the first occurrence
    let mut count = 1u32;
    let month_ok = |d: &NaiveDate| r.by_month.is_empty() || r.by_month.contains(&d.month());
    'periods: for k in 0..20_000i64 {
        let mut cands: Vec<NaiveDate> = match r.freq.as_str() {
            "DAILY" => {
                let d = d0 + Days::new((k * iv) as u64);
                let ok = month_ok(&d)
                    && (r.by_day.is_empty() || r.by_day.iter().any(|(_, w)| *w == d.weekday()))
                    && (r.by_month_day.is_empty() || month_days(&r, d.year(), d.month(), d.day()).contains(&d));
                if ok { vec![d] } else { vec![] }
            }
            "WEEKLY" => {
                let back = (d0.weekday().num_days_from_monday() as i64 - r.wkst.num_days_from_monday() as i64).rem_euclid(7);
                let week = d0 - Days::new(back as u64) + Days::new((k * iv * 7) as u64);
                let days: Vec<Weekday> = if r.by_day.is_empty() { vec![d0.weekday()] } else { r.by_day.iter().map(|(_, w)| *w).collect() };
                (0..7u64).map(|i| week + Days::new(i)).filter(|d| days.contains(&d.weekday()) && month_ok(d)).collect()
            }
            "MONTHLY" => {
                let Some(m) = NaiveDate::from_ymd_opt(d0.year(), d0.month(), 1).and_then(|f| f.checked_add_months(Months::new((k * iv) as u32))) else { break };
                if !month_ok(&m) { vec![] } else { month_days(&r, m.year(), m.month(), d0.day()) }
            }
            _ => {
                let y = d0.year() + (k * iv) as i32;
                let months: Vec<u32> = if r.by_month.is_empty() { vec![d0.month()] } else { r.by_month.clone() };
                // (Ordinal weekdays across a whole year, e.g. BYDAY=20MO, are rare: treated within the month.)
                months.iter().flat_map(|&m| month_days(&r, y, m, d0.day())).collect()
            }
        };
        cands.sort();
        if !r.by_set_pos.is_empty() {
            let n = cands.len() as i32;
            cands = r.by_set_pos.iter().filter_map(|&p| { let i = if p > 0 { p - 1 } else { n + p }; (0..n).contains(&i).then(|| cands[i as usize]) }).collect();
            cands.sort();
        }
        for d in cands {
            if d <= d0 {
                continue;
            }
            let n = d.and_time(time);
            let t = e.start.zone.ms(n);
            if r.until.is_some_and(|u| t > u) || t >= to {
                break 'periods;
            }
            if r.count.is_some_and(|c| count >= c) {
                break 'periods;
            }
            out.push(n);
            count += 1;
        }
        if out.len() > 50_000 {
            break;
        }
    }
    out
}

/* ---------------- day helpers ---------------- */

pub fn day_start(t: i64) -> i64 {
    from_local(crate::time::local(t).date_naive().and_time(NaiveTime::MIN))
}

pub fn add_days(t: i64, n: i64) -> i64 {
    let d = crate::time::local(t).date_naive();
    let d = if n >= 0 { d + Days::new(n as u64) } else { d - Days::new((-n) as u64) };
    from_local(d.and_time(NaiveTime::MIN))
}

/// Entries per day for `days` (each a day start); multi-day events appear on every day they cover.
pub fn bucket(entries: &[Entry], days: &[i64]) -> Vec<Vec<Entry>> {
    let mut out = vec![vec![]; days.len()];
    let Some(&first) = days.first() else { return out };
    for e in entries {
        let stop = if e.end > e.start { e.end - 1 } else { e.start };
        let mut d = day_start(e.start).max(first);
        let mut guard = 0;
        while d <= stop && guard < 62 {
            if let Some(i) = days.iter().position(|&x| x == d) {
                out[i].push(e.clone());
            } else if d > *days.last().unwrap() {
                break;
            }
            d = add_days(d, 1);
            guard += 1;
        }
    }
    out
}

/// 42 day starts covering (year, month), starting on `week_start` (0 = Sunday, 1 = Monday).
pub fn grid_days(year: i32, month: u32, week_start: u32) -> Vec<i64> {
    let first = NaiveDate::from_ymd_opt(year, month, 1).unwrap();
    let lead = (first.weekday().num_days_from_sunday() + 7 - week_start) % 7;
    let start = first - Days::new(lead as u64);
    (0..42u64).map(|i| from_local((start + Days::new(i)).and_time(NaiveTime::MIN))).collect()
}

#[allow(dead_code)]
pub fn local_date(t: i64) -> DateTime<Local> {
    crate::time::local(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ICS: &str = include_str!("../testdata/sample.ics");

    fn on(evs: &[Event], title: &str) -> Vec<String> {
        let mut v: Vec<String> = evs.iter().filter(|e| e.title == title).map(|e| crate::time::local(e.start).format("%m-%d %H:%M").to_string()).collect();
        v.sort();
        v
    }

    fn dec(d: u32, h: u32) -> i64 {
        Zone::Tz(chrono_tz::Australia::Sydney).ms(NaiveDate::from_ymd_opt(2026, 12, d).unwrap().and_hms_opt(h, 0, 0).unwrap())
    }

    #[test]
    fn expands_like_ical_js() {
        // Sydney local time for the checks, like the user's PC.
        std::env::set_var("TZ", "Australia/Sydney");
        let p = parse_ics(ICS);
        let evs = expand(&p, "s", dec(1, 0), dec(31, 0) + 5 * DAY);
        // Tue/Thu weekly at 7:00, 17 Dec excluded, 22 Dec moved to 9:00.
        assert_eq!(
            on(&evs, "Gym"),
            ["12-01 07:00", "12-03 07:00", "12-08 07:00", "12-10 07:00", "12-15 07:00", "12-24 07:00", "12-29 07:00", "12-31 07:00"]
        );
        assert_eq!(on(&evs, "Gym (late start)"), ["12-22 09:00"]);
        assert_eq!(on(&evs, "Dentist"), ["12-18 14:30"], "UTC → Sydney");
        assert!(on(&evs, "Cancelled thing").is_empty());
        let trip = evs.iter().find(|e| e.title == "Blue Mountains trip").unwrap();
        assert!(trip.all_day && (trip.end - trip.start) / DAY == 5 && trip.place == "Katoomba");
    }

    #[test]
    fn rules() {
        std::env::set_var("TZ", "Australia/Sydney");
        let ics = |rule: &str, start: &str| {
            format!("BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:x\r\nDTSTART;TZID=Australia/Sydney:{start}\r\nDTEND;TZID=Australia/Sydney:{start}\r\nRRULE:{rule}\r\nSUMMARY:X\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n")
        };
        let run = |rule: &str, start: &str| on(&expand(&parse_ics(&ics(rule, start)), "s", dec(1, 0) - 400 * DAY, dec(1, 0) + 400 * DAY), "X");
        assert_eq!(run("FREQ=MONTHLY;BYDAY=-1FR;COUNT=3", "20261030T090000"), ["10-30 09:00", "11-27 09:00", "12-25 09:00"]);
        assert_eq!(run("FREQ=MONTHLY;BYMONTHDAY=31;COUNT=3", "20261031T090000"), ["01-31 09:00", "10-31 09:00", "12-31 09:00"]);
        assert_eq!(run("FREQ=WEEKLY;INTERVAL=2;BYDAY=MO;UNTIL=20261130T000000Z", "20261102T180000"), ["11-02 18:00", "11-16 18:00"]);
        assert_eq!(run("FREQ=YEARLY;COUNT=2", "20261218T080000"), ["12-18 08:00", "12-18 08:00"]); // 2026 and 2027
        assert_eq!(run("FREQ=DAILY;COUNT=3", "20261231T230000"), ["01-01 23:00", "01-02 23:00", "12-31 23:00"]);
        assert_eq!(run("FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1;COUNT=2", "20261130T090000"), ["11-30 09:00", "12-31 09:00"]);
    }

    #[test]
    fn notion_ids_and_durations() {
        assert_eq!(notion_id("https://www.notion.so/me/Tasks-0123456789abcdef0123456789ABCDEF?v=fedcba98765432100123456789abcdef"), "0123456789abcdef0123456789abcdef");
        assert_eq!(notion_id("01234567-89ab-cdef-0123-456789abcdef"), "0123456789abcdef0123456789abcdef");
        assert_eq!(parse_duration("PT1H30M"), Some(5_400_000));
        assert_eq!(parse_duration("P1D"), Some(DAY));
        let (_, to) = window();
        assert!(crate::time::local(to - 1).year() >= UNTIL_YEAR, "events reach the end of 2030");
    }

    #[test]
    fn sources_json_matches_phone() {
        let js = r#"{"v":1,"sources":[{"id":"a","kind":"ics","name":"Personal","url":"webcal://x","updated":1766000000000.0},{"id":"b","kind":"notion","name":"","updated":2,"deleted":true}]}"#;
        let d: CalDoc = serde_json::from_str(js).unwrap();
        assert_eq!(d.sources[0].url.as_deref(), Some("webcal://x"));
        assert!(d.sources[1].deleted && !d.sources[0].off);
        let out = serde_json::to_string(&d).unwrap();
        assert!(out.contains(r#""kind":"ics""#) && !out.contains("dateProp") && !out.contains("\"off\""));
    }
}
