//! Pairing devices for sync: one device that already syncs hands its GitHub token, gist id and Gemini
//! key to another as a short code ("MEM1-…"), or as a QR code the phone's camera opens in Memory
//! (memory://pair?c=…). Same format as the phone app's pair.ts. The code unlocks your notes.

use crate::settings::Settings;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde::{Deserialize, Serialize};

const PREFIX: &str = "MEM1-";

/// GitHub's "new token" page with only the gist permission ticked.
pub const TOKEN_URL: &str = "https://github.com/settings/tokens/new?scopes=gist&description=Memory%20sync";

#[derive(Serialize, Deserialize, Default, PartialEq, Debug)]
struct Pair {
    t: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    g: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    k: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    m: String,
}

/// This device's pairing code ("" when sync isn't set up).
pub fn code(s: &Settings) -> String {
    if s.gh_token.trim().is_empty() {
        return String::new();
    }
    let p = Pair { t: s.gh_token.trim().into(), g: s.gist_id.clone(), k: s.gemini_key.trim().into(), m: if s.gemini_key.is_empty() { String::new() } else { s.model.clone() } };
    format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(serde_json::to_vec(&p).unwrap_or_default()))
}

/// The link inside the QR code: the phone's camera opens it in Memory.
pub fn link(code: &str) -> String {
    format!("memory://pair?c={code}")
}

/// Apply a pasted code (or a link containing one). Gemini settings are only filled in if empty here.
pub fn apply(input: &str, s: &mut Settings) -> Result<(), String> {
    let start = input.find(PREFIX).ok_or("That isn't a Memory pairing code.")?;
    let body: String = input[start + PREFIX.len()..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
    let bytes = URL_SAFE_NO_PAD.decode(body.as_bytes()).map_err(|_| "That pairing code is damaged. Copy it again.")?;
    let p: Pair = serde_json::from_slice(&bytes).map_err(|_| "That pairing code is damaged. Copy it again.")?;
    if p.t.is_empty() {
        return Err("That pairing code has no sync key.".into());
    }
    s.gh_token = p.t;
    s.gist_id = p.g;
    s.sync_error.clear();
    if s.gemini_key.is_empty() && !p.k.is_empty() {
        s.gemini_key = p.k;
        if !p.m.is_empty() {
            s.model = p.m;
        }
    }
    Ok(())
}

/// QR modules for `text` (true = dark), and the side length.
pub fn qr(text: &str) -> Option<(Vec<bool>, usize)> {
    let q = qrcode::QrCode::with_error_correction_level(text.as_bytes(), qrcode::EcLevel::L).ok()?;
    let w = q.width();
    Some((q.to_colors().into_iter().map(|c| c == qrcode::Color::Dark).collect(), w))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_phone_format() {
        let a = Settings { gh_token: "ghp_abc".into(), gist_id: "g1".into(), gemini_key: "AIza".into(), model: "gemini-flash-latest".into(), ..Default::default() };
        let c = code(&a);
        assert!(c.starts_with("MEM1-"));
        let mut b = Settings::default();
        apply(&format!("memory://pair?c={c}"), &mut b).unwrap();
        assert_eq!((b.gh_token.as_str(), b.gist_id.as_str(), b.gemini_key.as_str()), ("ghp_abc", "g1", "AIza"));
        // what the phone app makes: base64url of {"t":"x","g":"y"}
        let phone = format!("MEM1-{}", URL_SAFE_NO_PAD.encode(br#"{"t":"x","g":"y"}"#));
        let mut c2 = Settings { gemini_key: "mine".into(), ..Default::default() };
        apply(&phone, &mut c2).unwrap();
        assert_eq!((c2.gh_token.as_str(), c2.gist_id.as_str(), c2.gemini_key.as_str()), ("x", "y", "mine"));
        assert!(apply("hello", &mut c2).is_err());
        assert!(qr(&link(&c)).is_some());
    }
}
