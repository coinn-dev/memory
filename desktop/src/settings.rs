use crate::model::{data_dir, write_atomic};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemeChoice,
    /// Locked to this Windows account in settings.json (see `locked`), like the Google sign-in.
    #[serde(with = "locked")]
    pub gemini_key: String,
    pub model: String,
    #[serde(with = "locked")]
    pub gh_token: String,
    pub gist_id: String,
    pub last_sync: i64,
    pub sync_error: String,
    /// Draw the calendar onto the Windows wallpaper (background mode, starts with Windows).
    pub wallpaper: bool,
    /// Calendar weeks start on Sunday (0) or Monday (1).
    pub week_start: u32,
    /// Google sign-in for sync: the refresh token, locked to this Windows account (DPAPI). Empty = off.
    pub google_token: String,
    pub google_email: String,
    /// When the Gemini key/model last changed here (synced so a new device gets them).
    pub ai_at: i64,
    /// Day of the last Drive snapshot made from this PC.
    pub backup_day: String,
    /// Bigger text and controls: 1.0, 1.15 or 1.3.
    pub text_size: f32,
    /// Stronger text and lines.
    pub contrast: bool,
    /// Calendar style on the desk card and wallpaper (see tradition.rs), synced with the phone.
    pub cal_style: String,
    /// The button colour as #rrggbb ('' = ink), synced with the phone.
    pub accent: String,
    /// Private notes' salt and check value, passed along in sync so every device can unlock them.
    pub vault_salt: String,
    pub vault_check: String,
    /// The "Sign in with Google?" question was answered (or put off for good).
    pub signin_asked: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: ThemeChoice::System,
            gemini_key: String::new(),
            model: "gemini-flash-latest".into(),
            gh_token: String::new(),
            gist_id: String::new(),
            last_sync: 0,
            sync_error: String::new(),
            wallpaper: false,
            week_start: 1,
            google_token: String::new(),
            google_email: String::new(),
            ai_at: 0,
            backup_day: String::new(),
            text_size: 1.0,
            contrast: false,
            cal_style: "east".into(),
            accent: String::new(),
            vault_salt: String::new(),
            vault_check: String::new(),
            signin_asked: false,
        }
    }
}

impl Settings {
    /// Signed in with Google (and the token still unlocks on this PC).
    pub fn google(&self) -> bool {
        !self.google_refresh().is_empty()
    }
    pub fn google_refresh(&self) -> String {
        if self.google_token.is_empty() {
            return String::new();
        }
        crate::google::unprotect(&self.google_token).unwrap_or_default()
    }
    pub fn sync_on(&self) -> bool {
        self.google() || !self.gh_token.trim().is_empty()
    }
    pub fn sync_job(&self) -> crate::sync::Job {
        crate::sync::Job {
            gh_token: self.gh_token.trim().to_string(),
            gist_id: self.gist_id.clone(),
            google: self.google_refresh(),
            last_sync: self.last_sync,
            gemini_key: self.gemini_key.clone(),
            model: self.model.clone(),
            ai_at: self.ai_at,
            theme: match self.theme {
                ThemeChoice::System => "system",
                ThemeChoice::Light => "light",
                ThemeChoice::Dark => "dark",
            }
            .into(),
            week_start: self.week_start,
            cal_style: self.cal_style.clone(),
            accent: self.accent.clone(),
            vault_salt: self.vault_salt.clone(),
            vault_check: self.vault_check.clone(),
            backup_day: self.backup_day.clone(),
        }
    }
    /// The button colour, if one is chosen.
    pub fn accent_color(&self) -> Option<eframe::egui::Color32> {
        let h = self.accent.strip_prefix('#')?;
        if h.len() != 6 {
            return None;
        }
        let v = u32::from_str_radix(h, 16).ok()?;
        Some(eframe::egui::Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
    }
    pub fn load() -> Self {
        std::fs::read(data_dir().join("settings.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    pub fn save(&self) {
        if let Ok(b) = serde_json::to_vec_pretty(self) {
            let _ = write_atomic(&data_dir().join("settings.json"), &b);
        }
    }
}

/// Secrets in settings.json are stored locked to this Windows user account (DPAPI), so copying the file
/// to another account or PC (or reading it from a backup) doesn't reveal them. Files from older versions
/// held them in plain text; those are read as they are and locked on the next save.
pub mod locked {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &str, s: S) -> Result<S::Ok, S::Error> {
        if v.is_empty() {
            s.serialize_str("")
        } else {
            s.serialize_str(&crate::google::protect(v))
        }
    }

    /// Set when a saved key couldn't be unlocked (e.g. the Windows password was reset by someone else).
    pub static LOST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
        let v = String::deserialize(d)?;
        Ok(if v.starts_with("dpapi:") || v.starts_with("plain:") {
            crate::google::unprotect(&v).unwrap_or_else(|| {
                LOST.store(true, std::sync::atomic::Ordering::Relaxed);
                String::new()
            })
        } else {
            v
        })
    }
}

#[cfg(test)]
mod locked_tests {
    #[test]
    fn keys_round_trip_and_old_files_still_load() {
        let s = super::Settings { gemini_key: "AIzaSECRET".into(), gh_token: "ghp_SECRET".into(), ..Default::default() };
        let json = serde_json::to_string(&s).unwrap();
        assert!(!json.contains("AIzaSECRET") && !json.contains("ghp_SECRET"), "not stored in plain text");
        let back: super::Settings = serde_json::from_str(&json).unwrap();
        assert_eq!((back.gemini_key.as_str(), back.gh_token.as_str()), ("AIzaSECRET", "ghp_SECRET"));
        let old: super::Settings = serde_json::from_str(r#"{"gemini_key":"AIzaOLD","gh_token":""}"#).unwrap();
        assert_eq!(old.gemini_key, "AIzaOLD");
    }
}
