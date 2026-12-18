use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use skillloom_agent_registry::{AgentId, AgentRegistry, DiscoveryMode, SyncMode};

use crate::doctor::{
    active_agents, dirs_have_same_hash, effective_sync_mode, link_matches_expected,
    resolve_one_hop, scan_hub_skills,
};
use crate::error::EngineError;
use crate::journal::{JournalStore, TransactionRecord};
use crate::manifest::{Manifest, TargetPolicy};
use crate::skill::{SkillName, resolve_direct_dev_skill, scan_dev_root_skills};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncOptions {
    /// Backup and replace duplicate real directories in `DedicatedDir` agents with symlinks.
    pub replace_copies: bool,
    /// Backup and remove shadowing copies/links inside `NativeHub` agents (e.g. Codex, Qoder).
    pub clean_shadows: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SyncAction {
    MountDevSource {
        skill: SkillName,
        source: PathBuf,
        hub_link: PathBuf,
    },
    RelinkHubMount {
        skill: SkillName,
        hub_link: PathBuf,
        old_target: PathBuf,
        new_target: PathBuf,
    },
    ReplaceHubDirWithMount {
        skill: SkillName,
        hub_link: PathBuf,
        source: PathBuf,
    },
    CreateLink {
        agent: AgentId,
        skill: SkillName,
        link: PathBuf,
        target: PathBuf,
    },
    RelinkAgent {
        agent: AgentId,
        skill: SkillName,
        link: PathBuf,
        old_target: PathBuf,
        new_target: PathBuf,
    },
    ReplaceCopyWithLink {
        agent: AgentId,
        skill: SkillName,
        path: PathBuf,
        target: PathBuf,
    },
    SyncCopy {
        agent: AgentId,
        skill: SkillName,
        source: PathBuf,
        dest: PathBuf,
        replace_existing: bool,
    },
    CleanShadowDir {
        agent: AgentId,
        skill: SkillName,
        path: PathBuf,
    },
    CleanShadowLink {
        agent: AgentId,
        skill: SkillName,
        path: PathBuf,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncPlan {
    pub actions: Vec<SyncAction>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncResult {
    pub tx_id: Option<String>,
    pub applied_actions: Vec<SyncAction>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PromoteDestination {
    Hub,
    Dev { dev_root: PathBuf },
}

/// Pure dry-run computation of sync actions (performs zero filesystem mutations).
pub fn plan_sync(
    registry: &AgentRegistry,
    manifest: &Manifest,
    opts: SyncOptions,
) -> Result<SyncPlan, EngineError> {
    let hub_dir = registry.hub_dir();
    let mut actions = Vec::new();
    let mut warnings = Vec::new();

    // 1. Mount dev_sources into hub_dir.
    let mut expected_hub_skills: BTreeSet<SkillName> =
        scan_hub_skills(hub_dir)?.skills.into_keys().collect();

    for (skill, src_path) in &manifest.dev_sources {
        if !src_path.exists() {
            warnings.push(format!(
                "dev_source '{skill}' missing on disk: {}",
                src_path.display()
            ));
            continue;
        }
        expected_hub_skills.insert(skill.clone());

        let hub_link = hub_dir.join(skill.as_str());
        match std::fs::symlink_metadata(&hub_link) {
            Err(_) => actions.push(SyncAction::MountDevSource {
                skill: skill.clone(),
                source: src_path.clone(),
                hub_link,
            }),
            Ok(m) if m.file_type().is_symlink() => {
                if !link_matches_expected(&hub_link, src_path)? {
                    let old_target = resolve_one_hop(&hub_link)?;
                    actions.push(SyncAction::RelinkHubMount {
                        skill: skill.clone(),
                        hub_link,
                        old_target,
                        new_target: src_path.clone(),
                    });
                }
            }
            Ok(m) if m.is_dir() => {
                if opts.replace_copies {
                    actions.push(SyncAction::ReplaceHubDirWithMount {
                        skill: skill.clone(),
                        hub_link,
                        source: src_path.clone(),
                    });
                } else {
                    warnings.push(format!(
                        "hub entry '{}' is a real directory; pass replace_copies=true to backup and replace",
                        hub_link.display()
                    ));
                }
            }
            Ok(_) => {}
        }
    }

    // 1b. Discover direct dev skills from manifest.dev_roots (NOT mounted to hub_dir).
    let dev_scan = scan_dev_root_skills(&manifest.dev_roots)?;
    for missing_root in dev_scan.missing_roots {
        warnings.push(format!(
            "dev_root missing on disk: {}",
            missing_root.display()
        ));
    }
    let direct_dev_skills: BTreeMap<SkillName, PathBuf> = dev_scan
        .skills
        .into_iter()
        .filter(|(k, _)| !expected_hub_skills.contains(k))
        .map(|(k, (path, _, _))| (k, path))
        .collect();

    // 2. Sync each active agent.
    let empty_policy = TargetPolicy::default();
    for spec in active_agents(registry, manifest) {
        let Some(skills_dir) = &spec.skills_dir else {
            continue; // HubOnly
        };
        let policy = manifest.targets.get(&spec.id).unwrap_or(&empty_policy);
        let sync_mode = effective_sync_mode(spec, Some(policy));

        for skill in &policy.skills {
            let (target_link, source_for_hash) = if expected_hub_skills.contains(skill) {
                if spec.discovery != DiscoveryMode::DedicatedDir {
                    continue;
                }
                let hub_skill = hub_dir.join(skill.as_str());
                let src = manifest
                    .dev_sources
                    .get(skill)
                    .cloned()
                    .unwrap_or_else(|| hub_skill.clone());
                (hub_skill, src)
            } else if let Some(dev_path) = direct_dev_skills.get(skill) {
                // Direct dev skill: symlink/copy directly from dev_root into agent's skills_dir
                // (works for both DedicatedDir AND NativeHub agents without touching ~/.agents/skills/).
                (dev_path.clone(), dev_path.clone())
            } else {
                warnings.push(format!(
                    "[{}] declared skill '{skill}' not found in hub or dev_roots",
                    spec.id
                ));
                continue;
            };

            if policy.allow_local_override.contains(skill) {
                continue;
            }
            let dest = skills_dir.join(skill.as_str());

            match sync_mode {
                SyncMode::Symlink => match std::fs::symlink_metadata(&dest) {
                    Err(_) => actions.push(SyncAction::CreateLink {
                        agent: spec.id.clone(),
                        skill: skill.clone(),
                        link: dest,
                        target: target_link,
                    }),
                    Ok(m) if m.file_type().is_symlink() => {
                        if !link_matches_expected(&dest, &target_link)? {
                            let old_target = resolve_one_hop(&dest)?;
                            actions.push(SyncAction::RelinkAgent {
                                agent: spec.id.clone(),
                                skill: skill.clone(),
                                link: dest,
                                old_target,
                                new_target: target_link,
                            });
                        }
                    }
                    Ok(m) if m.is_dir() => {
                        if opts.replace_copies {
                            actions.push(SyncAction::ReplaceCopyWithLink {
                                agent: spec.id.clone(),
                                skill: skill.clone(),
                                path: dest,
                                target: target_link,
                            });
                        } else {
                            warnings.push(format!(
                                "[{}] '{}' is a real directory copy; pass replace_copies=true to backup and replace",
                                spec.id,
                                dest.display()
                            ));
                        }
                    }
                    Ok(_) => {}
                },
                SyncMode::Copy => match std::fs::symlink_metadata(&dest) {
                    Err(_) => actions.push(SyncAction::SyncCopy {
                        agent: spec.id.clone(),
                        skill: skill.clone(),
                        source: source_for_hash,
                        dest,
                        replace_existing: false,
                    }),
                    Ok(m) if m.file_type().is_symlink() => {
                        actions.push(SyncAction::SyncCopy {
                            agent: spec.id.clone(),
                            skill: skill.clone(),
                            source: source_for_hash,
                            dest,
                            replace_existing: true,
                        });
                    }
                    Ok(m) if m.is_dir() => {
                        if !dirs_have_same_hash(&dest, &source_for_hash)? {
                            actions.push(SyncAction::SyncCopy {
                                agent: spec.id.clone(),
                                skill: skill.clone(),
                                source: source_for_hash,
                                dest,
                                replace_existing: true,
                            });
                        }
                    }
                    Ok(_) => {}
                },
            }
        }

        // Clean redundant shadowing copies/links inside NativeHub agents.
        if opts.clean_shadows && spec.discovery == DiscoveryMode::NativeHub && skills_dir.exists() {
            for entry_res in std::fs::read_dir(skills_dir)
                .map_err(|source| EngineError::io(skills_dir, source))?
            {
                let entry = entry_res.map_err(|source| EngineError::io(skills_dir, source))?;
                let fname = entry.file_name().to_string_lossy().to_string();
                if AgentRegistry::is_ignored(spec, &fname) {
                    continue;
                }
                let Ok(skill) = SkillName::new(fname) else {
                    continue;
                };
                if !expected_hub_skills.contains(&skill)
                    || policy.allow_local_override.contains(&skill)
                {
                    continue;
                }
                let path = entry.path();
                let meta = std::fs::symlink_metadata(&path)
                    .map_err(|source| EngineError::io(&path, source))?;
                if meta.file_type().is_symlink() {
                    actions.push(SyncAction::CleanShadowLink {
                        agent: spec.id.clone(),
                        skill,
                        path,
                    });
                } else if meta.is_dir() {
                    actions.push(SyncAction::CleanShadowDir {
                        agent: spec.id.clone(),
                        skill,
                        path,
                    });
                }
            }
        }
    }

    Ok(SyncPlan { actions, warnings })
}

/// Execute `plan_sync` inside a recorded, reversible transaction.
pub fn apply_sync(
    registry: &AgentRegistry,
    manifest: &Manifest,
    journal: &JournalStore,
    opts: SyncOptions,
) -> Result<SyncResult, EngineError> {
    let plan = plan_sync(registry, manifest, opts)?;
    if plan.actions.is_empty() {
        return Ok(SyncResult {
            tx_id: None,
            applied_actions: Vec::new(),
            warnings: plan.warnings,
        });
    }

    let mut tx = journal.begin(format!("sync ({} actions)", plan.actions.len()));

    for action in &plan.actions {
        match action {
            SyncAction::MountDevSource {
                source, hub_link, ..
            } => {
                tx.create_symlink(hub_link, source)?;
            }
            SyncAction::RelinkHubMount {
                hub_link,
                new_target,
                ..
            } => {
                tx.replace_symlink(hub_link, new_target)?;
            }
            SyncAction::ReplaceHubDirWithMount {
                hub_link, source, ..
            } => {
                tx.backup_dir(hub_link, "hub")?;
                tx.create_symlink(hub_link, source)?;
            }
            SyncAction::CreateLink { link, target, .. } => {
                tx.create_symlink(link, target)?;
            }
            SyncAction::RelinkAgent {
                link, new_target, ..
            } => {
                tx.replace_symlink(link, new_target)?;
            }
            SyncAction::ReplaceCopyWithLink {
                agent,
                path,
                target,
                ..
            } => {
                tx.backup_dir(path, agent.as_str())?;
                tx.create_symlink(path, target)?;
            }
            SyncAction::SyncCopy {
                agent,
                source,
                dest,
                replace_existing,
                ..
            } => {
                if *replace_existing {
                    let meta = std::fs::symlink_metadata(dest)
                        .map_err(|err| EngineError::io(dest, err))?;
                    if meta.file_type().is_symlink() {
                        tx.remove_symlink(dest)?;
                    } else if meta.is_dir() {
                        tx.backup_dir(dest, agent.as_str())?;
                    }
                }
                tx.copy_dir(source, dest)?;
            }
            SyncAction::CleanShadowDir { agent, path, .. } => {
                tx.backup_dir(path, agent.as_str())?;
            }
            SyncAction::CleanShadowLink { path, .. } => {
                tx.remove_symlink(path)?;
            }
        }
    }

    let record = tx.commit()?;
    Ok(SyncResult {
        tx_id: Some(record.id),
        applied_actions: plan.actions,
        warnings: plan.warnings,
    })
}

/// Promote a real local-only skill directory from an agent into Hub (or Dev + Hub mount).
pub fn promote_skill(
    registry: &AgentRegistry,
    manifest_path: &std::path::Path,
    manifest: &Manifest,
    journal: &JournalStore,
    agent_id: &AgentId,
    skill: &SkillName,
    dest: PromoteDestination,
) -> Result<TransactionRecord, EngineError> {
    let spec = registry
        .get(agent_id.as_str())
        .ok_or_else(|| EngineError::UnknownAgent(agent_id.to_string()))?;
    let skills_dir = spec
        .skills_dir
        .as_ref()
        .ok_or_else(|| EngineError::AgentHasNoSkillsDir(agent_id.to_string()))?;
    let src = skills_dir.join(skill.as_str());

    let meta = std::fs::symlink_metadata(&src).map_err(|_| EngineError::SkillNotFound {
        skill: skill.to_string(),
        path: src.clone(),
    })?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(EngineError::ExpectedRealDirectory { path: src });
    }

    let hub_skill = registry.hub_dir().join(skill.as_str());
    if hub_skill.symlink_metadata().is_ok() {
        return Err(EngineError::DestinationExists { path: hub_skill });
    }

    let mut updated_manifest = manifest.clone();
    let mut tx = journal.begin(format!("promote {agent_id}/{skill}"));

    match &dest {
        PromoteDestination::Hub => {
            tx.move_dir(&src, &hub_skill)?;
        }
        PromoteDestination::Dev { dev_root } => {
            let dev_dest = dev_root.join(skill.as_str());
            if dev_dest.symlink_metadata().is_ok() {
                return Err(EngineError::DestinationExists { path: dev_dest });
            }
            tx.move_dir(&src, &dev_dest)?;
            tx.create_symlink(&hub_skill, &dev_dest)?;
            updated_manifest.dev_sources.insert(skill.clone(), dev_dest);
            if !updated_manifest.dev_roots.contains(dev_root) {
                updated_manifest.dev_roots.push(dev_root.clone());
            }
        }
    }

    let policy = updated_manifest
        .targets
        .entry(agent_id.clone())
        .or_default();
    policy.allow_local_only.remove(skill);
    policy.allow_local_override.remove(skill);

    if spec.discovery == DiscoveryMode::DedicatedDir {
        let sync_mode = effective_sync_mode(spec, Some(policy));
        match sync_mode {
            SyncMode::Symlink => tx.create_symlink(&src, &hub_skill)?,
            SyncMode::Copy => tx.copy_dir(&hub_skill, &src)?,
        }
        policy.skills.insert(skill.clone());
    }

    let serialized = toml::to_string_pretty(&updated_manifest).map_err(|source| {
        EngineError::ManifestSerialize {
            path: manifest_path.to_path_buf(),
            source,
        }
    })?;
    tx.write_manifest(manifest_path, &serialized)?;
    tx.commit()
}

/// Symlink (or copy, per agent sync mode) a self-developed skill from `manifest.dev_roots`
/// directly into specific coding agents' `skills_dir` WITHOUT mounting into `~/.agents/skills/`.
///
/// Works for both `DedicatedDir` and `NativeHub` agents (any agent with a `skills_dir`).
pub fn link_dev_skill(
    registry: &AgentRegistry,
    manifest_path: &Path,
    manifest: &Manifest,
    journal: &JournalStore,
    skill: &SkillName,
    agents: &[AgentId],
) -> Result<TransactionRecord, EngineError> {
    let dev_path =
        resolve_direct_dev_skill(manifest, registry.hub_dir(), skill).ok_or_else(|| {
            EngineError::SkillNotFound {
                skill: skill.to_string(),
                path: manifest
                    .dev_roots
                    .first()
                    .map(|r| r.join(skill.as_str()))
                    .unwrap_or_else(|| PathBuf::from(skill.as_str())),
            }
        })?;

    // Validate all target agents before mutating anything.
    for agent_id in agents {
        let spec = registry
            .get(agent_id.as_str())
            .ok_or_else(|| EngineError::UnknownAgent(agent_id.to_string()))?;
        if spec.skills_dir.is_none() {
            return Err(EngineError::AgentHasNoSkillsDir(agent_id.to_string()));
        }
    }

    let mut updated_manifest = manifest.clone();
    let mut tx = journal.begin(format!(
        "link dev skill {skill} -> {}",
        agents
            .iter()
            .map(|a| a.as_str())
            .collect::<Vec<_>>()
            .join(",")
    ));

    for agent_id in agents {
        let Some(spec) = registry.get(agent_id.as_str()) else {
            continue;
        };
        let Some(skills_dir) = &spec.skills_dir else {
            continue;
        };
        let policy = updated_manifest
            .targets
            .entry(agent_id.clone())
            .or_default();
        let sync_mode = effective_sync_mode(spec, Some(policy));
        let dest = skills_dir.join(skill.as_str());

        if let Ok(meta) = std::fs::symlink_metadata(&dest) {
            if meta.file_type().is_symlink() {
                tx.remove_symlink(&dest)?;
            } else if meta.is_dir() {
                tx.backup_dir(&dest, agent_id.as_str())?;
            }
        }

        match sync_mode {
            SyncMode::Symlink => tx.create_symlink(&dest, &dev_path)?,
            SyncMode::Copy => tx.copy_dir(&dev_path, &dest)?,
        }

        policy.skills.insert(skill.clone());
        policy.allow_local_override.remove(skill);
        policy.allow_local_only.remove(skill);
    }

    let serialized = toml::to_string_pretty(&updated_manifest).map_err(|source| {
        EngineError::ManifestSerialize {
            path: manifest_path.to_path_buf(),
            source,
        }
    })?;
    tx.write_manifest(manifest_path, &serialized)?;
    tx.commit()
}

/// Remove direct symlinks/copies for a dev skill from specific coding agents without touching
/// the developer's source directory in `dev_roots` or `~/.agents/skills/`.
pub fn unlink_dev_skill(
    registry: &AgentRegistry,
    manifest_path: &Path,
    manifest: &Manifest,
    journal: &JournalStore,
    skill: &SkillName,
    agents: &[AgentId],
) -> Result<Option<TransactionRecord>, EngineError> {
    for agent_id in agents {
        if registry.get(agent_id.as_str()).is_none() {
            return Err(EngineError::UnknownAgent(agent_id.to_string()));
        }
    }

    let mut updated_manifest = manifest.clone();
    let mut tx = journal.begin(format!(
        "unlink dev skill {skill} from {}",
        agents
            .iter()
            .map(|a| a.as_str())
            .collect::<Vec<_>>()
            .join(",")
    ));
    let mut manifest_changed = false;

    for agent_id in agents {
        if let Some(spec) = registry.get(agent_id.as_str())
            && let Some(skills_dir) = &spec.skills_dir
        {
            let dest = skills_dir.join(skill.as_str());
            if let Ok(meta) = std::fs::symlink_metadata(&dest) {
                if meta.file_type().is_symlink() {
                    tx.remove_symlink(&dest)?;
                } else if meta.is_dir() {
                    tx.backup_dir(&dest, agent_id.as_str())?;
                }
            }
        }
        if let Some(policy) = updated_manifest.targets.get_mut(agent_id)
            && policy.skills.remove(skill)
        {
            manifest_changed = true;
        }
    }

    if manifest_changed {
        let serialized = toml::to_string_pretty(&updated_manifest).map_err(|source| {
            EngineError::ManifestSerialize {
                path: manifest_path.to_path_buf(),
                source,
            }
        })?;
        tx.write_manifest(manifest_path, &serialized)?;
    }

    if tx.is_empty() {
        Ok(None)
    } else {
        Ok(Some(tx.commit()?))
    }
}

/// Mount a direct dev skill into `~/.agents/skills/` (Hub) so `HubOnly` agents (like Antigravity)
/// and `NativeHub` agents can read it natively.
///
/// Inside the same reversible transaction:
/// - Creates symlink `<hub_dir>/<skill>` -> `<dev_path>` and records it in `manifest.dev_sources`.
/// - Removes any redundant direct symlinks inside `NativeHub` agents (avoiding `NativeHubShadow`).
/// - Repoints existing `DedicatedDir` symlinks from `<dev_path>` to `<hub_dir>/<skill>`.
pub fn mount_dev_skill_to_hub(
    registry: &AgentRegistry,
    manifest_path: &Path,
    manifest: &Manifest,
    journal: &JournalStore,
    skill: &SkillName,
) -> Result<TransactionRecord, EngineError> {
    let hub_dir = registry.hub_dir();
    let hub_link = hub_dir.join(skill.as_str());

    let dev_path = resolve_direct_dev_skill(manifest, hub_dir, skill)
        .or_else(|| manifest.dev_sources.get(skill).cloned())
        .ok_or_else(|| EngineError::SkillNotFound {
            skill: skill.to_string(),
            path: manifest
                .dev_roots
                .first()
                .map(|r| r.join(skill.as_str()))
                .unwrap_or_else(|| PathBuf::from(skill.as_str())),
        })?;

    let mut updated_manifest = manifest.clone();
    let mut tx = journal.begin(format!("mount dev skill {skill} to hub"));

    // 1. Mount into hub_dir
    match std::fs::symlink_metadata(&hub_link) {
        Err(_) => tx.create_symlink(&hub_link, &dev_path)?,
        Ok(m) if m.file_type().is_symlink() => {
            if !link_matches_expected(&hub_link, &dev_path)? {
                tx.replace_symlink(&hub_link, &dev_path)?;
            }
        }
        Ok(m) if m.is_dir() => {
            tx.backup_dir(&hub_link, "hub")?;
            tx.create_symlink(&hub_link, &dev_path)?;
        }
        Ok(_) => {}
    }

    updated_manifest
        .dev_sources
        .insert(skill.clone(), dev_path.clone());
    if let Some(parent) = dev_path.parent() {
        let parent_buf = parent.to_path_buf();
        if !updated_manifest.dev_roots.contains(&parent_buf) {
            updated_manifest.dev_roots.push(parent_buf);
        }
    }

    // 2. Clean redundant direct links on NativeHub agents & repoint DedicatedDir links to Hub
    for spec in active_agents(registry, &updated_manifest) {
        let Some(skills_dir) = &spec.skills_dir else {
            continue;
        };
        let entry = skills_dir.join(skill.as_str());
        match spec.discovery {
            DiscoveryMode::NativeHub => {
                if let Ok(meta) = std::fs::symlink_metadata(&entry)
                    && meta.file_type().is_symlink()
                {
                    tx.remove_symlink(&entry)?;
                }
                if let Some(policy) = updated_manifest.targets.get_mut(&spec.id) {
                    policy.skills.remove(skill);
                }
            }
            DiscoveryMode::DedicatedDir => {
                if let Ok(meta) = std::fs::symlink_metadata(&entry)
                    && meta.file_type().is_symlink()
                    && !link_matches_expected(&entry, &hub_link)?
                {
                    tx.replace_symlink(&entry, &hub_link)?;
                }
            }
            DiscoveryMode::HubOnly => {}
        }
    }

    let serialized = toml::to_string_pretty(&updated_manifest).map_err(|source| {
        EngineError::ManifestSerialize {
            path: manifest_path.to_path_buf(),
            source,
        }
    })?;
    tx.write_manifest(manifest_path, &serialized)?;
    tx.commit()
}

/// Unmount a dev skill from `~/.agents/skills/` (Hub) back to direct-link mode without deleting
/// the developer's source directory.
///
/// Inside the same reversible transaction:
/// - Removes the Hub symlink `<hub_dir>/<skill>` and removes `skill` from `manifest.dev_sources`.
/// - Ensures the dev skill's parent directory is registered in `manifest.dev_roots`.
/// - Repoints existing `DedicatedDir` symlinks directly to `<dev_path>` so they keep working.
pub fn unmount_dev_skill_from_hub(
    registry: &AgentRegistry,
    manifest_path: &Path,
    manifest: &Manifest,
    journal: &JournalStore,
    skill: &SkillName,
) -> Result<Option<TransactionRecord>, EngineError> {
    let hub_dir = registry.hub_dir();
    let hub_link = hub_dir.join(skill.as_str());

    let Some(dev_path) = crate::skill::resolve_dev_source_path(manifest, hub_dir, skill) else {
        return Err(EngineError::SkillNotFound {
            skill: skill.to_string(),
            path: hub_link,
        });
    };

    let mut updated_manifest = manifest.clone();
    let mut tx = journal.begin(format!("unmount dev skill {skill} from hub"));
    let mut manifest_changed = false;

    // 1. Repoint DedicatedDir symlinks directly to dev_path BEFORE removing hub symlink
    for spec in active_agents(registry, &updated_manifest) {
        if spec.discovery != DiscoveryMode::DedicatedDir {
            continue;
        }
        let Some(skills_dir) = &spec.skills_dir else {
            continue;
        };
        let entry = skills_dir.join(skill.as_str());
        if let Ok(meta) = std::fs::symlink_metadata(&entry)
            && meta.file_type().is_symlink()
            && !link_matches_expected(&entry, &dev_path)?
        {
            tx.replace_symlink(&entry, &dev_path)?;
        }
    }

    // 2. Remove hub symlink (never touch dev_path!)
    if let Ok(meta) = std::fs::symlink_metadata(&hub_link)
        && meta.file_type().is_symlink()
    {
        tx.remove_symlink(&hub_link)?;
    }

    if updated_manifest.dev_sources.remove(skill).is_some() {
        manifest_changed = true;
    }
    if let Some(parent) = dev_path.parent() {
        let parent_buf = parent.to_path_buf();
        if !updated_manifest.dev_roots.contains(&parent_buf) {
            updated_manifest.dev_roots.push(parent_buf);
            manifest_changed = true;
        }
    }

    if manifest_changed {
        let serialized = toml::to_string_pretty(&updated_manifest).map_err(|source| {
            EngineError::ManifestSerialize {
                path: manifest_path.to_path_buf(),
                source,
            }
        })?;
        tx.write_manifest(manifest_path, &serialized)?;
    }

    if tx.is_empty() {
        Ok(None)
    } else {
        Ok(Some(tx.commit()?))
    }
}
