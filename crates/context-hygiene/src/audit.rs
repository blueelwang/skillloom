use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use skillloom_agent_registry::{AgentId, AgentRegistry, DiscoveryMode};
use skillloom_package_lifecycle::PackageManager;
use skillloom_ssot_engine::{SkillName, resolve_dev_source_path, scan_dev_root_skills};

use crate::error::HygieneError;
use crate::tokens::estimate_skill_tokens;
use crate::usage::{SkillUsageSummary, collect_agent_usage};

pub const DEFAULT_STALE_DAYS: u64 = 30;
pub const DEFAULT_HEAVY_TOKENS: u64 = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditOptions {
    pub stale_days: u64,
    pub heavy_token_threshold: u64,
}

impl Default for AuditOptions {
    fn default() -> Self {
        Self {
            stale_days: DEFAULT_STALE_DAYS,
            heavy_token_threshold: DEFAULT_HEAVY_TOKENS,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillHygieneEntry {
    pub skill: SkillName,
    pub is_dev_source: bool,
    #[serde(default)]
    pub direct_dev: bool,
    pub startup_tokens: u64,
    pub full_tokens: u64,
    pub is_heavy: bool,
    pub usage: SkillUsageSummary,
    pub last_activity_at: Option<DateTime<Utc>>,
    pub inactive_days: u64,
    pub is_stale: bool,
    pub active_agents: Vec<AgentId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentTokenBudget {
    pub agent: AgentId,
    pub loaded_skill_count: usize,
    pub total_startup_tokens: u64,
    pub stale_skill_count: usize,
    pub reclaimable_tokens: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HygieneAuditReport {
    pub options: AuditOptions,
    pub total_hub_skills: usize,
    pub stale_skill_count: usize,
    pub heavy_skill_count: usize,
    pub agent_budgets: Vec<AgentTokenBudget>,
    pub skills: Vec<SkillHygieneEntry>,
}

/// Run read-only prompt token budget and stale skill audit across Hub and all installed agents.
pub fn run_audit(
    pm: &PackageManager,
    opts: AuditOptions,
) -> Result<HygieneAuditReport, HygieneError> {
    let engine = pm.engine();
    let registry = engine.registry();
    let manifest = engine.load_manifest()?;
    let lockfile = pm.load_lockfile()?;
    let usage_map = collect_agent_usage(registry);
    let hub_dir = registry.hub_dir();
    let now = Utc::now();

    let installed_agents = registry.detect_installed();
    let mut budgets: BTreeMap<AgentId, AgentTokenBudget> = installed_agents
        .iter()
        .map(|d| {
            (
                d.spec.id.clone(),
                AgentTokenBudget {
                    agent: d.spec.id.clone(),
                    loaded_skill_count: 0,
                    total_startup_tokens: 0,
                    stale_skill_count: 0,
                    reclaimable_tokens: 0,
                },
            )
        })
        .collect();

    // 1. Scan all valid Hub skills
    let mut hub_skills: BTreeSet<SkillName> = BTreeSet::new();
    let mut skill_entries: Vec<SkillHygieneEntry> = Vec::new();

    if hub_dir.exists() {
        for entry_res in
            std::fs::read_dir(hub_dir).map_err(|source| HygieneError::io(hub_dir, source))?
        {
            let entry = entry_res.map_err(|source| HygieneError::io(hub_dir, source))?;
            let fname = entry.file_name().to_string_lossy().to_string();
            let Ok(skill) = SkillName::new(fname) else {
                continue;
            };
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            hub_skills.insert(skill.clone());

            let (startup_tokens, full_tokens) = estimate_skill_tokens(&path, skill.as_str());
            let is_heavy = startup_tokens >= opts.heavy_token_threshold;
            let is_dev_source = resolve_dev_source_path(&manifest, hub_dir, &skill).is_some();

            let usage = usage_map.get(&skill).cloned().unwrap_or_default();
            let mtime = skill_md_mtime(&path);
            let installed_at = lockfile.skills.get(&skill).map(|l| l.installed_at);
            let last_activity_at = usage.last_used_at.or(mtime).or(installed_at);

            let inactive_days = last_activity_at
                .map(|ts| {
                    let delta = now.signed_duration_since(ts);
                    if delta.num_days() < 0 {
                        0
                    } else {
                        delta.num_days() as u64
                    }
                })
                .unwrap_or(0);
            let is_stale = inactive_days >= opts.stale_days;

            // Determine which installed agents currently load this Hub skill
            let mut active_agents = Vec::new();
            for detected in &installed_agents {
                let spec = &detected.spec;
                let visible = match spec.discovery {
                    DiscoveryMode::HubOnly | DiscoveryMode::NativeHub => true,
                    DiscoveryMode::DedicatedDir => spec
                        .skills_dir
                        .as_ref()
                        .is_some_and(|d| d.join(skill.as_str()).exists()),
                };
                if visible {
                    active_agents.push(spec.id.clone());
                    if let Some(b) = budgets.get_mut(&spec.id) {
                        b.loaded_skill_count += 1;
                        b.total_startup_tokens += startup_tokens;
                        if is_stale {
                            b.stale_skill_count += 1;
                            b.reclaimable_tokens += startup_tokens;
                        }
                    }
                }
            }

            skill_entries.push(SkillHygieneEntry {
                skill,
                is_dev_source,
                direct_dev: false,
                startup_tokens,
                full_tokens,
                is_heavy,
                usage,
                last_activity_at,
                inactive_days,
                is_stale,
                active_agents,
            });
        }
    }

    // 1b. Scan direct dev skills in `manifest.dev_roots` (not in Hub)
    let mut counted_skills = hub_skills;
    if let Ok(dev_scan) = scan_dev_root_skills(&manifest.dev_roots) {
        for (skill, (path, _, _)) in dev_scan.skills {
            if counted_skills.contains(&skill) {
                continue;
            }
            counted_skills.insert(skill.clone());

            let (startup_tokens, full_tokens) = estimate_skill_tokens(&path, skill.as_str());
            let is_heavy = startup_tokens >= opts.heavy_token_threshold;
            let usage = usage_map.get(&skill).cloned().unwrap_or_default();
            let mtime = skill_md_mtime(&path);
            let last_activity_at = usage.last_used_at.or(mtime);

            let inactive_days = last_activity_at
                .map(|ts| {
                    let delta = now.signed_duration_since(ts);
                    if delta.num_days() < 0 {
                        0
                    } else {
                        delta.num_days() as u64
                    }
                })
                .unwrap_or(0);
            let is_stale = inactive_days >= opts.stale_days;

            let mut active_agents = Vec::new();
            for detected in &installed_agents {
                let spec = &detected.spec;
                let visible = spec
                    .skills_dir
                    .as_ref()
                    .is_some_and(|d| d.join(skill.as_str()).exists());
                if visible {
                    active_agents.push(spec.id.clone());
                    if let Some(b) = budgets.get_mut(&spec.id) {
                        b.loaded_skill_count += 1;
                        b.total_startup_tokens += startup_tokens;
                        if is_stale {
                            b.stale_skill_count += 1;
                            b.reclaimable_tokens += startup_tokens;
                        }
                    }
                }
            }

            skill_entries.push(SkillHygieneEntry {
                skill,
                is_dev_source: true,
                direct_dev: true,
                startup_tokens,
                full_tokens,
                is_heavy,
                usage,
                last_activity_at,
                inactive_days,
                is_stale,
                active_agents,
            });
        }
    }

    // 2. Also include agent-exclusive local skills in each agent's budget count
    for detected in &installed_agents {
        let spec = &detected.spec;
        let Some(skills_dir) = &spec.skills_dir else {
            continue;
        };
        if !skills_dir.exists() {
            continue;
        }
        let Ok(rd) = std::fs::read_dir(skills_dir) else {
            continue;
        };
        for entry_res in rd.flatten() {
            let fname = entry_res.file_name().to_string_lossy().to_string();
            if AgentRegistry::is_ignored(spec, &fname) {
                continue;
            }
            let Ok(skill) = SkillName::new(fname) else {
                continue;
            };
            if counted_skills.contains(&skill) {
                continue; // Already counted via Hub or direct-dev pass
            }
            let path = entry_res.path();
            if !path.is_dir() {
                continue;
            }
            let (startup_tokens, _) = estimate_skill_tokens(&path, skill.as_str());
            if let Some(b) = budgets.get_mut(&spec.id) {
                b.loaded_skill_count += 1;
                b.total_startup_tokens += startup_tokens;
            }
        }
    }

    // Sort skills by startup_tokens descending, then skill name ascending
    skill_entries.sort_by(|a, b| {
        b.startup_tokens
            .cmp(&a.startup_tokens)
            .then_with(|| a.skill.cmp(&b.skill))
    });

    let mut agent_budgets: Vec<AgentTokenBudget> = budgets.into_values().collect();
    agent_budgets.sort_by(|a, b| {
        b.total_startup_tokens
            .cmp(&a.total_startup_tokens)
            .then_with(|| a.agent.cmp(&b.agent))
    });

    let stale_skill_count = skill_entries.iter().filter(|s| s.is_stale).count();
    let heavy_skill_count = skill_entries.iter().filter(|s| s.is_heavy).count();

    Ok(HygieneAuditReport {
        options: opts,
        total_hub_skills: skill_entries.len(),
        stale_skill_count,
        heavy_skill_count,
        agent_budgets,
        skills: skill_entries,
    })
}

fn skill_md_mtime(skill_dir: &Path) -> Option<DateTime<Utc>> {
    let target = skill_dir.join("SKILL.md");
    let meta = std::fs::metadata(&target)
        .or_else(|_| std::fs::metadata(skill_dir))
        .ok()?;
    let modified = meta.modified().ok()?;
    Some(DateTime::<Utc>::from(modified))
}
