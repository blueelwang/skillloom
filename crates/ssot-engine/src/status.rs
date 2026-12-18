use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use skillloom_agent_registry::{AgentId, AgentRegistry, AgentSpec, DiscoveryMode, SyncMode};

use crate::doctor::{active_agents, dirs_have_same_hash, effective_sync_mode, scan_hub_skills};
use crate::error::EngineError;
use crate::manifest::{Manifest, TargetPolicy};
use crate::skill::{SkillMetadata, SkillName, resolve_dev_source_path, scan_dev_root_skills};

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
    /// True when this dev skill lives in a custom `dev_roots` folder and is linked directly
    /// to individual coding agents (NOT mounted into `~/.agents/skills/`).
    #[serde(default)]
    pub direct_dev: bool,
    /// Source directory path on disk for self-developed skills.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dev_path: Option<PathBuf>,
    pub metadata: SkillMetadata,
    pub cells: BTreeMap<AgentId, CellState>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillMatrix {
    pub agents: Vec<AgentId>,
    pub rows: Vec<SkillMatrixRow>,
}

fn evaluate_skills_dir_cell(
    spec: &AgentSpec,
    policy: &TargetPolicy,
    skill: &SkillName,
    expected_source: &Path,
) -> Result<CellState, EngineError> {
    let Some(sdir) = &spec.skills_dir else {
        return Ok(CellState::Absent);
    };
    let sync_mode = effective_sync_mode(spec, Some(policy));
    let entry = sdir.join(skill.as_str());
    let state = match std::fs::symlink_metadata(&entry) {
        Err(_) => CellState::Absent,
        Ok(m) if m.file_type().is_symlink() => {
            if entry.exists() {
                CellState::Linked
            } else {
                CellState::Broken
            }
        }
        Ok(m) if m.is_dir() => {
            if policy.allow_local_override.contains(skill) {
                CellState::LocalOverride
            } else if sync_mode == SyncMode::Copy && policy.skills.contains(skill) {
                if dirs_have_same_hash(&entry, expected_source)? {
                    CellState::Copied
                } else {
                    CellState::OutOfSync
                }
            } else {
                CellState::DuplicateCopy
            }
        }
        Ok(_) => CellState::Absent,
    };
    Ok(state)
}

/// Build the `Skill × Agent` distribution matrix for CLI tables and Desktop UI.
pub fn build_status_matrix(
    registry: &AgentRegistry,
    manifest: &Manifest,
) -> Result<SkillMatrix, EngineError> {
    let hub_dir = registry.hub_dir();
    let hub_skills = scan_hub_skills(hub_dir)?.skills;
    let dev_scan = scan_dev_root_skills(&manifest.dev_roots)?;
    let agents = active_agents(registry, manifest);
    let agent_ids: Vec<AgentId> = agents.iter().map(|a| a.id.clone()).collect();
    let empty_policy = TargetPolicy::default();

    let mut rows = Vec::with_capacity(hub_skills.len() + dev_scan.skills.len());

    // 1. Hub skills (including Hub-mounted dev_sources).
    for (skill, (hub_path, metadata)) in &hub_skills {
        let dev_path = resolve_dev_source_path(manifest, hub_dir, skill);
        let source = if dev_path.is_some() {
            SkillSource::Dev
        } else {
            SkillSource::Hub
        };

        let mut cells = BTreeMap::new();
        for spec in &agents {
            let policy = manifest.targets.get(&spec.id).unwrap_or(&empty_policy);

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
                        Ok(_) if policy.allow_local_override.contains(skill) => {
                            CellState::LocalOverride
                        }
                        Ok(_) => CellState::Shadow,
                    }
                }
                DiscoveryMode::DedicatedDir => {
                    evaluate_skills_dir_cell(spec, policy, skill, hub_path)?
                }
            };

            cells.insert(spec.id.clone(), state);
        }

        rows.push(SkillMatrixRow {
            skill: skill.clone(),
            source,
            direct_dev: false,
            dev_path,
            metadata: metadata.clone(),
            cells,
        });
    }

    // 2. Direct dev skills discovered in `manifest.dev_roots` (NOT in `~/.agents/skills/`).
    for (skill, (dev_path, _root, metadata)) in dev_scan.skills {
        if hub_skills.contains_key(&skill) {
            continue;
        }
        let mut cells = BTreeMap::new();
        for spec in &agents {
            let policy = manifest.targets.get(&spec.id).unwrap_or(&empty_policy);
            // Direct dev skills are NOT in Hub, so even NativeHub agents only see them
            // if explicitly linked into their own `skills_dir`. HubOnly agents have no skills_dir.
            let state = evaluate_skills_dir_cell(spec, policy, &skill, &dev_path)?;
            cells.insert(spec.id.clone(), state);
        }

        rows.push(SkillMatrixRow {
            skill,
            source: SkillSource::Dev,
            direct_dev: true,
            dev_path: Some(dev_path),
            metadata,
            cells,
        });
    }

    rows.sort_by(|a, b| a.skill.cmp(&b.skill));

    Ok(SkillMatrix {
        agents: agent_ids,
        rows,
    })
}
