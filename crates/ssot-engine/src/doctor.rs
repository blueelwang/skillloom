use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use skillloom_agent_registry::{AgentId, AgentRegistry, AgentSpec, DiscoveryMode, SyncMode};

use crate::error::EngineError;
use crate::hash::hash_dir;
use crate::manifest::{Manifest, TargetPolicy};
use crate::skill::{SkillMetadata, SkillName, read_skill_metadata, scan_dev_root_skills};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DiagnosticKind {
    MissingDevRoot {
        path: PathBuf,
    },
    MissingDevSource {
        skill: SkillName,
        expected: PathBuf,
    },
    UnmountedDevSource {
        skill: SkillName,
        source: PathBuf,
    },
    WrongHubMount {
        skill: SkillName,
        actual: PathBuf,
        expected: PathBuf,
    },
    BrokenSymlink {
        agent: Option<AgentId>,
        skill: SkillName,
        path: PathBuf,
        target: PathBuf,
    },
    MissingDeclaredLink {
        agent: AgentId,
        skill: SkillName,
        path: PathBuf,
    },
    WrongSymlinkTarget {
        agent: AgentId,
        skill: SkillName,
        path: PathBuf,
        actual: PathBuf,
        expected: PathBuf,
    },
    DuplicateCopy {
        agent: AgentId,
        skill: SkillName,
        path: PathBuf,
        same_content: bool,
    },
    NativeHubShadow {
        agent: AgentId,
        skill: SkillName,
        path: PathBuf,
        is_symlink: bool,
        same_content: bool,
    },
    CopyOutOfSync {
        agent: AgentId,
        skill: SkillName,
        path: PathBuf,
    },
    UntrackedLocalSkill {
        agent: AgentId,
        skill: SkillName,
        path: PathBuf,
    },
    MissingSkillMd {
        skill: SkillName,
        path: PathBuf,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub severity: Severity,
    pub detail: DiagnosticKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoctorReport {
    pub hub_dir: PathBuf,
    pub hub_skill_count: usize,
    pub diagnostics: Vec<Diagnostic>,
    pub error_count: usize,
    pub warning_count: usize,
    pub info_count: usize,
}

impl DoctorReport {
    pub fn is_healthy(&self) -> bool {
        self.error_count == 0
    }
}

/// Normalize a path lexically (resolving `.` and `..` without following symlinks).
pub(crate) fn normalize_lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(comp.as_os_str());
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Resolve a symlink one hop (relative to the symlink's parent directory) without following chained symlinks.
pub(crate) fn resolve_one_hop(link: &Path) -> Result<PathBuf, EngineError> {
    let raw = std::fs::read_link(link).map_err(|source| EngineError::io(link, source))?;
    if raw.is_absolute() {
        Ok(normalize_lexical(&raw))
    } else if let Some(parent) = link.parent() {
        Ok(normalize_lexical(&parent.join(raw)))
    } else {
        Ok(normalize_lexical(&raw))
    }
}

/// Check whether `link`'s immediate target equals `expected` (handles both absolute and valid relative links).
pub(crate) fn link_matches_expected(link: &Path, expected: &Path) -> Result<bool, EngineError> {
    let one_hop = resolve_one_hop(link)?;
    Ok(one_hop == normalize_lexical(expected))
}

pub(crate) struct HubScanResult {
    pub skills: BTreeMap<SkillName, (PathBuf, SkillMetadata)>,
    pub diagnostics: Vec<Diagnostic>,
}

/// Collect all valid skill directories (or valid symlinks) currently present in `hub_dir`.
pub(crate) fn scan_hub_skills(hub_dir: &Path) -> Result<HubScanResult, EngineError> {
    let mut skills = BTreeMap::new();
    let mut diagnostics = Vec::new();

    if !hub_dir.exists() {
        return Ok(HubScanResult {
            skills,
            diagnostics,
        });
    }

    for entry_res in
        std::fs::read_dir(hub_dir).map_err(|source| EngineError::io(hub_dir, source))?
    {
        let entry = entry_res.map_err(|source| EngineError::io(hub_dir, source))?;
        let fname = entry.file_name().to_string_lossy().to_string();
        let Ok(skill_name) = SkillName::new(fname) else {
            continue;
        };
        let path = entry.path();
        let meta =
            std::fs::symlink_metadata(&path).map_err(|source| EngineError::io(&path, source))?;
        if meta.file_type().is_symlink() {
            if !path.exists() {
                let target = std::fs::read_link(&path).unwrap_or_default();
                diagnostics.push(Diagnostic {
                    severity: Severity::Error,
                    detail: DiagnosticKind::BrokenSymlink {
                        agent: None,
                        skill: skill_name,
                        path,
                        target,
                    },
                });
                continue;
            }
            if !path.is_dir() {
                continue;
            }
        } else if !meta.is_dir() {
            continue;
        }

        let skill_meta = read_skill_metadata(&path);
        if !skill_meta.has_skill_md {
            diagnostics.push(Diagnostic {
                severity: Severity::Warning,
                detail: DiagnosticKind::MissingSkillMd {
                    skill: skill_name.clone(),
                    path: path.clone(),
                },
            });
        }
        skills.insert(skill_name, (path, skill_meta));
    }

    Ok(HubScanResult {
        skills,
        diagnostics,
    })
}

/// Collect active agents: union of filesystem-detected installed agents and manifest-configured agents.
pub(crate) fn active_agents<'a>(
    registry: &'a AgentRegistry,
    manifest: &Manifest,
) -> Vec<&'a AgentSpec> {
    let mut ids: BTreeSet<AgentId> = registry
        .detect_installed()
        .into_iter()
        .map(|d| d.spec.id)
        .collect();
    ids.extend(manifest.targets.keys().cloned());

    ids.into_iter()
        .filter_map(|id| registry.get(id.as_str()))
        .collect()
}

pub(crate) fn effective_sync_mode(spec: &AgentSpec, policy: Option<&TargetPolicy>) -> SyncMode {
    policy
        .and_then(|p| p.sync_mode_override)
        .unwrap_or(spec.sync_mode)
}

/// Run a comprehensive read-only diagnostic audit across dev sources, hub, and active agents.
pub fn run_doctor(
    registry: &AgentRegistry,
    manifest: &Manifest,
) -> Result<DoctorReport, EngineError> {
    let hub_dir = registry.hub_dir();
    let hub_scan = scan_hub_skills(hub_dir)?;
    let hub_skills = hub_scan.skills;
    let mut diagnostics = hub_scan.diagnostics;

    // 1. Audit declared dev_sources and their mounts in hub_dir.
    let dev_scan = scan_dev_root_skills(&manifest.dev_roots)?;
    for missing_root in dev_scan.missing_roots {
        diagnostics.push(Diagnostic {
            severity: Severity::Warning,
            detail: DiagnosticKind::MissingDevRoot { path: missing_root },
        });
    }
    let direct_dev_skills: BTreeMap<SkillName, PathBuf> = dev_scan
        .skills
        .into_iter()
        .filter(|(k, _)| !hub_skills.contains_key(k))
        .map(|(k, (path, _, _))| (k, path))
        .collect();

    for (skill, src_path) in &manifest.dev_sources {
        if !src_path.exists() {
            diagnostics.push(Diagnostic {
                severity: Severity::Error,
                detail: DiagnosticKind::MissingDevSource {
                    skill: skill.clone(),
                    expected: src_path.clone(),
                },
            });
            continue;
        }
        let meta = read_skill_metadata(src_path);
        if !meta.has_skill_md {
            diagnostics.push(Diagnostic {
                severity: Severity::Warning,
                detail: DiagnosticKind::MissingSkillMd {
                    skill: skill.clone(),
                    path: src_path.clone(),
                },
            });
        }

        let hub_entry = hub_dir.join(skill.as_str());
        match std::fs::symlink_metadata(&hub_entry) {
            Err(_) => {
                diagnostics.push(Diagnostic {
                    severity: Severity::Error,
                    detail: DiagnosticKind::UnmountedDevSource {
                        skill: skill.clone(),
                        source: src_path.clone(),
                    },
                });
            }
            Ok(m) if m.file_type().is_symlink() => {
                if !link_matches_expected(&hub_entry, src_path)? {
                    let actual = resolve_one_hop(&hub_entry)?;
                    diagnostics.push(Diagnostic {
                        severity: Severity::Error,
                        detail: DiagnosticKind::WrongHubMount {
                            skill: skill.clone(),
                            actual,
                            expected: src_path.clone(),
                        },
                    });
                }
            }
            Ok(_) => {
                diagnostics.push(Diagnostic {
                    severity: Severity::Error,
                    detail: DiagnosticKind::WrongHubMount {
                        skill: skill.clone(),
                        actual: hub_entry,
                        expected: src_path.clone(),
                    },
                });
            }
        }
    }

    // 2. Audit every active agent.
    let empty_policy = TargetPolicy::default();
    for spec in active_agents(registry, manifest) {
        let Some(skills_dir) = &spec.skills_dir else {
            continue; // HubOnly agent
        };
        let policy = manifest.targets.get(&spec.id).unwrap_or(&empty_policy);
        let sync_mode = effective_sync_mode(spec, Some(policy));

        // 2a. Check declared skills on DedicatedDir agents (Hub + direct dev)
        // and NativeHub agents (direct dev skills only).
        let mut reported_duplicates: BTreeSet<SkillName> = BTreeSet::new();
        for skill in &policy.skills {
            let expected_source = if let Some((hub_path, _)) = hub_skills.get(skill) {
                if spec.discovery == DiscoveryMode::DedicatedDir {
                    hub_path
                } else {
                    continue;
                }
            } else if let Some(dev_path) = direct_dev_skills.get(skill) {
                dev_path
            } else {
                continue;
            };

            let entry_path = skills_dir.join(skill.as_str());
            let Ok(meta) = std::fs::symlink_metadata(&entry_path) else {
                diagnostics.push(Diagnostic {
                    severity: Severity::Error,
                    detail: DiagnosticKind::MissingDeclaredLink {
                        agent: spec.id.clone(),
                        skill: skill.clone(),
                        path: entry_path,
                    },
                });
                continue;
            };

            match sync_mode {
                SyncMode::Symlink => {
                    if meta.file_type().is_symlink() {
                        if !entry_path.exists() {
                            // Broken symlink will be reported in 2b scan.
                            continue;
                        }
                        if !link_matches_expected(&entry_path, expected_source)? {
                            let actual = resolve_one_hop(&entry_path)?;
                            diagnostics.push(Diagnostic {
                                severity: Severity::Warning,
                                detail: DiagnosticKind::WrongSymlinkTarget {
                                    agent: spec.id.clone(),
                                    skill: skill.clone(),
                                    path: entry_path,
                                    actual,
                                    expected: expected_source.clone(),
                                },
                            });
                        }
                    } else if meta.is_dir() && !policy.allow_local_override.contains(skill) {
                        let same = dirs_have_same_hash(&entry_path, expected_source)?;
                        reported_duplicates.insert(skill.clone());
                        diagnostics.push(Diagnostic {
                            severity: Severity::Error,
                            detail: DiagnosticKind::DuplicateCopy {
                                agent: spec.id.clone(),
                                skill: skill.clone(),
                                path: entry_path,
                                same_content: same,
                            },
                        });
                    }
                }
                SyncMode::Copy => {
                    if meta.file_type().is_symlink() {
                        let actual = resolve_one_hop(&entry_path)?;
                        diagnostics.push(Diagnostic {
                            severity: Severity::Warning,
                            detail: DiagnosticKind::WrongSymlinkTarget {
                                agent: spec.id.clone(),
                                skill: skill.clone(),
                                path: entry_path,
                                actual,
                                expected: expected_source.clone(),
                            },
                        });
                    } else if meta.is_dir() && !policy.allow_local_override.contains(skill) {
                        let same = dirs_have_same_hash(&entry_path, expected_source)?;
                        if !same {
                            diagnostics.push(Diagnostic {
                                severity: Severity::Warning,
                                detail: DiagnosticKind::CopyOutOfSync {
                                    agent: spec.id.clone(),
                                    skill: skill.clone(),
                                    path: entry_path,
                                },
                            });
                        }
                    }
                }
            }
        }

        // 2b. Scan every actual entry inside agent's skills_dir.
        if !skills_dir.exists() {
            continue;
        }
        for entry_res in
            std::fs::read_dir(skills_dir).map_err(|source| EngineError::io(skills_dir, source))?
        {
            let entry = entry_res.map_err(|source| EngineError::io(skills_dir, source))?;
            let fname = entry.file_name().to_string_lossy().to_string();
            if AgentRegistry::is_ignored(spec, &fname) {
                continue;
            }
            let Ok(skill) = SkillName::new(fname) else {
                continue;
            };
            let path = entry.path();
            let meta = std::fs::symlink_metadata(&path)
                .map_err(|source| EngineError::io(&path, source))?;

            if meta.file_type().is_symlink() {
                if !path.exists() {
                    let target = std::fs::read_link(&path).unwrap_or_default();
                    diagnostics.push(Diagnostic {
                        severity: Severity::Error,
                        detail: DiagnosticKind::BrokenSymlink {
                            agent: Some(spec.id.clone()),
                            skill,
                            path,
                            target,
                        },
                    });
                    continue;
                }
                if spec.discovery == DiscoveryMode::NativeHub && hub_skills.contains_key(&skill) {
                    let same = match hub_skills.get(&skill) {
                        Some((hp, _)) => dirs_have_same_hash(&path, hp)?,
                        None => false,
                    };
                    diagnostics.push(Diagnostic {
                        severity: Severity::Warning,
                        detail: DiagnosticKind::NativeHubShadow {
                            agent: spec.id.clone(),
                            skill,
                            path,
                            is_symlink: true,
                            same_content: same,
                        },
                    });
                }
                continue;
            }

            if !meta.is_dir() {
                continue;
            }

            // Real directory inside agent's skills_dir.
            if let Some((hub_path, _)) = hub_skills.get(&skill) {
                if policy.allow_local_override.contains(&skill) {
                    continue;
                }
                if spec.discovery == DiscoveryMode::NativeHub {
                    let same = dirs_have_same_hash(&path, hub_path)?;
                    diagnostics.push(Diagnostic {
                        severity: Severity::Error,
                        detail: DiagnosticKind::NativeHubShadow {
                            agent: spec.id.clone(),
                            skill,
                            path,
                            is_symlink: false,
                            same_content: same,
                        },
                    });
                } else if sync_mode == SyncMode::Copy && policy.skills.contains(&skill) {
                    // Already checked in 2a for CopyOutOfSync.
                } else if !reported_duplicates.contains(&skill) {
                    let same = dirs_have_same_hash(&path, hub_path)?;
                    diagnostics.push(Diagnostic {
                        severity: Severity::Error,
                        detail: DiagnosticKind::DuplicateCopy {
                            agent: spec.id.clone(),
                            skill,
                            path,
                            same_content: same,
                        },
                    });
                }
            } else if let Some(dev_path) = direct_dev_skills.get(&skill) {
                if policy.allow_local_override.contains(&skill) {
                    continue;
                }
                if sync_mode == SyncMode::Copy && policy.skills.contains(&skill) {
                    // Already checked in 2a for CopyOutOfSync.
                } else if !reported_duplicates.contains(&skill) {
                    let same = dirs_have_same_hash(&path, dev_path)?;
                    diagnostics.push(Diagnostic {
                        severity: Severity::Error,
                        detail: DiagnosticKind::DuplicateCopy {
                            agent: spec.id.clone(),
                            skill,
                            path,
                            same_content: same,
                        },
                    });
                }
            } else if !policy.allow_local_only.contains(&skill) {
                diagnostics.push(Diagnostic {
                    severity: Severity::Warning,
                    detail: DiagnosticKind::UntrackedLocalSkill {
                        agent: spec.id.clone(),
                        skill,
                        path,
                    },
                });
            }
        }
    }

    let error_count = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .count();
    let warning_count = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Warning)
        .count();
    let info_count = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Info)
        .count();

    Ok(DoctorReport {
        hub_dir: hub_dir.to_path_buf(),
        hub_skill_count: hub_skills.len(),
        diagnostics,
        error_count,
        warning_count,
        info_count,
    })
}

pub(crate) fn dirs_have_same_hash(a: &Path, b: &Path) -> Result<bool, EngineError> {
    Ok(hash_dir(a)? == hash_dir(b)?)
}
