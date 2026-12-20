//! Sync, shared with the Android app. Every device keeps everything and merges per note by `updated`;
//! deletions are tombstones. Where the notes live:
//!  - Google (the normal way): Memory's hidden folder in your own Google Drive (see google.rs).
//!  - A private GitHub Gist (advanced, the older way). Both can run at once.
//!
//! Safety rules (same on the phone): two devices changed one note before syncing → the newer wins and
//! the other is kept as a "(conflict copy)"; edited here but deleted elsewhere → the edit wins; a daily
//! snapshot goes to Drive (30 kept) and can be restored from Settings.

use crate::cal::{CalDoc, Source};
use crate::model::{Doc, Note};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::mpsc::Sender;

const API: &str = "https://api.github.com";
const FILE: &str = "memory-notes.json";
/// Calendar sources, merged the same way as notes (shared with the phone app).
const CAL_FILE: &str = "memory-calendars.json";
const DESC: &str = "Memory notes sync";

const SET_FILE: &str = "memory-settings.json";
const BACKUP: &str = "backup-";
const KEEP_BACKUPS: usize = 30;

pub enum SyncEvent {
    /// Notes to merge into the local store (newest wins).
    Remote(Vec<Note>),
    /// Remote calendar sources to merge.
    RemoteCal(Vec<Source>),
    /// The Gemini key/model from another device (newer than ours).
    /// Preferences from another device: Gemini key + model, theme ("system"/"light"/"dark"), week start.
    Ai { key: String, model: String, theme: Option<String>, week_start: Option<u32>, cal_style: Option<String>, accent: Option<String>, vault: Option<(String, String)>, at: i64 },
    Gist(String),
    BackedUp(String),
    /// Finished. `started` becomes the new last-sync time.
    Done { started: i64 },
    Error(String),
}

/// What one sync round needs to know.
#[derive(Clone, Default)]
pub struct Job {
    pub gh_token: String,
    pub gist_id: String,
    /// Google refresh token (already unlocked); empty = not signed in.
    pub google: String,
    pub last_sync: i64,
    pub gemini_key: String,
    pub model: String,
    pub ai_at: i64,
    pub theme: String,
    pub week_start: u32,
    pub cal_style: String,
    pub accent: String,
    pub vault_salt: String,
    pub vault_check: String,
    pub backup_day: String,
}

fn same(a: &Note, b: &Note) -> bool {
    let strip = |n: &Note| serde_json::to_value(Note { updated: 0, ..n.clone() }).unwrap_or_default();
    strip(a) == strip(b)
}

/// What to merge in from a remote copy without losing anything changed here since the last sync.
pub fn reconcile(local: &[Note], remote: &[Note], base: i64, now: i64) -> Vec<Note> {
    let mine: HashMap<&str, &Note> = local.iter().map(|n| (n.id.as_str(), n)).collect();
    let mut keep: Vec<Note> = vec![];
    let mut skip: Vec<&str> = vec![];
    for r in remote {
        let Some(l) = mine.get(r.id.as_str()) else { continue };
        if r.updated <= l.updated || l.updated <= base || same(l, r) {
            continue;
        }
        if r.deleted && !l.deleted {
            // edited here, deleted elsewhere: the edit wins
            keep.push(Note { updated: r.updated + 1, ..(*l).clone() });
            skip.push(&r.id);
        } else if !r.deleted && !l.deleted {
            let title = if l.title.trim().is_empty() { "Untitled".to_string() } else { l.title.clone() };
            keep.push(Note { id: crate::model::uid(), title: format!("{title} (conflict copy)"), updated: now, event: None, ..(*l).clone() });
        }
    }
    remote.iter().filter(|r| !skip.contains(&r.id.as_str())).cloned().chain(keep).collect()
}

/// Local notes after taking in `incoming` (newest wins), as the store will hold them.
fn after(local: &[Note], incoming: &[Note]) -> Vec<Note> {
    let mut m: HashMap<&str, &Note> = local.iter().map(|n| (n.id.as_str(), n)).collect();
    for n in incoming {
        if m.get(n.id.as_str()).is_none_or(|o| o.updated < n.updated) {
            m.insert(&n.id, n);
        }
    }
    m.into_values().cloned().collect()
}

