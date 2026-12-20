//! "Sign in with Google" on the PC, and the hidden Memory folder in the person's own Drive that sync
//! uses (scope drive.appdata: Memory's own folder, nothing else in their Drive).
//!
//! Sign-in opens the browser; Google sends the answer back to a one-off address on this PC
//! (127.0.0.1, with PKCE). We keep only the long-lived refresh token, locked to this Windows account
//! with DPAPI, and trade it for an hour-long access token when syncing.

use crate::model::data_dir;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Memory's Drive folder for sync, plus Google Calendar (shown in the calendar; Google lets people untick it).
pub const SCOPE: &str = "https://www.googleapis.com/auth/drive.appdata https://www.googleapis.com/auth/calendar.events";
const AUTH: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN: &str = "https://oauth2.googleapis.com/token";
const FILES: &str = "https://www.googleapis.com/drive/v3/files";
const UPLOAD: &str = "https://www.googleapis.com/upload/drive/v3/files";

/// Text shown when the sign-in has expired or been revoked (the UI looks for "sign in again").
pub const SIGN_IN_AGAIN: &str = "Google needs you to sign in again (Settings → Sync).";

pub struct Client {
    pub id: String,
    pub secret: String,
}

/// The app's Google sign-in client: baked in at build time, or google-oauth.json next to Memory.exe or
/// in %APPDATA%\Memory (the file Google Cloud's "Download JSON" gives you).
pub fn client() -> Option<Client> {
    if let (Some(id), Some(secret)) = (option_env!("MEMORY_GOOGLE_ID"), option_env!("MEMORY_GOOGLE_SECRET")) {
        return Some(Client { id: id.into(), secret: secret.into() });
    }
    let mut places = vec![data_dir().join("google-oauth.json")];
    if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
        places.push(dir.join("google-oauth.json"));
    }
    places.into_iter().find_map(|p| client_from(&std::fs::read_to_string(p).ok()?))
}

fn client_from(text: &str) -> Option<Client> {
    let v: Value = serde_json::from_str(text).ok()?;
    let c = if v["installed"].is_object() { &v["installed"] } else if v["web"].is_object() { &v["web"] } else { &v };
    Some(Client { id: c["client_id"].as_str()?.to_string(), secret: c["client_secret"].as_str().unwrap_or_default().to_string() })
}

/* ---------- small helpers ---------- */

fn b64url(b: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

pub fn enc(s: &str) -> String {
    let mut o = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => o.push(b as char),
            _ => o.push_str(&format!("%{b:02X}")),
        }
    }
    o
}

fn dec(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                if let Ok(x) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                    out.push(x);
                    i += 2;
                } else {
                    out.push(b'%');
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Cryptographically random bytes from the operating system.
fn random(n: usize) -> Vec<u8> {
    let mut buf = vec![0u8; n];
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};
        BCryptGenRandom(std::ptr::null_mut(), buf.as_mut_ptr(), n as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG);
    }
    #[cfg(not(windows))]
    {
        if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
            let _ = f.read_exact(&mut buf);
        }
    }
    buf
}

/* ---------- keeping the refresh token safe ---------- */

/// Locks a secret to this Windows user account (DPAPI). Other accounts and other PCs can't read it.
pub fn protect(plain: &str) -> String {
    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD;
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::LocalFree;
        use windows_sys::Win32::Security::Cryptography::{CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};
        let input = CRYPT_INTEGER_BLOB { cbData: plain.len() as u32, pbData: plain.as_ptr() as *mut u8 };
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        if CryptProtectData(&input, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out) != 0 {
            let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
            LocalFree(out.pbData as _);
            return format!("dpapi:{}", b64.encode(bytes));
        }
    }
    format!("plain:{}", b64.encode(plain))
}

pub fn unprotect(stored: &str) -> Option<String> {
    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD;
    if let Some(p) = stored.strip_prefix("plain:") {
        return String::from_utf8(b64.decode(p).ok()?).ok();
    }
    #[cfg(windows)]
    if let Some(p) = stored.strip_prefix("dpapi:") {
        let mut data = b64.decode(p).ok()?;
        unsafe {
            use windows_sys::Win32::Foundation::LocalFree;
            use windows_sys::Win32::Security::Cryptography::{CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};
            let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_mut_ptr() };
            let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
            if CryptUnprotectData(&input, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out) != 0 {
                let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
                LocalFree(out.pbData as _);
                return String::from_utf8(bytes).ok();
            }
        }
    }
    None
}

/* ---------- signing in ---------- */

