use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use skillloom_auto_absorb::{AbsorbPolicy, DEFAULT_DEBOUNCE_MS};
use skillloom_context_hygiene::{DEFAULT_HEAVY_TOKENS, DEFAULT_STALE_DAYS};
use skillloom_ssot_engine::manifest::atomic_write;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiLanguage {
    #[default]
    En,
    Zh,
}

/// Persistent desktop app preferences stored at `~/.config/skillloom/app-settings.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppSettings {
    #[serde(default)]
    pub watch_policy: AbsorbPolicy,
    #[serde(default = "default_debounce_ms")]
    pub debounce_ms: u64,
    #[serde(default = "default_stale_days")]
    pub stale_days: u64,
    #[serde(default = "default_heavy_tokens")]
    pub heavy_token_threshold: u64,
    #[serde(default = "default_true")]
    pub notifications_enabled: bool,
    #[serde(default)]
    pub language: UiLanguage,
}

fn default_debounce_ms() -> u64 {
    DEFAULT_DEBOUNCE_MS
}

fn default_stale_days() -> u64 {
    DEFAULT_STALE_DAYS
}

fn default_heavy_tokens() -> u64 {
    DEFAULT_HEAVY_TOKENS
}

fn default_true() -> bool {
    true
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            watch_policy: AbsorbPolicy::SafeNotify,
            debounce_ms: DEFAULT_DEBOUNCE_MS,
            stale_days: DEFAULT_STALE_DAYS,
            heavy_token_threshold: DEFAULT_HEAVY_TOKENS,
            notifications_enabled: true,
            language: UiLanguage::En,
        }
    }
}

pub fn settings_path(config_dir: &Path) -> PathBuf {
    config_dir.join("app-settings.json")
}

pub fn load_settings(config_dir: &Path) -> Result<AppSettings, String> {
    let path = settings_path(config_dir);
    if !path.exists() {
        return Ok(AppSettings::default());
    }
    let raw = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&raw).map_err(|e| format!("parse {}: {e}", path.display()))
}

pub fn save_settings(config_dir: &Path, settings: &AppSettings) -> Result<(), String> {
    let path = settings_path(config_dir);
    let json = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    atomic_write(&path, json.as_bytes()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn settings_default_and_round_trip_cleanly() {
        let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
        let def = load_settings(tmp.path()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(def.language, UiLanguage::En);
        assert_eq!(def.watch_policy, AbsorbPolicy::SafeNotify);
        assert_eq!(def.debounce_ms, 1500);

        let updated = AppSettings {
            watch_policy: AbsorbPolicy::AutoSafe,
            debounce_ms: 800,
            stale_days: 45,
            heavy_token_threshold: 180,
            notifications_enabled: false,
            language: UiLanguage::Zh,
        };
        save_settings(tmp.path(), &updated).unwrap_or_else(|e| panic!("{e}"));
        let reloaded = load_settings(tmp.path()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(reloaded, updated);
    }
}