/// Union of local + remote (newest wins), and whether the remote copy is stale.
pub fn plan(local: &[Note], remote: &[Note]) -> (Vec<Note>, bool) {
    let mut map: HashMap<&str, &Note> = remote.iter().map(|n| (n.id.as_str(), n)).collect();
    let mut push = false;
    for n in local {
        match map.get(n.id.as_str()) {
            Some(r) if r.updated >= n.updated => {}
            _ => {
                map.insert(&n.id, n);
                push = true;
            }
        }
    }
    let mut all: Vec<Note> = map.into_values().cloned().collect();
    all.sort_by(|a, b| a.created.cmp(&b.created).then(a.id.cmp(&b.id)));
    (all, push)
}

/// Same as `plan`, for calendar sources.
pub fn plan_sources(local: &[Source], remote: &[Source]) -> (Vec<Source>, bool) {
    let mut map: HashMap<&str, &Source> = remote.iter().map(|n| (n.id.as_str(), n)).collect();
    let mut push = false;
    for n in local {
        match map.get(n.id.as_str()) {
            Some(r) if r.updated >= n.updated => {}
            _ => {
                map.insert(&n.id, n);
                push = true;
            }
        }
    }
    let mut all: Vec<Source> = map.into_values().cloned().collect();
    all.sort_by(|a, b| a.id.cmp(&b.id));
    (all, push)
}

struct Gh {
    agent: ureq::Agent,
    token: String,
}

impl Gh {
    fn req(&self, method: &str, path: &str, body: Option<Value>) -> Result<(u16, Value), String> {
        let url = format!("{API}{path}");
        let auth = format!("Bearer {}", self.token);
        let res = match (method, body) {
            ("GET", _) => self.agent.get(&url).header("Authorization", &auth).header("Accept", "application/vnd.github+json").call(),
            ("POST", Some(b)) => self.agent.post(&url).header("Authorization", &auth).header("Accept", "application/vnd.github+json").send_json(b),
            (_, Some(b)) => self.agent.patch(&url).header("Authorization", &auth).header("Accept", "application/vnd.github+json").send_json(b),
            _ => unreachable!(),
        };
        let mut r = res.map_err(|e| format!("Offline or network error ({e})"))?;
        let status = r.status().as_u16();
        let text = r.body_mut().with_config().limit(50 * 1024 * 1024).read_to_string().map_err(|e| e.to_string())?;
        if status == 401 {
            return Err("GitHub token rejected".into());
        }
        if status >= 400 && status != 404 {
            return Err(format!("GitHub {status}"));
        }
        Ok((status, serde_json::from_str(&text).unwrap_or(Value::Null)))
    }

    fn find_gist(&self, gist_id: &str) -> Result<Option<Value>, String> {
        if !gist_id.is_empty() {
            let (s, g) = self.req("GET", &format!("/gists/{gist_id}"), None)?;
            if s != 404 {
                return Ok(Some(g));
            }
        }
        for page in 1..=5 {
            let (_, list) = self.req("GET", &format!("/gists?per_page=100&page={page}"), None)?;
            let arr = list.as_array().cloned().unwrap_or_default();
            if let Some(g) = arr.iter().find(|g| g["description"] == DESC && !g["files"][FILE].is_null()) {
                let id = g["id"].as_str().unwrap_or_default();
                return Ok(Some(self.req("GET", &format!("/gists/{id}"), None)?.1));
            }
            if arr.len() < 100 {
                break;
            }
        }
        Ok(None)
    }
}

impl Gh {
    fn file(&self, gist: Option<&Value>, name: &str) -> Result<Option<String>, String> {
        let Some(f) = gist.map(|g| &g["files"][name]).filter(|f| !f.is_null()) else { return Ok(None) };
        if f["truncated"] == true {
            let raw = f["raw_url"].as_str().unwrap_or_default();
            let text = self.agent.get(raw).call().map_err(|e| e.to_string())?.body_mut().with_config().limit(50 * 1024 * 1024).read_to_string().map_err(|e| e.to_string())?;
            Ok(Some(text))
        } else {
            Ok(Some(f["content"].as_str().unwrap_or("{}").to_string()))
        }
    }
}