const PAGE: &str = r#"<!doctype html><meta charset="utf-8"><title>Memory</title>
<body style="margin:0;height:100vh;display:grid;place-items:center;background:#fbf3ea;color:#26211c;font:17px/1.5 Georgia,serif">
<div style="text-align:center"><div style="display:inline-grid;place-items:center;width:46px;height:46px;border-radius:7px;background:#c0342a;color:#fff;font-size:20px">記</div>
<p style="font-size:22px;margin:18px 0 4px">TITLE</p><p style="color:#8c8276;margin:0">TEXT</p></div>"#;

fn reply(stream: &mut std::net::TcpStream, title: &str, text: &str) {
    let body = PAGE.replace("TITLE", title).replace("TEXT", text);
    let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body);
}

/// Opens Google's sign-in in the browser and waits (up to 5 minutes) for the answer.
/// Returns the refresh token and, when Google says, the account's email.
pub fn sign_in(open: impl Fn(&str)) -> Result<(String, String), String> {
    let c = client().ok_or("Google sign-in isn't set up in this copy of Memory yet (google-oauth.json is missing).")?;
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("Couldn't start sign-in ({e})"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let verifier = b64url(&random(48));
    let challenge = b64url(&Sha256::digest(verifier.as_bytes()));
    let state = b64url(&random(16));
    let redirect = format!("http://127.0.0.1:{port}");
    let url = format!(
        "{AUTH}?client_id={}&redirect_uri={}&response_type=code&scope={}&code_challenge={challenge}&code_challenge_method=S256&state={state}&access_type=offline&prompt=consent",
        enc(&c.id),
        enc(&redirect),
        enc(SCOPE)
    );
    open(&url);

    let deadline = Instant::now() + Duration::from_secs(300);
    let code = loop {
        if Instant::now() > deadline {
            return Err("Sign-in timed out. Try again.".into());
        }
        let mut stream = match listener.accept() {
            Ok((s, _)) => s,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(120));
                continue;
            }
            Err(e) => return Err(e.to_string()),
        };
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let mut buf = vec![0u8; 8192];
        let n = stream.read(&mut buf).unwrap_or(0);
        let req = String::from_utf8_lossy(&buf[..n]);
        let target = req.split_whitespace().nth(1).unwrap_or("");
        let Some(query) = target.strip_prefix("/?") else {
            let _ = write!(stream, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            continue;
        };
        let get = |k: &str| query.split('&').find_map(|kv| kv.strip_prefix(&format!("{k}="))).map(dec);
        if get("state").as_deref() != Some(state.as_str()) {
            reply(&mut stream, "That didn't match", "Go back to Memory and press Sign in with Google again.");
            continue;
        }
        if let Some(err) = get("error") {
            reply(&mut stream, "Not signed in", "You can close this tab and go back to Memory.");
            return Err(if err == "access_denied" { "Sign-in was cancelled".into() } else { format!("Google said: {err}") });
        }
        match get("code") {
            Some(code) => {
                reply(&mut stream, "You're signed in", "You can close this tab and go back to Memory.");
                break code;
            }
            None => continue,
        }
    };

    let agent = crate::ai::agent();
    let mut r = agent
        .post(TOKEN)
        .send_form([
            ("code", code.as_str()),
            ("client_id", c.id.as_str()),
            ("client_secret", c.secret.as_str()),
            ("redirect_uri", redirect.as_str()),
            ("grant_type", "authorization_code"),
            ("code_verifier", verifier.as_str()),
        ])
        .map_err(|e| format!("Couldn't reach Google ({e})"))?;
    let v: Value = serde_json::from_str(&r.body_mut().read_to_string().unwrap_or_default()).unwrap_or(Value::Null);
    let refresh = v["refresh_token"].as_str().ok_or_else(|| format!("Google didn't finish sign-in ({})", v["error_description"].as_str().or(v["error"].as_str()).unwrap_or("no refresh token")))?.to_string();
    if let Some(t) = v["access_token"].as_str() {
        remember(&refresh, t, v["expires_in"].as_i64().unwrap_or(3600));
    }
    let email = Drive::new(&refresh).email();
    Ok((refresh, email))
}

