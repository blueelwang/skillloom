use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use skillloom_agent_registry::{AgentId, DiscoveryMode};
use skillloom_ssot_engine::{
    EngineError, SkillName, SsotEngine, resolve_dev_source_path, resolve_direct_dev_skill,
};

use crate::error::LifecycleError;
use crate::lockfile::load_lockfile;
use crate::side_effects::{ConfigRefHit, audit_side_effects};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillReferences {
    pub skill: SkillName,
    pub exists_in_hub: bool,
    pub is_dev_source: bool,
    pub dedicated_agents: Vec<AgentId>,
    pub native_hub_agents: Vec<AgentId>,
    pub config_refs: Vec<ConfigRefHit>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetachResult {
    pub skill: SkillName,
    pub detached_agents: Vec<AgentId>,
    pub skipped_native_agents: Vec<AgentId>,
    pub tx_id: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UninstallOptions {
    pub detach_all: bool,
    pub force: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UninstallResult {
    pub skill: SkillName,
    pub detached_agents: Vec<AgentId>,
    pub removed_from_hub: bool,
    pub preserved_dev_source: Option<PathBuf>,
    pub config_refs: Vec<ConfigRefHit>,
    pub tx_id: Option<String>,
}

/// Inspect every active reference to `skill` across agents and config files.
pub fn inspect_references(
    engine: &SsotEngine,
    skill: &SkillName,
) -> Result<SkillReferences, LifecycleError> {
    let registry = engine.registry();
    let manifest = engine.load_manifest()?;
    let hub_skill = registry.hub_dir().join(skill.as_str());
    let exists_in_hub = hub_skill.symlink_metadata().is_ok();
    let is_dev_source = resolve_dev_source_path(&manifest, registry.hub_dir(), skill).is_some()
        || resolve_direct_dev_skill(&manifest, registry.hub_dir(), skill).is_some();

    let mut dedicated_set: BTreeSet<AgentId> = BTreeSet::new();
    let mut native_set: BTreeSet<AgentId> = BTreeSet::new();

    for detected in registry.probe_all() {
        let spec = &detected.spec;
        let policy = manifest.targets.get(&spec.id);
        let is_installed = detected.home_exists || detected.skills_dir_exists;

        match spec.discovery {
            DiscoveryMode::HubOnly => {
                if is_installed && exists_in_hub {
                    native_set.insert(spec.id.clone());
                }
            }
            DiscoveryMode::NativeHub => {
                if exists_in_hub {
                    if is_installed {
                        native_set.insert(spec.id.clone());
                    }
                } else {
                    let declared = policy.is_some_and(|p| p.skills.contains(skill));
                    let on_disk = spec
                        .skills_dir
                        .as_ref()
                        .is_some_and(|d| d.join(skill.as_str()).symlink_metadata().is_ok());
                    let is_override =
                        policy.is_some_and(|p| p.allow_local_override.contains(skill));
                    if (declared || on_disk) && !is_override {
                        dedicated_set.insert(spec.id.clone());
                    }
                }
            }
            DiscoveryMode::DedicatedDir => {
                let declared = policy.is_some_and(|p| p.skills.contains(skill));
                let on_disk = spec
                    .skills_dir
                    .as_ref()
                    .is_some_and(|d| d.join(skill.as_str()).symlink_metadata().is_ok());
                let is_override = policy.is_some_and(|p| p.allow_local_override.contains(skill));
                if (declared || on_disk) && !is_override {
                    dedicated_set.insert(spec.id.clone());
                }
            }
        }
    }

    let config_refs = audit_side_effects(registry, skill)?;

    Ok(SkillReferences {
        skill: skill.clone(),
        exists_in_hub,
        is_dev_source,
        dedicated_agents: dedicated_set.into_iter().collect(),
        native_hub_agents: native_set.into_iter().collect(),
        config_refs,
    })
}

/// Detach `skill` from specific `DedicatedDir` agents without touching the Hub copy or other agents.
pub fn detach_skill(
    engine: &SsotEngine,
    skill: &SkillName,
    agents: &[AgentId],
) -> Result<DetachResult, LifecycleError> {
    let registry = engine.registry();
    let mut manifest = engine.load_manifest()?;
    let exists_in_hub = registry
        .hub_dir()
        .join(skill.as_str())
        .symlink_metadata()
        .is_ok();
    let mut tx = engine.journal().begin(format!("detach {skill}"));

    let mut detached_agents = Vec::new();
    let mut skipped_native_agents = Vec::new();
    let mut manifest_changed = false;

    for agent_id in agents {
        let spec = registry
            .get(agent_id.as_str())
            .ok_or_else(|| EngineError::UnknownAgent(agent_id.to_string()))?;

        let can_detach = spec.discovery == DiscoveryMode::DedicatedDir
            || (!exists_in_hub && spec.skills_dir.is_some());
        if !can_detach {
            skipped_native_agents.push(agent_id.clone());
            continue;
        }

        let mut agent_touched = false;
        if let Some(skills_dir) = &spec.skills_dir {
            let entry = skills_dir.join(skill.as_str());
            if let Ok(meta) = std::fs::symlink_metadata(&entry) {
                if meta.file_type().is_symlink() {
                    tx.remove_symlink(&entry)?;
                    agent_touched = true;
                } else if meta.is_dir() {
                    tx.backup_dir(&entry, agent_id.as_str())?;
                    agent_touched = true;
                }
            }
        }

        if let Some(policy) = manifest.targets.get_mut(agent_id)
            && policy.skills.remove(skill)
        {
            manifest_changed = true;
            agent_touched = true;
        }

        if agent_touched {
            detached_agents.push(agent_id.clone());
        }
    }

    if manifest_changed {
        let serialized =
            toml::to_string_pretty(&manifest).map_err(|source| EngineError::ManifestSerialize {
                path: engine.manifest_path().to_path_buf(),
                source,
            })?;
        tx.write_manifest(engine.manifest_path(), &serialized)?;
    }

    let tx_id = if tx.is_empty() {
        None
    } else {
        Some(tx.commit()?.id)
    };

    Ok(DetachResult {
        skill: skill.clone(),
        detached_agents,
        skipped_native_agents,
        tx_id,
    })
}

/// Ref-counted, reversible uninstall of `skill` from Hub (and optionally all referencing agents).
///
/// Never deletes a developer's source directory in `dev_sources` — only unmounts the Hub symlink.
pub fn uninstall_skill(
    engine: &SsotEngine,
    lockfile_path: &Path,
    skill: &SkillName,
    opts: UninstallOptions,
) -> Result<UninstallResult, LifecycleError> {
    let refs = inspect_references(engine, skill)?;
    if !refs.exists_in_hub && !refs.is_dev_source {
        return Err(LifecycleError::NotInstalled(skill.clone()));
    }

    if !refs.dedicated_agents.is_empty() && !opts.detach_all && !opts.force {
        return Err(LifecycleError::SkillStillReferenced {
            skill: skill.clone(),
            agents: refs.dedicated_agents,
        });
    }

    let registry = engine.registry();
    let mut manifest = engine.load_manifest()?;
    let mut lockfile = load_lockfile(lockfile_path)?;
    let mut tx = engine.journal().begin(format!("uninstall {skill}"));

    let mut detached_agents = Vec::new();
    let mut manifest_changed = false;

    // 1. Detach all DedicatedDir agent references inside this same transaction.
    for agent_id in &refs.dedicated_agents {
        if let Some(spec) = registry.get(agent_id.as_str())
            && let Some(skills_dir) = &spec.skills_dir
        {
            let entry = skills_dir.join(skill.as_str());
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
        detached_agents.push(agent_id.clone());
    }

    // 2. Remove from Hub: unmount symlink if dev_source (preserving source code!), else backup Hub dir.
    let symlink_dev_path = resolve_dev_source_path(&manifest, registry.hub_dir(), skill);
    let manifest_dev_removed = manifest.dev_sources.remove(skill);
    if manifest_dev_removed.is_some() {
        manifest_changed = true;
    }
    let preserved_dev_source = manifest_dev_removed.or(symlink_dev_path);

    let hub_skill = registry.hub_dir().join(skill.as_str());
    let mut removed_from_hub = false;
    if let Ok(meta) = std::fs::symlink_metadata(&hub_skill) {
        if meta.file_type().is_symlink() {
            tx.remove_symlink(&hub_skill)?;
            removed_from_hub = true;
        } else if meta.is_dir() {
            tx.backup_dir(&hub_skill, "hub-uninstall")?;
            removed_from_hub = true;
        }
    }

    // 3. Persist updated manifest & lockfile inside the same transaction so `undo` restores both!
    if manifest_changed {
        let serialized =
            toml::to_string_pretty(&manifest).map_err(|source| EngineError::ManifestSerialize {
                path: engine.manifest_path().to_path_buf(),
                source,
            })?;
        tx.write_manifest(engine.manifest_path(), &serialized)?;
    }

    if lockfile.skills.remove(skill).is_some() {
        let serialized = toml::to_string_pretty(&lockfile).map_err(|source| {
            LifecycleError::LockfileSerialize {
                path: lockfile_path.to_path_buf(),
                source,
            }
        })?;
        tx.write_manifest(lockfile_path, &serialized)?;
    }

    let tx_id = if tx.is_empty() {
        None
    } else {
        Some(tx.commit()?.id)
    };

    Ok(UninstallResult {
        skill: skill.clone(),
        detached_agents,
        removed_from_hub,
        preserved_dev_source,
        config_refs: refs.config_refs,
        tx_id,
    })
}
