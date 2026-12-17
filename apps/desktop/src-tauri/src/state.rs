use std::sync::Mutex;
use std::time::Duration;

use skillloom_agent_registry::{AgentRegistry, SystemEnv};
use skillloom_auto_absorb::{
    AbsorbService, IntakeClassification, WatchConfig, WatchEvent, WatchHandle,
};
use skillloom_ssot_engine::SsotEngine;
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::NotificationExt;

use crate::settings::{AppSettings, UiLanguage, load_settings};

pub const WATCH_EVENT_NAME: &str = "skillloom://watch-event";

/// Shared Tauri managed state holding live settings and the background `WatchHandle`.
pub struct AppState {
    pub settings: Mutex<AppSettings>,
    watcher: Mutex<Option<WatchHandle>>,
}

impl AppState {
    pub fn initialize() -> Self {
        let loaded = AgentRegistry::load(&SystemEnv, None)
            .ok()
            .and_then(|reg| load_settings(reg.config_dir()).ok())
            .unwrap_or_default();
        Self {
            settings: Mutex::new(loaded),
            watcher: Mutex::new(None),
        }
    }

    pub fn current_settings(&self) -> AppSettings {
        self.settings.lock().map(|g| g.clone()).unwrap_or_default()
    }

    /// Start or restart the background native OS watcher with `settings`.
    pub fn restart_watcher(&self, app: &AppHandle, settings: &AppSettings) -> Result<(), String> {
        // Stop previous watcher cleanly before starting a new one.
        if let Ok(mut guard) = self.watcher.lock()
            && let Some(prev) = guard.take()
        {
            prev.stop();
        }

        let reg = AgentRegistry::load(&SystemEnv, None).map_err(|e| e.to_string())?;
        let engine = SsotEngine::new(reg).map_err(|e| e.to_string())?;
        let svc = AbsorbService::new(engine);

        let (handle, rx) = svc
            .start_watcher(WatchConfig {
                policy: settings.watch_policy,
                debounce: Duration::from_millis(settings.debounce_ms.max(200)),
            })
            .map_err(|e| e.to_string())?;

        if let Ok(mut guard) = self.watcher.lock() {
            *guard = Some(handle);
        }

        let app_clone = app.clone();
        let notify_enabled = settings.notifications_enabled;
        let lang = settings.language;

        std::thread::spawn(move || {
            for ev in rx {
                let _ = app_clone.emit(WATCH_EVENT_NAME, &ev);
                if notify_enabled {
                    send_os_notification(&app_clone, &ev, lang);
                }
            }
        });

        Ok(())
    }
}

fn send_os_notification(app: &AppHandle, ev: &WatchEvent, lang: UiLanguage) {
    let (title, body) = match ev {
        WatchEvent::CandidateDetected { candidate } => {
            let is_conflict = matches!(
                candidate.classification,
                IntakeClassification::DriftConflict { .. }
            );
            match (lang, is_conflict) {
                (UiLanguage::Zh, true) => (
                    "SkillLoom：检测到技能冲突",
                    format!(
                        "{} 中新装的 {} 与真源存在差异，点击查看 Diff",
                        candidate.agent, candidate.skill
                    ),
                ),
                (UiLanguage::Zh, false) => (
                    "SkillLoom：发现新安装技能",
                    format!(
                        "检测到 {} 安装了 {}，点击一键收编至统一真源",
                        candidate.agent, candidate.skill
                    ),
                ),
                (UiLanguage::En, true) => (
                    "SkillLoom: Skill Drift Conflict",
                    format!(
                        "{} installed '{}' which differs from Hub. Click to review diff.",
                        candidate.agent, candidate.skill
                    ),
                ),
                (UiLanguage::En, false) => (
                    "SkillLoom: New Agent Skill Detected",
                    format!(
                        "{} installed '{}'. Click to absorb into ~/.agents/skills.",
                        candidate.agent, candidate.skill
                    ),
                ),
            }
        }
        WatchEvent::AutoAbsorbed { candidate, .. } => match lang {
            UiLanguage::Zh => (
                "SkillLoom：已自动收编技能",
                format!(
                    "已将 {}/{} 收编至 ~/.agents/skills 并同步软链",
                    candidate.agent, candidate.skill
                ),
            ),
            UiLanguage::En => (
                "SkillLoom: Skill Auto-Absorbed",
                format!(
                    "Absorbed {}/{} into ~/.agents/skills cleanly.",
                    candidate.agent, candidate.skill
                ),
            ),
        },
        WatchEvent::CandidateCleared { .. } | WatchEvent::WatchError { .. } => return,
    };

    let _ = app.notification().builder().title(title).body(body).show();
}