/// Forgets the grant at Google too, so it disappears from the account's "third-party access" list.
pub fn revoke(refresh: &str) {
    let _ = crate::ai::agent().post(&format!("https://oauth2.googleapis.com/revoke?token={}", enc(refresh))).send_empty();
    *TOKEN_CACHE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/* ---------- access tokens ---------- */

static TOKEN_CACHE: Mutex<Option<(String, String, Instant)>> = Mutex::new(None); // (refresh, access, expiry)

fn remember(refresh: &str, access: &str, secs: i64) {
    let exp = Instant::now() + Duration::from_secs(secs.max(120) as u64 - 60);
    *TOKEN_CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some((refresh.into(), access.into(), exp));
}

fn access_token(agent: &ureq::Agent, refresh: &str, fresh: bool) -> Result<String, String> {
    if !fresh {
        if let Some((r, a, exp)) = TOKEN_CACHE.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            if r == refresh && *exp > Instant::now() {
                return Ok(a.clone());
            }
        }
    }
    let c = client().ok_or("Google sign-in isn't set up in this copy of Memory (google-oauth.json is missing).")?;
    let mut r = agent
        .post(TOKEN)
        .send_form([("refresh_token", refresh), ("client_id", c.id.as_str()), ("client_secret", c.secret.as_str()), ("grant_type", "refresh_token")])
        .map_err(|e| format!("Offline or network error ({e})"))?;
    let status = r.status().as_u16();
    let v: Value = serde_json::from_str(&r.body_mut().read_to_string().unwrap_or_default()).unwrap_or(Value::Null);
    if let Some(t) = v["access_token"].as_str() {
        remember(refresh, t, v["expires_in"].as_i64().unwrap_or(3600));
        return Ok(t.to_string());
    }
    if v["error"] == "invalid_grant" || status == 400 || status == 401 {
        return Err(SIGN_IN_AGAIN.into());
    }
    Err(format!("Google {status}"))
}

/* ---------- Google Calendar ---------- */

/// What the calendar needs from one Google Calendar event.
pub struct GEvent {
    pub id: String,
    pub title: String,
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
    pub place: String,
}

/// Events from the person's main Google Calendar between two times (ms).
pub fn calendar_events(agent: &ureq::Agent, from: i64, to: i64) -> Result<Vec<GEvent>, String> {
    let refresh = crate::settings::Settings::load().google_refresh();
    if refresh.is_empty() {
        return Err("Sign in with Google on this PC (Settings → Sync) to show Google Calendar here.".into());
    }
    let iso = |t: i64| chrono::DateTime::from_timestamp_millis(t).unwrap_or_default().format("%Y-%m-%dT%H:%M:%SZ").to_string();
    let day = |s: &str| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok().map(|d| crate::time::from_local(d.and_hms_opt(0, 0, 0).unwrap_or_default()));
    let mut out = Vec::new();
    let mut page = String::new();
    for _ in 0..12 {
        let mut url = format!(
            "https://www.googleapis.com/calendar/v3/calendars/primary/events?singleEvents=true&orderBy=startTime&maxResults=2500&timeMin={}&timeMax={}",
            iso(from),
            iso(to)
        );
        if !page.is_empty() {
            url.push_str(&format!("&pageToken={}", enc(&page)));
        }
        let mut body = None;
        for attempt in 0..2 {
            let auth = format!("Bearer {}", access_token(agent, &refresh, attempt > 0)?);
            let mut r = agent.get(&url).header("Authorization", &auth).config().http_status_as_error(false).build().call().map_err(|e| format!("Offline or network error ({e})"))?;
            let status = r.status().as_u16();
            let text = r.body_mut().with_config().limit(32 * 1024 * 1024).read_to_string().unwrap_or_default();
            match status {
                401 if attempt == 0 => continue,
                200 => {
                    body = Some(text);
                    break;
                }
                403 => return Err("Google Calendar isn't allowed for Memory yet: sign out and back in with Google on this PC (Settings → Sync) and leave Calendar ticked.".into()),
                s => return Err(format!("Google Calendar {s}")),
            }
        }
        let v: Value = serde_json::from_str(&body.ok_or(SIGN_IN_AGAIN)?).unwrap_or(Value::Null);
        for e in v["items"].as_array().into_iter().flatten() {
            if e["status"] == "cancelled" {
                continue;
            }
            let all_day = e["start"]["date"].is_string();
            let (start, end) = if all_day {
                let s = day(e["start"]["date"].as_str().unwrap_or_default());
                let en = e["end"]["date"].as_str().and_then(day).or(s);
                (s, en)
            } else {
                let p = |x: &Value| x["dateTime"].as_str().and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok()).map(|d| d.timestamp_millis());
                (p(&e["start"]), p(&e["end"]))
            };
            let Some(start) = start else { continue };
            out.push(GEvent {
                id: e["id"].as_str().unwrap_or_default().into(),
                title: e["summary"].as_str().filter(|s| !s.is_empty()).unwrap_or("(No title)").into(),
                start,
                end: end.unwrap_or(start).max(start),
                all_day,
                place: e["location"].as_str().unwrap_or_default().into(),
            });
        }
        match v["nextPageToken"].as_str() {
            Some(p) => page = p.into(),
            None => break,
        }
    }
    Ok(out)
}

/* ---------- the Drive app folder ---------- */

#[derive(Clone, Debug)]
pub struct File {
    pub id: String,
    pub name: String,
}

pub struct Drive {
    agent: ureq::Agent,
    refresh: String,
}

impl Drive {
    pub fn new(refresh: &str) -> Self {
        Drive { agent: crate::ai::agent(), refresh: refresh.into() }
    }

