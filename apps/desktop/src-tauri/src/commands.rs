use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use skillloom_agent_registry::env::expand_tilde;
use skillloom_agent_registry::{
    AgentId, AgentRegistry, DetectedAgent, DiscoveryMode, EnvProvider, SyncMode, SystemEnv,
};
use skillloom_auto_absorb::{AbsorbDecision, AbsorbService, IntakeCandidate, ResolveResult};
use skillloom_context_hygiene::{
    ArchiveResult, ArchivedSkillMeta, AuditOptions, HygieneAuditReport, HygieneService,
    RestoreResult,
};
use skillloom_package_lifecycle::{
    InstallOptions, InstallResult, PackageManager, RegistrySkillHit, SkillReferences,
    SkillUpdateCheck, UninstallOptions, UninstallResult,
};
use skillloom_ssot_engine::{
    DirDiff, DoctorReport, PromoteDestination, SkillMatrix, SkillName, SsotEngine, SyncOptions,
    SyncPlan, SyncResult, TransactionRecord, TransactionSummary, UndoResult,
    resolve_dev_source_path, resolve_direct_dev_skill,
};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

use crate::settings::{AppSettings, save_settings};
use crate::state::AppState;

fn build_engine() -> Result<SsotEngine, String> {
    let reg = AgentRegistry::load(&SystemEnv, None).map_err(|e| e.to_string())?;
    SsotEngine::new(reg).map_err(|e| e.to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToggleResult {
    pub agent: AgentId,
    pub skill: SkillName,
    pub enabled: bool,
    pub tx_id: Option<String>,
}

/// Core testable implementation for toggling a single skill ON/OFF on an agent.
///
/// - For Hub skills: only `DedicatedDir` agents can be toggled individually.
/// - For Direct Dev skills (in `manifest.dev_roots` and NOT in `~/.agents/skills/`):
///   ANY agent with a `skills_dir` (including `NativeHub` agents like Codex/Qoder) can be toggled,
///   symlinking directly to the dev skill folder without touching `~/.agents/skills/`.
pub fn toggle_agent_skill_core(
    engine: &SsotEngine,
    agent_id: &AgentId,
    skill: &SkillName,
    enabled: bool,
) -> Result<ToggleResult, String> {
    let spec = engine
        .registry()
        .get(agent_id.as_str())
        .ok_or_else(|| format!("unknown agent '{agent_id}'"))?;

    let mut manifest = engine.load_manifest().map_err(|e| e.to_string())?;
    let is_direct_dev =
        resolve_direct_dev_skill(&manifest, engine.registry().hub_dir(), skill).is_some();

    if is_direct_dev {
        // Clicking a HubOnly agent (e.g. Antigravity) on a direct dev skill mounts it into Hub.
        if spec.discovery == DiscoveryMode::HubOnly {
            if !enabled {
                return Ok(ToggleResult {
                    agent: agent_id.clone(),
                    skill: skill.clone(),
                    enabled: false,
                    tx_id: None,
                });
            }
            let rec = engine
                .mount_dev_skill_to_hub(skill)
                .map_err(|e| e.to_string())?;
            return Ok(ToggleResult {
                agent: agent_id.clone(),
                skill: skill.clone(),
                enabled: true,
                tx_id: Some(rec.id),
            });
        }
        if spec.skills_dir.is_none() {
            return Err(format!(
                "agent '{agent_id}' is Hub-only and has no dedicated skills directory"
            ));
        }
        if !enabled {
            let tx = engine
                .unlink_dev_skill(skill, std::slice::from_ref(agent_id))
                .map_err(|e| e.to_string())?;
            return Ok(ToggleResult {
                agent: agent_id.clone(),
                skill: skill.clone(),
                enabled: false,
                tx_id: tx.map(|r| r.id),
            });
        }
        let rec = engine
            .link_dev_skill(skill, std::slice::from_ref(agent_id))
            .map_err(|e| e.to_string())?;
        return Ok(ToggleResult {
            agent: agent_id.clone(),
            skill: skill.clone(),
            enabled: true,
            tx_id: Some(rec.id),
        });
    }

    // Clicking a HubOnly agent (e.g. Antigravity) to disable a Hub-mounted dev skill
    // unmounts it from ~/.agents/skills/ back to direct-link mode (preserving source code).
    if spec.discovery == DiscoveryMode::HubOnly
        && !enabled
        && resolve_dev_source_path(&manifest, engine.registry().hub_dir(), skill).is_some()
    {
        let tx = engine
            .unmount_dev_skill_from_hub(skill)
            .map_err(|e| e.to_string())?;
        return Ok(ToggleResult {
            agent: agent_id.clone(),
            skill: skill.clone(),
            enabled: false,
            tx_id: tx.map(|r| r.id),
        });
    }

    if spec.discovery != DiscoveryMode::DedicatedDir {
        return Err(format!(
            "agent '{agent_id}' natively reads ~/.agents/skills and cannot be toggled individually"
        ));
    }

    if !enabled {
        let pm = PackageManager::new(engine.clone());
        let res = pm
            .detach(skill, std::slice::from_ref(agent_id))
            .map_err(|e| e.to_string())?;
        return Ok(ToggleResult {
            agent: agent_id.clone(),
            skill: skill.clone(),
            enabled: false,
            tx_id: res.tx_id,
        });
    }

    let hub_skill = engine.registry().hub_dir().join(skill.as_str());
    if !hub_skill.exists() {
        return Err(format!("skill '{skill}' not found in Hub"));
    }
    let skills_dir = spec
        .skills_dir
        .as_ref()
        .ok_or_else(|| format!("agent '{agent_id}' has no skills_dir"))?;

    let policy = manifest.targets.entry(agent_id.clone()).or_default();
    let sync_mode = policy.sync_mode_override.unwrap_or(spec.sync_mode);
    policy.skills.insert(skill.clone());
    policy.allow_local_override.remove(skill);

    let dest = skills_dir.join(skill.as_str());
    let mut tx = engine
        .journal()
        .begin(format!("enable {skill} on {agent_id}"));

    if let Ok(meta) = std::fs::symlink_metadata(&dest) {
        if meta.file_type().is_symlink() {
            tx.remove_symlink(&dest).map_err(|e| e.to_string())?;
        } else if meta.is_dir() {
            tx.backup_dir(&dest, agent_id.as_str())
                .map_err(|e| e.to_string())?;
        }
    }

    match sync_mode {
        SyncMode::Symlink => tx
            .create_symlink(&dest, &hub_skill)
            .map_err(|e| e.to_string())?,
        SyncMode::Copy => tx.copy_dir(&hub_skill, &dest).map_err(|e| e.to_string())?,
    }

    let serialized = toml::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
    tx.write_manifest(engine.manifest_path(), &serialized)
        .map_err(|e| e.to_string())?;
    let rec = tx.commit().map_err(|e| e.to_string())?;

    Ok(ToggleResult {
        agent: agent_id.clone(),
        skill: skill.clone(),
        enabled: true,
        tx_id: Some(rec.id),
    })
}

#[tauri::command]
pub fn get_agents(include_all: bool) -> Result<Vec<DetectedAgent>, String> {
    let engine = build_engine()?;
    Ok(if include_all {
        engine.registry().probe_all()
    } else {
        engine.registry().detect_installed()
    })
}

#[tauri::command]
pub fn get_status() -> Result<SkillMatrix, String> {
    build_engine()?.status().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn run_doctor() -> Result<DoctorReport, String> {
    build_engine()?.doctor().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn plan_sync(opts: SyncOptions) -> Result<SyncPlan, String> {
    build_engine()?.plan_sync(opts).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn apply_sync(opts: SyncOptions) -> Result<SyncResult, String> {
    build_engine()?.apply_sync(opts).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn diff_agent_skill(agent: String, skill: String) -> Result<DirDiff, String> {
    let engine = build_engine()?;
    let sname = SkillName::new(skill).map_err(|e| e.to_string())?;
    let spec = engine
        .registry()
        .get(&agent)
        .ok_or_else(|| format!("unknown agent '{agent}'"))?;
    let sdir = spec
        .skills_dir
        .as_ref()
        .ok_or_else(|| format!("agent '{agent}' has no separate skills_dir"))?;
    let manifest = engine.load_manifest().map_err(|e| e.to_string())?;
    let hub_path = engine.registry().hub_dir().join(sname.as_str());
    let left = if hub_path.exists() {
        hub_path
    } else {
        resolve_direct_dev_skill(&manifest, engine.registry().hub_dir(), &sname).unwrap_or(hub_path)
    };
    let right = sdir.join(sname.as_str());
    SsotEngine::diff_dirs(&left, &right).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn toggle_agent_skill(
    agent: String,
    skill: String,
    enabled: bool,
) -> Result<ToggleResult, String> {
    let engine = build_engine()?;
    let aid = AgentId::new(agent).map_err(|e| e.to_string())?;
    let sname = SkillName::new(skill).map_err(|e| e.to_string())?;
    toggle_agent_skill_core(&engine, &aid, &sname, enabled)
}

#[tauri::command]
pub async fn search_registry_skills(
    query: String,
    limit: Option<usize>,
) -> Result<Vec<RegistrySkillHit>, String> {
    let lim = limit.unwrap_or(10);
    tauri::async_runtime::spawn_blocking(move || {
        PackageManager::search_registry(&query, lim).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn install_skill(source: String, opts: InstallOptions) -> Result<InstallResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let pm = PackageManager::new(build_engine()?);
        let parsed = PackageManager::parse_source(&source).map_err(|e| e.to_string())?;
        pm.install(&parsed, opts).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn inspect_refs(skill: String) -> Result<SkillReferences, String> {
    let pm = PackageManager::new(build_engine()?);
    let sname = SkillName::new(skill).map_err(|e| e.to_string())?;
    pm.inspect_references(&sname).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn uninstall_skill(skill: String, opts: UninstallOptions) -> Result<UninstallResult, String> {
    let pm = PackageManager::new(build_engine()?);
    let sname = SkillName::new(skill).map_err(|e| e.to_string())?;
    pm.uninstall(&sname, opts).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn check_updates(skill: Option<String>) -> Result<Vec<SkillUpdateCheck>, String> {
    let pm = PackageManager::new(build_engine()?);
    let filter = match skill {
        Some(s) => Some(vec![SkillName::new(s).map_err(|e| e.to_string())?]),
        None => None,
    };
    pm.check_updates(filter.as_deref())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn update_skill(skill: String) -> Result<InstallResult, String> {
    let pm = PackageManager::new(build_engine()?);
    let sname = SkillName::new(skill).map_err(|e| e.to_string())?;
    pm.update(&sname).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn promote_skill(
    agent: String,
    skill: String,
    to_dev: bool,
    dev_root: Option<String>,
) -> Result<TransactionRecord, String> {
    let engine = build_engine()?;
    let aid = AgentId::new(agent).map_err(|e| e.to_string())?;
    let sname = SkillName::new(skill).map_err(|e| e.to_string())?;
    let dest = if to_dev {
        let root = match dev_root {
            Some(p) if !p.trim().is_empty() => PathBuf::from(p),
            _ => SystemEnv
                .home_dir()
                .ok_or_else(|| "unable to determine home directory".to_string())?
                .join("dev/skills"),
        };
        PromoteDestination::Dev { dev_root: root }
    } else {
        PromoteDestination::Hub
    };
    engine
        .promote(&aid, &sname, dest)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn scan_intake() -> Result<Vec<IntakeCandidate>, String> {
    let svc = AbsorbService::new(build_engine()?);
    svc.scan_and_refresh().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_intake() -> Result<Vec<IntakeCandidate>, String> {
    let svc = AbsorbService::new(build_engine()?);
    svc.list_pending().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn resolve_intake(id: String, decision: AbsorbDecision) -> Result<ResolveResult, String> {
    let svc = AbsorbService::new(build_engine()?);
    svc.resolve(&id, decision).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn run_audit(opts: AuditOptions) -> Result<HygieneAuditReport, String> {
    let svc = HygieneService::new(PackageManager::new(build_engine()?));
    svc.audit(opts).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn archive_skill(skill: String) -> Result<ArchiveResult, String> {
    let svc = HygieneService::new(PackageManager::new(build_engine()?));
    let sname = SkillName::new(skill).map_err(|e| e.to_string())?;
    svc.archive(&sname).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_archived() -> Result<Vec<ArchivedSkillMeta>, String> {
    let svc = HygieneService::new(PackageManager::new(build_engine()?));
    svc.list_archived().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn restore_skill(skill: String) -> Result<RestoreResult, String> {
    let svc = HygieneService::new(PackageManager::new(build_engine()?));
    let sname = SkillName::new(skill).map_err(|e| e.to_string())?;
    svc.restore(&sname).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_transactions() -> Result<Vec<TransactionSummary>, String> {
    build_engine()?
        .list_transactions()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn undo_transaction(tx_id: Option<String>) -> Result<UndoResult, String> {
    build_engine()?
        .undo(tx_id.as_deref())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn prune_backups(keep_last: usize) -> Result<usize, String> {
    build_engine()?
        .prune_backups(keep_last)
        .map_err(|e| e.to_string())
}

fn strip_surrounding_quotes(raw: &str) -> &str {
    let mut s = raw.trim();
    loop {
        if s.len() >= 2
            && ((s.starts_with('"') && s.ends_with('"'))
                || (s.starts_with('\'') && s.ends_with('\'')))
        {
            s = s[1..s.len() - 1].trim();
        } else {
            break;
        }
    }
    s
}

/// Strip Windows extended-length verbatim prefix (`\\?\C:\...` or `\\?\UNC\...`)
/// produced by `std::fs::canonicalize` so paths stay clean and portable in `manifest.toml` and UI.
fn strip_windows_verbatim_prefix(path: PathBuf) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(unc) = s.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{unc}"));
    }
    if let Some(stripped) = s.strip_prefix(r"\\?\") {
        return PathBuf::from(stripped);
    }
    path
}

fn normalize_dev_root_path(raw: &str, env: &dyn EnvProvider) -> Result<PathBuf, String> {
    let cleaned = strip_surrounding_quotes(raw);
    if cleaned.is_empty() {
        return Err("dev skills folder path cannot be empty".to_string());
    }
    let expanded = expand_tilde(cleaned, env).map_err(|e| e.to_string())?;
    let resolved = std::fs::canonicalize(&expanded).unwrap_or(expanded);
    Ok(strip_windows_verbatim_prefix(resolved))
}

#[tauri::command]
pub fn get_dev_roots() -> Result<Vec<String>, String> {
    let roots = build_engine()?
        .list_dev_roots()
        .map_err(|e| e.to_string())?;
    Ok(roots.into_iter().map(|p| p.display().to_string()).collect())
}

#[tauri::command]
pub async fn pick_dev_root_folder(app: AppHandle) -> Result<Option<String>, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    app.dialog().file().pick_folder(move |folder| {
        let _ = tx.send(folder);
    });
    let picked = tauri::async_runtime::spawn_blocking(move || rx.recv().ok().flatten())
        .await
        .map_err(|e| e.to_string())?;
    let Some(file_path) = picked else {
        return Ok(None);
    };
    let path = file_path
        .into_path()
        .map_err(|e| format!("selected folder is not a local filesystem path: {e}"))?;
    let cleaned = strip_windows_verbatim_prefix(path);
    Ok(Some(cleaned.display().to_string()))
}

#[tauri::command]
pub fn add_dev_root(path: String) -> Result<Vec<String>, String> {
    let resolved = normalize_dev_root_path(&path, &SystemEnv)?;
    if !resolved.is_dir() {
        return Err(format!("folder does not exist: {}", resolved.display()));
    }
    let roots = build_engine()?
        .add_dev_root(resolved)
        .map_err(|e| e.to_string())?;
    Ok(roots.into_iter().map(|p| p.display().to_string()).collect())
}

#[tauri::command]
pub fn remove_dev_root(path: String) -> Result<Vec<String>, String> {
    let engine = build_engine()?;
    let trimmed = strip_surrounding_quotes(&path);
    let _ = engine.remove_dev_root(std::path::Path::new(path.trim()));
    let _ = engine.remove_dev_root(std::path::Path::new(trimmed));
    if let Ok(resolved) = normalize_dev_root_path(&path, &SystemEnv) {
        let roots = engine
            .remove_dev_root(&resolved)
            .map_err(|e| e.to_string())?;
        return Ok(roots.into_iter().map(|p| p.display().to_string()).collect());
    }
    let roots = engine.list_dev_roots().map_err(|e| e.to_string())?;
    Ok(roots.into_iter().map(|p| p.display().to_string()).collect())
}

#[tauri::command]
pub fn mount_dev_to_hub(skill: String) -> Result<Option<String>, String> {
    let sname = SkillName::new(skill).map_err(|e| e.to_string())?;
    let rec = build_engine()?
        .mount_dev_skill_to_hub(&sname)
        .map_err(|e| e.to_string())?;
    Ok(Some(rec.id))
}

#[tauri::command]
pub fn unmount_dev_from_hub(skill: String) -> Result<Option<String>, String> {
    let sname = SkillName::new(skill).map_err(|e| e.to_string())?;
    let rec = build_engine()?
        .unmount_dev_skill_from_hub(&sname)
        .map_err(|e| e.to_string())?;
    Ok(rec.map(|r| r.id))
}

#[tauri::command]
pub fn get_app_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    Ok(state.current_settings())
}

#[tauri::command]
pub fn update_app_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    let reg = AgentRegistry::load(&SystemEnv, None).map_err(|e| e.to_string())?;
    save_settings(reg.config_dir(), &settings)?;

    let prev = state.current_settings();
    if let Ok(mut guard) = state.settings.lock() {
        *guard = settings.clone();
    }

    if prev.watch_policy != settings.watch_policy
        || prev.debounce_ms != settings.debounce_ms
        || prev.notifications_enabled != settings.notifications_enabled
        || prev.language != settings.language
    {
        state.restart_watcher(&app, &settings)?;
    }

    Ok(settings)
}

#[cfg(test)]
mod tests {
    use skillloom_agent_registry::MockEnv;
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn toggle_agent_skill_enables_and_detaches_cleanly() {
        let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
        let home = tmp.path();
        std::fs::create_dir_all(home.join(".agents/skills/demo")).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(home.join(".agents/skills/demo/SKILL.md"), "# Demo\n")
            .unwrap_or_else(|e| panic!("{e}"));
        std::fs::create_dir_all(home.join(".claude/skills")).unwrap_or_else(|e| panic!("{e}"));

        let env = MockEnv::with_home(home);
        let reg = AgentRegistry::load(&env, None).unwrap_or_else(|e| panic!("{e}"));
        let engine = SsotEngine::new(reg).unwrap_or_else(|e| panic!("{e}"));

        let claude = AgentId::new("claude").unwrap_or_else(|e| panic!("{e}"));
        let demo = SkillName::new("demo").unwrap_or_else(|e| panic!("{e}"));

        let on = toggle_agent_skill_core(&engine, &claude, &demo, true)
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(on.enabled);
        assert!(home.join(".claude/skills/demo").is_symlink());

        let off = toggle_agent_skill_core(&engine, &claude, &demo, false)
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(!off.enabled);
        assert!(!home.join(".claude/skills/demo").exists());
        assert!(home.join(".agents/skills/demo/SKILL.md").exists());

        // NativeHub agent must refuse individual toggle for Hub skills
        let codex = AgentId::new("codex").unwrap_or_else(|e| panic!("{e}"));
        assert!(toggle_agent_skill_core(&engine, &codex, &demo, true).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn toggle_direct_dev_skill_works_on_both_dedicated_and_native_hub_agents() {
        let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
        let home = tmp.path();
        std::fs::create_dir_all(home.join(".claude/skills")).unwrap_or_else(|e| panic!("{e}"));
        std::fs::create_dir_all(home.join(".codex/skills")).unwrap_or_else(|e| panic!("{e}"));

        let dev_root = home.join("my-dev-skills");
        let dev_skill = dev_root.join("alpha-dev");
        std::fs::create_dir_all(&dev_skill).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(dev_skill.join("SKILL.md"), "# Alpha Dev\n")
            .unwrap_or_else(|e| panic!("{e}"));

        let env = MockEnv::with_home(home);
        let reg = AgentRegistry::load(&env, None).unwrap_or_else(|e| panic!("{e}"));
        let engine = SsotEngine::new(reg).unwrap_or_else(|e| panic!("{e}"));
        engine
            .add_dev_root(dev_root)
            .unwrap_or_else(|e| panic!("{e}"));

        let codex = AgentId::new("codex").unwrap_or_else(|e| panic!("{e}"));
        let claude = AgentId::new("claude").unwrap_or_else(|e| panic!("{e}"));
        let alpha = SkillName::new("alpha-dev").unwrap_or_else(|e| panic!("{e}"));

        // Toggle ON for NativeHub agent (codex) -> direct symlink without touching ~/.agents/skills/
        let on_codex = toggle_agent_skill_core(&engine, &codex, &alpha, true)
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(on_codex.enabled);
        assert!(home.join(".codex/skills/alpha-dev").is_symlink());
        assert!(
            home.join(".agents/skills/alpha-dev")
                .symlink_metadata()
                .is_err()
        );

        // Toggle ON for DedicatedDir agent (claude)
        let on_claude = toggle_agent_skill_core(&engine, &claude, &alpha, true)
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(on_claude.enabled);
        assert!(home.join(".claude/skills/alpha-dev").is_symlink());

        // Toggle OFF for codex -> removes symlink, preserves dev source
        let off_codex = toggle_agent_skill_core(&engine, &codex, &alpha, false)
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(!off_codex.enabled);
        assert!(
            home.join(".codex/skills/alpha-dev")
                .symlink_metadata()
                .is_err()
        );
        assert!(dev_skill.join("SKILL.md").exists());
    }

    #[test]
    fn normalizes_windows_quoted_and_verbatim_paths() {
        assert_eq!(
            strip_surrounding_quotes(r#"  "C:\Users\alice\dev\skills"  "#),
            r"C:\Users\alice\dev\skills"
        );
        assert_eq!(
            strip_windows_verbatim_prefix(PathBuf::from(r"\\?\C:\Users\alice\dev\skills")),
            PathBuf::from(r"C:\Users\alice\dev\skills")
        );
        assert_eq!(
            strip_windows_verbatim_prefix(PathBuf::from(r"\\?\UNC\server\share\skills")),
            PathBuf::from(r"\\server\share\skills")
        );
    }
}
