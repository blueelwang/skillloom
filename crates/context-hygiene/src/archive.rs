use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use skillloom_agent_registry::{AgentId, DiscoveryMode, SyncMode};
use skillloom_package_lifecycle::{LockedSkill, PackageManager};
use skillloom_ssot_engine::{EngineError, SkillName, resolve_dev_source_path};

use crate::error::HygieneError;
use crate::tokens::estimate_skill_tokens;

/// Metadata sidecar stored at `<config_dir>/archived-skills/<skill>.meta.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchivedSkillMeta {
    pub skill: SkillName,
    pub archived_at: DateTime<Utc>,
    pub startup_tokens: u64,
    pub previous_agents: Vec<AgentId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dev_source_path: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locked_entry: Option<LockedSkill>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchiveResult {
    pub skill: SkillName,
    pub reclaimed_startup_tokens_per_agent: u64,
    pub detached_agents: Vec<AgentId>,
    pub preserved_dev_source: Option<PathBuf>,
    pub tx_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestoreResult {
    pub skill: SkillName,
    pub restored_agents: Vec<AgentId>,
    pub restored_as_dev: bool,
    pub tx_id: Option<String>,
}

pub fn archive_dir(config_dir: &Path) -> PathBuf {
    config_dir.join("archived-skills")
}

fn meta_path(root: &Path, skill: &SkillName) -> PathBuf {
    root.join(format!("{skill}.meta.json"))
}

/// Cold-archive an active Hub skill: detaches DedicatedDir links, moves Hub copy to cold storage
/// (or unmounts Hub symlink for `dev_sources` without touching source code), and saves restore metadata.
pub fn archive_skill(
    pm: &PackageManager,
    skill: &SkillName,
) -> Result<ArchiveResult, HygieneError> {
    let engine = pm.engine();
    let registry = engine.registry();
    let refs = pm.inspect_references(skill)?;
    if !refs.exists_in_hub && !refs.is_dev_source {
        return Err(HygieneError::SkillNotInHub(skill.clone()));
    }

    let cold_root = archive_dir(registry.config_dir());
    let cold_meta_path = meta_path(&cold_root, skill);
    let cold_dir = cold_root.join(skill.as_str());
    if cold_meta_path.exists() || cold_dir.exists() {
        return Err(HygieneError::AlreadyArchived(skill.clone()));
    }

    let hub_skill = registry.hub_dir().join(skill.as_str());
    let (startup_tokens, _) = estimate_skill_tokens(&hub_skill, skill.as_str());

    let mut manifest = engine.load_manifest()?;
    let mut lockfile = pm.load_lockfile()?;
    let mut tx = engine.journal().begin(format!("archive {skill}"));

    let mut manifest_changed = false;

    // 1. Detach all referencing DedicatedDir agents
    for agent_id in &refs.dedicated_agents {
        if let Some(spec) = registry.get(agent_id.as_str())
            && let Some(sdir) = &spec.skills_dir
        {
            let entry = sdir.join(skill.as_str());
            if let Ok(meta) = std::fs::symlink_metadata(&entry) {
                if meta.file_type().is_symlink() {
                    tx.remove_symlink(&entry)?;
                } else if meta.is_dir() {
                    tx.backup_dir(&entry, agent_id.as_str())?;
                }
            }
        }
        if let Some(policy) = manifest.targets.get_mut(agent_id)
            && policy.skills.remove(skill)
        {
            manifest_changed = true;
        }
    }

    // 2. Unmount Hub symlink (if dev_source) OR move Hub dir into cold archive
    let detected_dev_path = resolve_dev_source_path(&manifest, registry.hub_dir(), skill);
    let manifest_dev_removed = manifest.dev_sources.remove(skill);
    if manifest_dev_removed.is_some() {
        manifest_changed = true;
    }
    let dev_source_path = manifest_dev_removed.or(detected_dev_path);

    if let Ok(meta) = std::fs::symlink_metadata(&hub_skill) {
        if meta.file_type().is_symlink() {
            tx.remove_symlink(&hub_skill)?;
        } else if meta.is_dir() {
            tx.move_dir(&hub_skill, &cold_dir)?;
        }
    }

    let locked_entry = lockfile.skills.remove(skill);

    // 3. Persist cold-archive metadata, manifest, and lockfile inside the same transaction
    let archive_meta = ArchivedSkillMeta {
        skill: skill.clone(),
        archived_at: Utc::now(),
        startup_tokens,
        previous_agents: refs.dedicated_agents.clone(),
        dev_source_path: dev_source_path.clone(),
        locked_entry: locked_entry.clone(),
    };
    let meta_json = serde_json::to_string_pretty(&archive_meta).map_err(|source| {
        HygieneError::ArchiveMetaJson {
            path: cold_meta_path.clone(),
            source,
        }
    })?;
    tx.write_manifest(&cold_meta_path, &meta_json)?;

    if manifest_changed {
        let serialized =
            toml::to_string_pretty(&manifest).map_err(|source| EngineError::ManifestSerialize {
                path: engine.manifest_path().to_path_buf(),
                source,
            })?;
        tx.write_manifest(engine.manifest_path(), &serialized)?;
    }

    if locked_entry.is_some() {
        let serialized = toml::to_string_pretty(&lockfile).map_err(|source| {
            skillloom_package_lifecycle::LifecycleError::LockfileSerialize {
                path: pm.lockfile_path().to_path_buf(),
                source,
            }
        })?;
        tx.write_manifest(pm.lockfile_path(), &serialized)?;
    }

    let tx_id = Some(tx.commit()?.id);
    Ok(ArchiveResult {
        skill: skill.clone(),
        reclaimed_startup_tokens_per_agent: startup_tokens,
        detached_agents: refs.dedicated_agents,
        preserved_dev_source: dev_source_path,
        tx_id,
    })
}

/// List all cold-archived skills sorted newest first.
pub fn list_archived(config_dir: &Path) -> Result<Vec<ArchivedSkillMeta>, HygieneError> {
    let cold_root = archive_dir(config_dir);
    if !cold_root.exists() {
        return Ok(Vec::new());
    }

    let mut items = Vec::new();
    for entry_res in
        std::fs::read_dir(&cold_root).map_err(|source| HygieneError::io(&cold_root, source))?
    {
        let entry = entry_res.map_err(|source| HygieneError::io(&cold_root, source))?;
        let path = entry.path();
        if !path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.ends_with(".meta.json"))
        {
            continue;
        }
        let raw =
            std::fs::read_to_string(&path).map_err(|source| HygieneError::io(&path, source))?;
        let meta: ArchivedSkillMeta = serde_json::from_str(&raw)
            .map_err(|source| HygieneError::ArchiveMetaJson { path, source })?;
        items.push(meta);
    }

    items.sort_by(|a, b| {
        b.archived_at
            .cmp(&a.archived_at)
            .then_with(|| a.skill.cmp(&b.skill))
    });
    Ok(items)
}