/// Read-only: the notes and calendar sources as synced (used by the wallpaper while the app is closed).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn pull(job: &Job) -> Result<(Vec<Note>, Vec<Source>), String> {
    if !job.google.is_empty() {
        let d = crate::google::Drive::new(&job.google);
        let notes = read_all(&d, FILE)?.1.into_iter().filter_map(|t| serde_json::from_str::<Doc>(&t).ok()).flat_map(|x| x.notes).collect();
        let cal = read_all(&d, CAL_FILE)?.1.into_iter().filter_map(|t| serde_json::from_str::<CalDoc>(&t).ok()).flat_map(|x| x.sources).collect();
        return Ok((notes, cal));
    }
    let gh = Gh { agent: crate::ai::agent(), token: job.gh_token.clone() };
    let gist = gh.find_gist(&job.gist_id)?;
    let notes = gh.file(gist.as_ref(), FILE)?.and_then(|t| serde_json::from_str::<Doc>(&t).ok()).map(|d| d.notes).unwrap_or_default();
    let cal = gh.file(gist.as_ref(), CAL_FILE)?.and_then(|t| serde_json::from_str::<CalDoc>(&t).ok()).map(|d| d.sources).unwrap_or_default();
    Ok((notes, cal))
}

/* ---------- Google Drive ---------- */

/// Every copy of a file (two devices may have created it at once), with contents.
fn read_all(d: &crate::google::Drive, name: &str) -> Result<(Vec<crate::google::File>, Vec<String>), String> {
    let files = d.list(name)?;
    let mut texts = vec![];
    for f in &files {
        texts.push(d.read(&f.id)?);
    }
    Ok((files, texts))
}

/// Writes one copy, then clears out duplicates (already merged in).
fn write_one(d: &crate::google::Drive, name: &str, files: &[crate::google::File], text: &str) -> Result<(), String> {
    match files.first() {
        Some(f) => d.update(&f.id, text)?,
        None => {
            d.create(name, text)?;
        }
    }
    for f in files.iter().skip(1) {
        let _ = d.remove(&f.id);
    }
    Ok(())
}

pub fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

fn drive_round(job: &Job, local: &mut Vec<Note>, local_cal: &mut Vec<Source>, tx: &Sender<SyncEvent>) -> Result<(), String> {
    let d = crate::google::Drive::new(&job.google);
    let now = crate::time::now_ms();

    // notes
    let (files, texts) = read_all(&d, FILE)?;
    let remote: Vec<Note> = texts.iter().filter_map(|t| serde_json::from_str::<Doc>(t).ok()).flat_map(|x| x.notes).collect();
    let incoming = reconcile(local, &remote, job.last_sync, now);
    *local = after(local, &incoming);
    let _ = tx.send(SyncEvent::Remote(incoming));
    let (all, push) = plan(local, &remote);
    if push || files.len() != 1 {
        write_one(&d, FILE, &files, &serde_json::to_string(&Doc { v: 1, notes: all }).map_err(|e| e.to_string())?)?;
    }

    // calendar sources
    let (cfiles, ctexts) = read_all(&d, CAL_FILE)?;
    let remote_cal: Vec<Source> = ctexts.iter().filter_map(|t| serde_json::from_str::<CalDoc>(t).ok()).flat_map(|x| x.sources).collect();
    let (all_cal, push_cal) = plan_sources(local_cal, &remote_cal);
    let _ = tx.send(SyncEvent::RemoteCal(remote_cal));
    if !all_cal.is_empty() && (push_cal || cfiles.len() != 1) {
        write_one(&d, CAL_FILE, &cfiles, &serde_json::to_string(&CalDoc { v: 1, sources: all_cal.clone() }).map_err(|e| e.to_string())?)?;
    }
    *local_cal = all_cal;

    // the assistant's key, so a new device gets it by signing in
    let (sfiles, stexts) = read_all(&d, SET_FILE)?;
    let rs = stexts.iter().filter_map(|t| serde_json::from_str::<Value>(t).ok()).max_by_key(|v| v["at"].as_i64().unwrap_or(0)).unwrap_or(Value::Null);
    let theirs = rs["at"].as_i64().unwrap_or(0);
    let mine = if job.ai_at > 0 { job.ai_at } else if job.gemini_key.is_empty() { 0 } else { 1 };
    if theirs > mine {
        let model = rs["model"].as_str().filter(|m| !m.is_empty()).unwrap_or(&job.model).to_string();
        let theme = rs["theme"].as_str().filter(|t| ["system", "light", "dark"].contains(t)).map(String::from);
        let week_start = rs["weekStart"].as_u64().filter(|w| *w <= 1).map(|w| w as u32);
        let cal_style = rs["calStyle"].as_str().map(String::from);
        let accent = rs["accent"].as_str().map(String::from);
        let vault = rs["vaultSalt"].as_str().filter(|s| !s.is_empty()).map(|s| (s.to_string(), rs["vaultCheck"].as_str().unwrap_or_default().to_string()));
        let _ = tx.send(SyncEvent::Ai { key: rs["geminiKey"].as_str().unwrap_or_default().into(), model, theme, week_start, cal_style, accent, vault, at: theirs });
    } else if mine > theirs || sfiles.len() > 1 {
        write_one(&d, SET_FILE, &sfiles, &json!({ "v": 1, "at": mine, "geminiKey": job.gemini_key, "model": job.model, "theme": job.theme, "weekStart": job.week_start, "calStyle": job.cal_style, "accent": job.accent, "vaultSalt": job.vault_salt, "vaultCheck": job.vault_check }).to_string())?;
    }

    // one snapshot a day, last 30 kept
    let day = today();
    if job.backup_day != day {
        let mut all = d.list(&format!("{BACKUP}*"))?;
        all.retain(|f| f.name.starts_with(BACKUP));
        let name = format!("{BACKUP}{day}.json");
        let mut keep = KEEP_BACKUPS;
        if !all.iter().any(|f| f.name == name) {
            let snap = json!({ "v": 1, "at": now, "notes": local, "sources": local_cal });
            d.create(&name, &snap.to_string())?;
            keep -= 1; // today's new one counts
        }
        all.sort_by(|a, b| b.name.cmp(&a.name));
        for f in all.iter().skip(keep) {
            let _ = d.remove(&f.id);
        }
        let _ = tx.send(SyncEvent::BackedUp(day));
    }
    Ok(())
}

