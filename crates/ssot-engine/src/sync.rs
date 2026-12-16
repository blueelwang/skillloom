use std::collections::BTreeSet;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use skillloom_agent_registry::{AgentId, AgentRegistry, DiscoveryMode, SyncMode};

use crate::doctor::{
    active_agents, dirs_have_same_hash, effective_sync_mode, link_matches_expected,
    resolve_one_hop, scan_hub_skills,
};
use crate::error::EngineError;
use crate::journal::{JournalStore, TransactionRecord};
use crate::manifest::{Manifest, TargetPolicy};
use crate::skill::SkillName;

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

    // 2. Sync each active agent.
    let empty_policy = TargetPolicy::default();
    for spec in active_agents(registry, manifest) {
        let Some(skills_dir) = &spec.skills_dir else {
            continue; // HubOnly
        };
        let policy = manifest.targets.get(&spec.id).unwrap_or(&empty_policy);
        let sync_mode = effective_sync_mode(spec, Some(policy));

        if spec.discovery == DiscoveryMode::DedicatedDir {
            for skill in &policy.skills {
                if !expected_hub_skills.contains(skill) {
                    warnings.push(format!(
                        "[{}] declared skill '{skill}' not found in hub",
                        spec.id
                    ));
                    continue;
                }
                if policy.allow_local_override.contains(skill) {
                    continue;
                }
                let hub_skill = hub_dir.join(skill.as_str());
                let dest = skills_dir.join(skill.as_str());

                match sync_mode {
                    SyncMode::Symlink => match std::fs::symlink_metadata(&dest) {
                        Err(_) => actions.push(SyncAction::CreateLink {
                            agent: spec.id.clone(),
                            skill: skill.clone(),
                            link: dest,
                            target: hub_skill,
                        }),
                        Ok(m) if m.file_type().is_symlink() => {
                            if !link_matches_expected(&dest, &hub_skill)? {
                                let old_target = resolve_one_hop(&dest)?;
                                actions.push(SyncAction::RelinkAgent {
                                    agent: spec.id.clone(),
                                    skill: skill.clone(),
                                    link: dest,
                                    old_target,
                                    new_target: hub_skill,
                                });
                            }
                        }
                        Ok(m) if m.is_dir() => {
                            if opts.replace_copies {
                                actions.push(SyncAction::ReplaceCopyWithLink {
                                    agent: spec.id.clone(),
                                    skill: skill.clone(),
                                    path: dest,
                                    target: hub_skill,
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
                    SyncMode::Copy => {
                        let source_for_hash = manifest
                            .dev_sources
                            .get(skill)
                            .cloned()
                            .unwrap_or_else(|| hub_skill.clone());
                        match std::fs::symlink_metadata(&dest) {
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
                        }
                    }
                }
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