/// Restore a cold-archived skill back into Hub and re-link its previously attached DedicatedDir agents.
pub fn restore_skill(
    pm: &PackageManager,
    skill: &SkillName,
) -> Result<RestoreResult, HygieneError> {
    let engine = pm.engine();
    let registry = engine.registry();
    let cold_root = archive_dir(registry.config_dir());
    let cold_meta_path = meta_path(&cold_root, skill);
    let cold_dir = cold_root.join(skill.as_str());

    if !cold_meta_path.exists() {
        return Err(HygieneError::ArchivedNotFound(skill.clone()));
    }
    let raw = std::fs::read_to_string(&cold_meta_path)
        .map_err(|source| HygieneError::io(&cold_meta_path, source))?;
    let meta: ArchivedSkillMeta =
        serde_json::from_str(&raw).map_err(|source| HygieneError::ArchiveMetaJson {
            path: cold_meta_path.clone(),
            source,
        })?;

    let hub_skill = registry.hub_dir().join(skill.as_str());
    if hub_skill.symlink_metadata().is_ok() {
        return Err(HygieneError::HubConflict {
            skill: skill.clone(),
            path: hub_skill,
        });
    }

    let mut manifest = engine.load_manifest()?;
    let mut lockfile = pm.load_lockfile()?;
    let mut tx = engine.journal().begin(format!("restore {skill}"));
    let mut manifest_changed = false;

    // 1. Restore Hub entry
    let restored_as_dev = if let Some(dev_src) = &meta.dev_source_path {
        if !dev_src.exists() {
            return Err(HygieneError::MissingDevSource {
                skill: skill.clone(),
                path: dev_src.clone(),
            });
        }
        tx.create_symlink(&hub_skill, dev_src)?;
        manifest.dev_sources.insert(skill.clone(), dev_src.clone());
        manifest_changed = true;
        true
    } else {
        if !cold_dir.exists() {
            return Err(HygieneError::ArchivedNotFound(skill.clone()));
        }
        tx.move_dir(&cold_dir, &hub_skill)?;
        false
    };

    // 2. Re-link previously attached DedicatedDir agents
    let mut restored_agents = Vec::new();
    for agent_id in &meta.previous_agents {
        let Some(spec) = registry.get(agent_id.as_str()) else {
            continue;
        };
        if spec.discovery != DiscoveryMode::DedicatedDir {
            continue;
        }
        let Some(sdir) = &spec.skills_dir else {
            continue;
        };
        let policy = manifest.targets.entry(agent_id.clone()).or_default();
        let sync_mode = policy.sync_mode_override.unwrap_or(spec.sync_mode);
        let dest = sdir.join(skill.as_str());
        if dest.symlink_metadata().is_err() {
            match sync_mode {
                SyncMode::Symlink => tx.create_symlink(&dest, &hub_skill)?,
                SyncMode::Copy => tx.copy_dir(&hub_skill, &dest)?,
            }
        }
        if policy.skills.insert(skill.clone()) {
            manifest_changed = true;
        }
        restored_agents.push(agent_id.clone());
    }

    // 3. Restore lockfile entry if present, update manifest, and clean up cold meta file
    if manifest_changed {
        let serialized =
            toml::to_string_pretty(&manifest).map_err(|source| EngineError::ManifestSerialize {
                path: engine.manifest_path().to_path_buf(),
                source,
            })?;
        tx.write_manifest(engine.manifest_path(), &serialized)?;
    }

    if let Some(locked) = meta.locked_entry {
        lockfile.skills.insert(skill.clone(), locked);
        let serialized = toml::to_string_pretty(&lockfile).map_err(|source| {
            skillloom_package_lifecycle::LifecycleError::LockfileSerialize {
                path: pm.lockfile_path().to_path_buf(),
                source,
            }
        })?;
        tx.write_manifest(pm.lockfile_path(), &serialized)?;
    }

    let tx_id = Some(tx.commit()?.id);
    let _ = std::fs::remove_file(&cold_meta_path);

    Ok(RestoreResult {
        skill: skill.clone(),
        restored_agents,
        restored_as_dev,
        tx_id,
    })
}