/// Daily snapshots in Drive, newest first: (file id, "yyyy-mm-dd").
pub fn backups(refresh: &str) -> Result<Vec<(String, String)>, String> {
    let mut v: Vec<(String, String)> = crate::google::Drive::new(refresh)
        .list(&format!("{BACKUP}*"))?
        .into_iter()
        .filter_map(|f| {
            let day = f.name.strip_prefix(BACKUP)?.strip_suffix(".json")?.to_string();
            (day.len() == 10).then_some((f.id, day))
        })
        .collect();
    v.sort_by(|a, b| b.1.cmp(&a.1));
    Ok(v)
}

/// Notes from a snapshot that are missing or deleted here now, ready to merge back (dated now).
pub fn restore(refresh: &str, id: &str, local: &[Note]) -> Result<Vec<Note>, String> {
    let text = crate::google::Drive::new(refresh).read(id)?;
    let doc: Doc = serde_json::from_str(&text).map_err(|_| "That snapshot couldn't be read".to_string())?;
    let now = crate::time::now_ms();
    Ok(doc
        .notes
        .into_iter()
        .filter(|n| !n.deleted && local.iter().find(|l| l.id == n.id).is_none_or(|l| l.deleted))
        .map(|n| Note { updated: now, ..n })
        .collect())
}

/* ---------- GitHub Gist ---------- */

