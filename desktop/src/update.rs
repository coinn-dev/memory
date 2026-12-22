//! Keeps Memory.exe up to date from the GitHub releases that `npm run release` publishes, with the same
//! safety rules as the phone:
//!  - The new exe is downloaded next to the running one, checked against its SHA-256, and swapped in
//!    place (Windows lets a running exe be renamed). The old one stays as Memory.old.exe.
//!  - A new version that crashes twice before it has ever run properly is swapped back, remembered as
//!    bad, and never downloaded again.
//!  - Once the new one has run properly on two separate starts (20 s each), the old copy is deleted.

use crate::model::data_dir;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Lets the release script read this exe's version straight from the file.
pub static MARKER: &str = concat!("MEMORY_EXE_VERSION=", env!("CARGO_PKG_VERSION"), ";");

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Health {
    version: String,
    /// Starts of this version that haven't yet run 20 s.
    starts: u32,
    /// Starts of this version that ran properly.
    good: u32,
    /// Crashes of this version.
    crashes: u32,
    cleaned: bool,
    /// Versions that failed here: never installed again.
    bad: Vec<String>,
}

fn path() -> PathBuf {
    data_dir().join("update-health.json")
}
fn load() -> Health {
    std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
fn save(h: &Health) {
    if let Ok(b) = serde_json::to_vec_pretty(h) {
        let _ = crate::model::write_atomic(&path(), &b);
    }
}

pub fn newer(a: &str, b: &str) -> bool {
    let p = |v: &str| v.split('.').map(|x| x.trim().parse::<u64>().unwrap_or(0)).chain([0, 0, 0]).take(3).collect::<Vec<_>>();
    p(a) > p(b)
}

fn exe() -> Option<PathBuf> {
    std::env::current_exe().ok()
}
/// Memory.old.exe next to Memory.exe (whatever the exe is called).
fn sibling(cur: &Path, tag: &str) -> PathBuf {
    let stem = cur.file_stem().and_then(|s| s.to_str()).unwrap_or("Memory");
    cur.with_file_name(format!("{stem}.{tag}.exe"))
}

/// Where update.json lives: baked in at build time, or worked out from release.config.json next to
/// the exe (or one folder up, as in the project's release folder).
pub fn update_url() -> Option<String> {
    if let Some(u) = option_env!("MEMORY_UPDATE_URL") {
        return Some(u.to_string());
    }
    let dir = exe()?.parent()?.to_path_buf();
    [dir.join("release.config.json"), dir.parent()?.join("release.config.json")].iter().find_map(|p| {
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()?;
        Some(format!("https://github.com/{}/releases/latest/download/update.json", v["repo"].as_str()?))
    })
}

/// At the start of the main window. Returns true when it swapped back to the previous exe and started
/// it (this process should then quit).
pub fn on_start() -> bool {
    std::hint::black_box(MARKER);
    let mut h = load();
    if h.version != VERSION {
        h = Health { version: VERSION.into(), bad: std::mem::take(&mut h.bad), ..Default::default() };
    }
    h.starts += 1;
    save(&h);
    if h.good > 0 || h.crashes < 2 {
        return false;
    }
    let Some(cur) = exe() else { return false };
    let old = sibling(&cur, "old");
    if !old.exists() {
        return false;
    }
    // This version keeps failing: put the previous one back.
    let bad = sibling(&cur, "bad");
    let _ = std::fs::remove_file(&bad);
    if std::fs::rename(&cur, &bad).is_err() {
        return false;
    }
    if std::fs::rename(&old, &cur).is_err() {
        let _ = std::fs::rename(&bad, &cur);
        return false;
    }
    h.bad.push(VERSION.into());
    h.starts = 0;
    h.crashes = 0;
    save(&h);
    std::process::Command::new(&cur).spawn().is_ok()
}

/// After the app has run fine for a while. Two good starts → the old copy is deleted.
pub fn on_ready() {
    let mut h = load();
    if h.version != VERSION {
        return;
    }
    h.good += 1;
    h.starts = 0;
    if h.good >= 2 && !h.cleaned {
        if let Some(cur) = exe() {
            let mut all_gone = true;
            for tag in ["old", "bad", "new"] {
                let p = sibling(&cur, tag);
                if p.exists() && std::fs::remove_file(&p).is_err() {
                    all_gone = false; // still running somewhere (the desk card): next time
                }
            }
            h.cleaned = all_gone;
        }
    }
    save(&h);
}

/// The release key's public half. Each update file is signed on the PC that makes releases (the private
/// key never leaves it and isn't on GitHub); an update is only installed when its signature matches, so a
/// fake update can't get in even through the GitHub account.
const UPDATE_KEY: [u8; 32] = [255, 53, 88, 150, 236, 82, 167, 23, 148, 2, 44, 254, 109, 156, 82, 19, 218, 5, 3, 23, 201, 13, 195, 212, 98, 245, 125, 65, 234, 173, 244, 214];

/// The update file's real contents, if the release key signed them.
pub fn verified(j: &serde_json::Value) -> Result<serde_json::Value, String> {
    use base64::Engine;
    use ed25519_dalek::{Signature, Verifier, VerifyingKey};
    let (Some(signed), Some(sig)) = (j["signed"].as_str(), j["sig"].as_str()) else {
        return Err("This update isn't signed, so it was skipped.".into());
    };
    let sig = base64::engine::general_purpose::STANDARD.decode(sig).map_err(|_| "This update's signature is damaged.".to_string())?;
    let sig = Signature::from_slice(&sig).map_err(|_| "This update's signature is damaged.".to_string())?;
    let key = VerifyingKey::from_bytes(&UPDATE_KEY).map_err(|e| e.to_string())?;
    key.verify(signed.as_bytes(), &sig).map_err(|_| "This update's signature is wrong, so it was not installed.".to_string())?;
    serde_json::from_str(signed).map_err(|_| "Bad update file".to_string())
}

/// Looks for a newer exe and, if there is one, installs it for the next start. Ok(Some(version)) means
/// "restart to use it".
pub fn check() -> Result<Option<String>, String> {
    let Some(url) = update_url() else { return Ok(None) };
    let agent = crate::ai::agent();
    let mut r = agent.get(&url).header("Cache-Control", "no-cache").call().map_err(|e| format!("Offline ({e})"))?;
    if r.status().as_u16() != 200 {
        return Ok(None);
    }
    let j: serde_json::Value = serde_json::from_str(&r.body_mut().read_to_string().unwrap_or_default()).map_err(|_| "Bad update file".to_string())?;
    let j = verified(&j)?;
    let (Some(v), Some(link)) = (j["exe"].as_str(), j["exeUrl"].as_str()) else { return Ok(None) };
    let release = j["version"].as_str().unwrap_or(v).to_string();
    if !newer(v, VERSION) || load().bad.iter().any(|b| b == v) {
        if v == VERSION {
            remember_release(VERSION, &release); // up to date: this exe is part of that release
        }
        return Ok(None);
    }
    let cur = exe().ok_or("No exe")?;
    let staged = sibling(&cur, "new");
    let part = cur.with_extension("download");
    let mut res = agent.get(link).call().map_err(|e| format!("Download failed ({e})"))?;
    if res.status().as_u16() != 200 {
        return Err(format!("Download failed ({})", res.status()));
    }
    let bytes = res.body_mut().with_config().limit(200 * 1024 * 1024).read_to_vec().map_err(|e| e.to_string())?;
    // the signed file names the exact exe: anything else is refused
    let want = j["exeSha256"].as_str().ok_or("This update doesn't say which file to trust, so it was skipped.")?;
    let got = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect::<String>();
    if !got.eq_ignore_ascii_case(want) {
        return Err("The download didn't match the signed update; trying again later.".into());
    }
    if bytes.len() < 1_000_000 || &bytes[..2] != b"MZ" {
        return Err("The download wasn't a Windows program.".into());
    }
    std::fs::write(&part, &bytes).map_err(|e| format!("Can't save the update here ({e})"))?;
    let _ = std::fs::remove_file(&staged);
    std::fs::rename(&part, &staged).map_err(|e| e.to_string())?;
    // Swap: running exe → .old, new → exe name. Windows allows renaming a running program.
    let old = sibling(&cur, "old");
    let _ = std::fs::remove_file(&old);
    if !cur.exists() {
        // The running exe was moved, renamed or deleted while Memory was open: put the new one where it
        // was, so the next start is up to date anyway.
        std::fs::rename(&staged, &cur).map_err(|e| format!("Can't put the update in place ({e})"))?;
        remember_release(v, &release);
        return Ok(Some(release));
    }
    std::fs::rename(&cur, &old).map_err(|e| format!("Can't replace Memory.exe ({e})"))?;
    if let Err(e) = std::fs::rename(&staged, &cur) {
        let _ = std::fs::rename(&old, &cur);
        return Err(format!("Can't replace Memory.exe ({e})"));
    }
    remember_release(v, &release); // shown once the new exe runs
    Ok(Some(release))
}

/* ---------- one version number ---------- */

fn release_file() -> PathBuf {
    data_dir().join("release.txt")
}

/// The release number to show (the same one phones and GitHub show). Learned from the update check:
/// "this exe belongs to release X". Falls back to the exe's own build number.
pub fn shown_version() -> String {
    std::fs::read_to_string(release_file())
        .ok()
        .and_then(|t| {
            let (exe, rel) = t.trim().split_once(' ')?;
            (exe == VERSION).then(|| rel.to_string())
        })
        .unwrap_or_else(|| VERSION.to_string())
}

fn remember_release(exe: &str, release: &str) {
    let _ = std::fs::write(release_file(), format!("{exe} {release}"));
}

/// The version written inside a Memory .exe.
fn version_in(bytes: &[u8]) -> Option<String> {
    let tag: Vec<u8> = ["MEMORY_EXE", "_VERSION="].concat().into_bytes();
    bytes.windows(tag.len()).enumerate().filter(|(_, w)| *w == &tag[..]).find_map(|(i, _)| {
        let v: String = bytes[i + tag.len()..].iter().take(20).take_while(|b| b.is_ascii_digit() || **b == b'.').map(|b| *b as char).collect();
        v.starts_with(|c: char| c.is_ascii_digit()).then_some(v)
    })
}

/// `me` is a freshly downloaded `Memory-X.Y.Z.exe` next to an older `Memory.exe`: it takes that one's
/// place. Windows lets a running program be renamed (not overwritten), so this works while it's open.
/// Returns the main copy to start.
fn promote_at(me: &Path, version: &str) -> Option<PathBuf> {
    let name = me.file_name()?.to_str()?.to_ascii_lowercase();
    let main = me.with_file_name("Memory.exe");
    if name != format!("memory-{version}.exe") || !main.exists() || !newer(version, &version_in(&std::fs::read(&main).ok()?)?) {
        return None;
    }
    let (staged, old) = (sibling(&main, "new"), sibling(&main, "old"));
    std::fs::copy(me, &staged).ok()?;
    let _ = std::fs::remove_file(&old);
    std::fs::rename(&main, &old).ok()?;
    if std::fs::rename(&staged, &main).is_err() {
        let _ = std::fs::rename(&old, &main);
        return None;
    }
    Some(main)
}

/// True: the main copy was updated and started, so this one should close.
pub fn promote() -> bool {
    let Some(main) = exe().and_then(|me| promote_at(&me, VERSION)) else { return false };
    std::process::Command::new(main).args(std::env::args().skip(1)).spawn().is_ok()
}

/// Starts the (new) exe and lets this one close.
pub fn restart() {
    if let Some(cur) = exe() {
        let _ = std::process::Command::new(cur).spawn();
    }
}

/* ---------- crash notes ---------- */

fn crash_file() -> PathBuf {
    data_dir().join("last-crash.txt")
}

/// Writes what went wrong to %APPDATA%\Memory\last-crash.txt (shown on the next start).
pub fn catch_panics() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let bt = std::backtrace::Backtrace::force_capture();
        let thread = std::thread::current().name().unwrap_or("?").to_string();
        let text = format!(
            "Memory crash report\nWhen: {}\nApp: Memory.exe {VERSION}\nWindows: {}\nThread: {thread}\n\n{info}\n\n{bt}\n",
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S %z"),
            std::env::consts::OS
        );
        let _ = std::fs::write(crash_file(), text);
        let mut h = load();
        if h.version == VERSION {
            h.crashes += 1;
            save(&h);
        }
        prev(info);
    }));
}

