use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use skillloom_agent_registry::{AgentId, AgentRegistry, DiscoveryMode, SyncMode};

use crate::doctor::{active_agents, dirs_have_same_hash, effective_sync_mode, scan_hub_skills};
use crate::error::EngineError;
use crate::manifest::{Manifest, TargetPolicy};
use crate::skill::{SkillMetadata, SkillName, resolve_dev_source_path};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillSource {
    Dev,
    Hub,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CellState {
    Native,
    Linked,
    Copied,
    OutOfSync,
    Shadow,
    DuplicateCopy,
    LocalOverride,
    Broken,
    Absent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillMatrixRow {
    pub skill: SkillName,
    pub source: SkillSource,
    pub metadata: SkillMetadata,
    pub cells: BTreeMap<AgentId, CellState>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillMatrix {
    pub agents: Vec<AgentId>,
    pub rows: Vec<SkillMatrixRow>,
}

/// Build the `Skill × Agent` distribution matrix for CLI tables and Desktop UI.
pub fn build_status_matrix(
    registry: &AgentRegistry,
    manifest: &Manifest,
) -> Result<SkillMatrix, EngineError> {
    let hub_dir = registry.hub_dir();
    let hub_skills = scan_hub_skills(hub_dir)?.skills;
    let agents = active_agents(registry, manifest);
    let agent_ids: Vec<AgentId> = agents.iter().map(|a| a.id.clone()).collect();
    let empty_policy = TargetPolicy::default();

    let mut rows = Vec::with_capacity(hub_skills.len());

    for (skill, (hub_path, metadata)) in hub_skills {
        let source = if resolve_dev_source_path(manifest, hub_dir, &skill).is_some() {
            SkillSource::Dev
        } else {
            SkillSource::Hub
        };

        let mut cells = BTreeMap::new();
        for spec in &agents {
            let policy = manifest.targets.get(&spec.id).unwrap_or(&empty_policy);
            let sync_mode = effective_sync_mode(spec, Some(policy));

            let state = match spec.discovery {
                DiscoveryMode::HubOnly => CellState::Native,
                DiscoveryMode::NativeHub => {
                    let Some(sdir) = &spec.skills_dir else {
                        cells.insert(spec.id.clone(), CellState::Native);
                        continue;
                    };
                    let entry = sdir.join(skill.as_str());
                    match std::fs::symlink_metadata(&entry) {
                        Err(_) => CellState::Native,
                        Ok(m) if m.file_type().is_symlink() && !entry.exists() => CellState::Broken,
                        Ok(_) if policy.allow_local_override.contains(&skill) => {
                            CellState::LocalOverride
                        }
                        Ok(_) => CellState::Shadow,
                    }
                }
                DiscoveryMode::DedicatedDir => {
                    let Some(sdir) = &spec.skills_dir else {
                        cells.insert(spec.id.clone(), CellState::Absent);
                        continue;
                    };
                    let entry = sdir.join(skill.as_str());
                    match std::fs::symlink_metadata(&entry) {
                        Err(_) => CellState::Absent,
                        Ok(m) if m.file_type().is_symlink() => {
                            if entry.exists() {
                                CellState::Linked
                            } else {
                                CellState::Broken
                            }
                        }
                        Ok(m) if m.is_dir() => {
                            if policy.allow_local_override.contains(&skill) {
                                CellState::LocalOverride
                            } else if sync_mode == SyncMode::Copy && policy.skills.contains(&skill)
                            {
                                if dirs_have_same_hash(&entry, &hub_path)? {
                                    CellState::Copied
                                } else {
                                    CellState::OutOfSync
                                }
                            } else {
                                CellState::DuplicateCopy
                            }
                        }
                        Ok(_) => CellState::Absent,
                    }
                }
            };

            cells.insert(spec.id.clone(), state);
        }

        rows.push(SkillMatrixRow {
            skill,
            source,
            metadata,
            cells,
        });
    }

    Ok(SkillMatrix {
        agents: agent_ids,
        rows,
    })
}