fn gist_round(job: &Job, local: &mut Vec<Note>, local_cal: &mut Vec<Source>, tx: &Sender<SyncEvent>) -> Result<(), String> {
    let gh = Gh { agent: crate::ai::agent(), token: job.gh_token.clone() };
    let gist = gh.find_gist(&job.gist_id)?;
    let remote: Vec<Note> = gh.file(gist.as_ref(), FILE)?.and_then(|t| serde_json::from_str::<Doc>(&t).ok()).map(|d| d.notes).unwrap_or_default();
    let cal_text = gh.file(gist.as_ref(), CAL_FILE)?;
    let has_cal = cal_text.is_some();
    let remote_cal: Vec<Source> = cal_text.and_then(|t| serde_json::from_str::<CalDoc>(&t).ok()).map(|d| d.sources).unwrap_or_default();
    let incoming = reconcile(local, &remote, job.last_sync, crate::time::now_ms());
    *local = after(local, &incoming);
    let (all, push) = plan(local, &remote);
    let (all_cal, push_cal) = plan_sources(local_cal, &remote_cal);
    let _ = tx.send(SyncEvent::Remote(incoming));
    let _ = tx.send(SyncEvent::RemoteCal(remote_cal));
    let mut files = serde_json::Map::new();
    if gist.is_none() || push {
        let content = serde_json::to_string(&Doc { v: 1, notes: all }).map_err(|e| e.to_string())?;
        files.insert(FILE.into(), json!({ "content": content }));
    }
    if !all_cal.is_empty() && (push_cal || !has_cal) {
        let content = serde_json::to_string(&CalDoc { v: 1, sources: all_cal.clone() }).map_err(|e| e.to_string())?;
        files.insert(CAL_FILE.into(), json!({ "content": content }));
    }
    *local_cal = all_cal;
    let id = match gist {
        None => {
            let (_, g) = gh.req("POST", "/gists", Some(json!({ "description": DESC, "public": false, "files": files })))?;
            g["id"].as_str().unwrap_or_default().to_string()
        }
        Some(g) => {
            let id = g["id"].as_str().unwrap_or_default().to_string();
            if !files.is_empty() {
                gh.req("PATCH", &format!("/gists/{id}"), Some(json!({ "files": files })))?;
            }
            id
        }
    };
    let _ = tx.send(SyncEvent::Gist(id));
    Ok(())
}

pub fn run(job: Job, mut local: Vec<Note>, mut local_cal: Vec<Source>, tx: Sender<SyncEvent>, repaint: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        let started = crate::time::now_ms();
        let mut errors: Vec<String> = vec![];
        if !job.google.is_empty() {
            if let Err(e) = drive_round(&job, &mut local, &mut local_cal, &tx) {
                errors.push(e);
            }
        }
        if !job.gh_token.is_empty() {
            if let Err(e) = gist_round(&job, &mut local, &mut local_cal, &tx) {
                errors.push(e);
            }
        }
        let _ = tx.send(if errors.is_empty() { SyncEvent::Done { started } } else { SyncEvent::Error(errors.join(" · ")) });
        repaint();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(id: &str, updated: i64) -> Note {
        Note { id: id.into(), title: format!("{id}@{updated}"), created: 1, updated, ..Default::default() }
    }

    #[test]
    fn plan_merges_and_detects_push() {
        let (all, push) = plan(&[n("a", 5), n("b", 1)], &[n("a", 3), n("b", 2), n("c", 1)]);
        let titles: Vec<_> = all.iter().map(|x| x.title.as_str()).collect();
        assert_eq!(titles, ["a@5", "b@2", "c@1"]);
        assert!(push, "local a is newer");
        let (_, push) = plan(&[n("a", 3)], &[n("a", 3), n("z", 9)]);
        assert!(!push, "remote up to date");
        let (all, push) = plan(&[n("new", 1)], &[]);
        assert!(push && all.len() == 1);
    }

    #[test]
    fn reconcile_keeps_both_sides() {
        let body = |id: &str, updated: i64, b: &str| Note { title: id.into(), body: b.into(), ..n(id, updated) };
        // last sync at 10. Here: a edited at 12. Elsewhere: a edited at 15 → theirs wins, ours kept as a copy.
        let got = reconcile(&[body("a", 12, "mine")], &[body("a", 15, "theirs")], 10, 99);
        assert_eq!(got.len(), 2);
        assert!(got.iter().any(|x| x.id == "a" && x.body == "theirs"));
        assert!(got.iter().any(|x| x.id != "a" && x.body == "mine" && x.title.ends_with("(conflict copy)") && x.updated == 99));
        // edited here, deleted elsewhere → the edit wins (and goes back up)
        let gone = Note { deleted: true, ..n("b", 20) };
        let got = reconcile(&[body("b", 12, "keep me")], &[gone], 10, 99);
        assert_eq!(got.len(), 1);
        assert!(got[0].body == "keep me" && !got[0].deleted && got[0].updated == 21);
        // nothing changed here since the last sync → plain take-theirs, no copies
        let got = reconcile(&[body("c", 5, "old")], &[body("c", 15, "new")], 10, 99);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].body, "new");
        // same content both sides → no copy
        let got = reconcile(&[body("d", 12, "x")], &[body("d", 15, "x")], 10, 99);
        assert_eq!(got.len(), 1);
    }
}