/// The last crash, once: it's marked as seen when read.
pub fn take_crash() -> Option<String> {
    let f = crash_file();
    let text = std::fs::read_to_string(&f).ok()?;
    let _ = std::fs::rename(&f, data_dir().join("last-crash.seen.txt"));
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_newer_download_replaces_the_main_copy() {
        let dir = std::env::temp_dir().join(format!("mempromote-{}", crate::model::uid()));
        std::fs::create_dir_all(&dir).unwrap();
        let body = |v: &str| format!("MZ..{}{}=x..{}{}={v};..", "MEMORY_EXE", "_VERSION", "MEMORY_EXE", "_VERSION");
        let (main, new, old) = (dir.join("Memory.exe"), dir.join("Memory-1.3.12.exe"), dir.join("Memory-1.3.1.exe"));
        std::fs::write(&main, body("1.3.10")).unwrap();
        std::fs::write(&new, body("1.3.12")).unwrap();
        std::fs::write(&old, body("1.3.1")).unwrap();
        assert_eq!(promote_at(&old, "1.3.1"), None, "an old copy never replaces a newer one");
        assert_eq!(promote_at(&new, "1.3.12"), Some(main.clone()));
        assert_eq!(std::fs::read_to_string(&main).unwrap(), body("1.3.12"));
        assert_eq!(std::fs::read_to_string(dir.join("Memory.old.exe")).unwrap(), body("1.3.10"));
        assert_eq!(promote_at(&new, "1.3.12"), None, "only once");
    }

    #[test]
    fn versions_and_names() {
        assert!(newer("1.3.0", "1.2.9") && newer("1.10.0", "1.9.9") && !newer("1.2.0", "1.2.0") && newer("2", "1.9.9"));
        assert_eq!(sibling(Path::new("C:/x/Memory.exe"), "old"), Path::new("C:/x/Memory.old.exe"));
    }
}

#[cfg(test)]
mod sig_tests {
    /// A file signed with the release key (made by scripts/release.mjs's signing step) checks out,
    /// and a changed or unsigned one doesn't.
    #[test]
    fn signatures() {
        let good: serde_json::Value = serde_json::from_str(include_str!("../tests/signed-update.json")).unwrap();
        assert_eq!(super::verified(&good).unwrap()["version"], "9.9.9");
        let mut bad = good.clone();
        bad["signed"] = serde_json::Value::String(good["signed"].as_str().unwrap().replace("9.9.9", "9.9.8"));
        assert!(super::verified(&bad).is_err());
        assert!(super::verified(&serde_json::json!({ "version": "1" })).is_err());
    }
}
