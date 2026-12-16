//! Settings and data folder. `settings.json` keeps the 1.x field names so an old file can be copied over.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Settings {
    pub lang: String,
    #[serde(rename = "dynamicBar")]
    pub dynamic_bar: bool,
    #[serde(rename = "dynamicBarToken")]
    pub dynamic_bar_token: String,
    #[serde(rename = "winKey")]
    pub win_key: bool,
    #[serde(rename = "hubEmbed")]
    pub hub_embed: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { lang: String::new(), dynamic_bar: false, dynamic_bar_token: String::new(), win_key: false, hub_embed: false }
    }
}

pub fn data_dir() -> PathBuf {
    let d = std::env::var_os("SP_DATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("Spotlight")))
        .unwrap_or_else(|| PathBuf::from("."));
    let _ = std::fs::create_dir_all(&d);
    d
}

impl Settings {
    pub fn load() -> Settings {
        let f = data_dir().join("settings.json");
        let mut s: Settings = std::fs::read(&f).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        if s.lang.is_empty() {
            // first run: follow the system language
            s.lang = if system_is_turkish() { "tr".into() } else { "en".into() };
        }
        s
    }

    pub fn save(&self) {
        if let Ok(b) = serde_json::to_vec(self) {
            let _ = std::fs::write(data_dir().join("settings.json"), b);
        }
    }
}

fn system_is_turkish() -> bool {
    std::env::var("LANG").map(|l| l.starts_with("tr")).unwrap_or(false) || crate::winapi::ui_language_is_turkish()
}


/// First run of 2.0: bring over what the 1.x (Electron) version saved, once. Skipped when SP_DATA points the data
/// somewhere else (development).
pub fn import_from_electron() {
    if std::env::var_os("SP_DATA").is_some() {
        return;
    }
    let new = data_dir();
    let marker = new.join(".imported-1x");
    if marker.exists() {
        return;
    }
    let Some(appdata) = std::env::var_os("APPDATA") else { return };
    let old = PathBuf::from(appdata).join("spotlight-clone");
    if old.is_dir() {
        // same field names, so the file can be copied as it is
        let s = new.join("settings.json");
        if !s.exists() {
            let _ = std::fs::copy(old.join("settings.json"), &s);
        }
        let u = new.join("usage.bin");
        if !u.exists() {
            if let Ok(usage) = spotlight_core::store::import_usage_json(&old.join("usage.json")) {
                let _ = spotlight_core::store::save_usage(&u, &usage);
            }
        }
    }
    let _ = std::fs::write(marker, "1");
}