    fn send(&self, method: &str, url: &str, body: Option<(&str, Vec<u8>)>) -> Result<(u16, String), String> {
        for attempt in 0..2 {
            let auth = format!("Bearer {}", access_token(&self.agent, &self.refresh, attempt > 0)?);
            let res = match (method, &body) {
                ("GET", _) => self.agent.get(url).header("Authorization", &auth).call(),
                ("DELETE", _) => self.agent.delete(url).header("Authorization", &auth).call(),
                ("POST", Some((ct, b))) => self.agent.post(url).header("Authorization", &auth).header("Content-Type", *ct).send(&b[..]),
                ("PATCH", Some((ct, b))) => self.agent.patch(url).header("Authorization", &auth).header("Content-Type", *ct).send(&b[..]),
                _ => return Err("bad request".into()),
            };
            let mut r = res.map_err(|e| format!("Offline or network error ({e})"))?;
            let status = r.status().as_u16();
            let text = r.body_mut().with_config().limit(64 * 1024 * 1024).read_to_string().unwrap_or_default();
            if status == 401 && attempt == 0 {
                continue; // token expired early: get a fresh one once
            }
            if status >= 400 && status != 404 {
                return Err(format!("Google Drive {status}"));
            }
            return Ok((status, text));
        }
        Err(SIGN_IN_AGAIN.into())
    }

    /// Files in the app folder with this exact name (oldest first), or starting with `prefix*`.
    pub fn list(&self, name: &str) -> Result<Vec<File>, String> {
        let q = |s: &str| s.replace('\\', "\\\\").replace('\'', "\\'");
        let cond = match name.strip_suffix('*') {
            Some(p) => format!("name contains '{}' and trashed = false", q(p)),
            None => format!("name = '{}' and trashed = false", q(name)),
        };
        let url = format!("{FILES}?spaces=appDataFolder&pageSize=200&orderBy=createdTime&fields=files(id,name)&q={}", enc(&cond));
        let (_, text) = self.send("GET", &url, None)?;
        let v: Value = serde_json::from_str(&text).map_err(|_| "Google Drive sent something unreadable".to_string())?;
        Ok(v["files"].as_array().into_iter().flatten().filter_map(|f| Some(File { id: f["id"].as_str()?.into(), name: f["name"].as_str()?.into() })).collect())
    }

    pub fn read(&self, id: &str) -> Result<String, String> {
        let (status, text) = self.send("GET", &format!("{FILES}/{id}?alt=media"), None)?;
        Ok(if status == 404 { String::new() } else { text })
    }

    pub fn create(&self, name: &str, text: &str) -> Result<String, String> {
        let b = format!("memory{}", b64url(&random(9)).replace(['-', '_'], "x"));
        let meta = serde_json::json!({ "name": name, "parents": ["appDataFolder"] });
        let body = format!("--{b}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{meta}\r\n--{b}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{text}\r\n--{b}--");
        let (_, t) = self.send("POST", &format!("{UPLOAD}?uploadType=multipart&fields=id"), Some((&format!("multipart/related; boundary={b}"), body.into_bytes())))?;
        Ok(serde_json::from_str::<Value>(&t).ok().and_then(|v| v["id"].as_str().map(String::from)).unwrap_or_default())
    }

    pub fn update(&self, id: &str, text: &str) -> Result<(), String> {
        self.send("PATCH", &format!("{UPLOAD}/{id}?uploadType=media"), Some(("application/json; charset=UTF-8", text.as_bytes().to_vec())))?;
        Ok(())
    }

    pub fn remove(&self, id: &str) -> Result<(), String> {
        self.send("DELETE", &format!("{FILES}/{id}"), None)?;
        Ok(())
    }

    /// The signed-in account's email, or "" if Google won't say.
    pub fn email(&self) -> String {
        self.send("GET", "https://www.googleapis.com/drive/v3/about?fields=user(emailAddress)", None)
            .ok()
            .and_then(|(_, t)| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| v["user"]["emailAddress"].as_str().map(String::from))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encoding_and_client_file() {
        assert_eq!(enc("a b/c'd"), "a%20b%2Fc%27d");
        assert_eq!(dec("4%2F0Ab_c%3D+x"), "4/0Ab_c= x");
        let c = client_from(r#"{"installed":{"client_id":"123.apps.googleusercontent.com","client_secret":"GOCSPX-x"}}"#).unwrap();
        assert_eq!((c.id.as_str(), c.secret.as_str()), ("123.apps.googleusercontent.com", "GOCSPX-x"));
        assert_eq!(unprotect(&protect("refresh-token")).as_deref(), Some("refresh-token"));
        assert_eq!(random(32).len(), 32);
        assert_ne!(random(16), random(16));
    }
}
