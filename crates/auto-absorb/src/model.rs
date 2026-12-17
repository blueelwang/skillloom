use std::path::PathBuf;
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use skillloom_agent_registry::AgentId;
use skillloom_ssot_engine::{DirDiff, SkillMetadata, SkillName};

pub const DEFAULT_DEBOUNCE_MS: u64 = 1500;

/// Policy controlling how the filesystem watcher handles newly detected agent-installed skills.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AbsorbPolicy {
    /// Default: detect & enqueue all candidates for user notification and confirmation.
    #[default]
    SafeNotify,
    /// Automatically absorb `NewSkill` and deduplicate `IdenticalDuplicate`;
    /// ALWAYS pause and enqueue `DriftConflict` for human diff review.
    AutoSafe,
}

/// 3-way classification of an unmanaged real skill folder found inside an agent directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum IntakeClassification {
    NewSkill,
    IdenticalDuplicate,
    DriftConflict { diff: DirDiff },
}

impl IntakeClassification {
    pub fn label(&self) -> &'static str {
        match self {
            Self::NewSkill => "new_skill",
            Self::IdenticalDuplicate => "identical_duplicate",
            Self::DriftConflict { .. } => "drift_conflict",
        }
    }
}

/// A pending intake candidate waiting for user decision or auto-absorption.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntakeCandidate {
    /// Deterministic key: `<agent_id>/<skill_name>`.
    pub id: String,
    pub agent: AgentId,
    pub skill: SkillName,
    pub incoming_path: PathBuf,
    pub incoming_hash: String,
    pub metadata: SkillMetadata,
    pub classification: IntakeClassification,
    pub detected_at: DateTime<Utc>,
}

impl IntakeCandidate {
    pub fn make_id(agent: &AgentId, skill: &SkillName) -> String {
        format!("{agent}/{skill}")
    }
}

/// Explicit resolution decision applied to an `IntakeCandidate`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum AbsorbDecision {
    /// Move a new skill into Hub, link back if DedicatedDir (leave clean if NativeHub),
    /// and optionally enable & link additional agents.
    AbsorbNew {
        #[serde(default)]
        also_link_agents: Vec<AgentId>,
    },
    /// Backup identical duplicate copy and replace with Hub symlink (or remove NativeHub shadow).
    Deduplicate,
    /// Backup existing Hub skill, move incoming drifted copy into Hub, and link/clean source.
    OverwriteHub,
    /// Backup incoming drifted copy and link/clean source back to existing Hub skill.
    KeepHub,
    /// Record in `manifest.targets[agent].allow_local_only` and dismiss from queue.
    KeepLocalOnly,
    /// Record in `manifest.targets[agent].allow_local_override` and dismiss from queue.
    MarkLocalOverride,
}

impl AbsorbDecision {
    pub fn label(&self) -> &'static str {
        match self {
            Self::AbsorbNew { .. } => "absorb_new",
            Self::Deduplicate => "deduplicate",
            Self::OverwriteHub => "overwrite_hub",
            Self::KeepHub => "keep_hub",
            Self::KeepLocalOnly => "keep_local_only",
            Self::MarkLocalOverride => "mark_local_override",
        }
    }
}

/// Result returned after resolving an intake candidate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolveResult {
    pub candidate_id: String,
    pub decision: AbsorbDecision,
    pub tx_id: Option<String>,
}

/// Configuration for `AbsorbService::start_watcher`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WatchConfig {
    pub policy: AbsorbPolicy,
    pub debounce: Duration,
}

impl Default for WatchConfig {
    fn default() -> Self {
        Self {
            policy: AbsorbPolicy::SafeNotify,
            debounce: Duration::from_millis(DEFAULT_DEBOUNCE_MS),
        }
    }
}

/// Events emitted by the background filesystem watcher to CLI or Desktop App.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum WatchEvent {
    CandidateDetected {
        candidate: IntakeCandidate,
    },
    AutoAbsorbed {
        candidate: IntakeCandidate,
        tx_id: Option<String>,
    },
    CandidateCleared {
        id: String,
    },
    /// Fired when an existing Hub (or mounted dev_source) skill is modified in place
    /// (e.g., an agent writes through a symlink into `~/.agents/skills/<skill>`).
    HubUpdated {
        skill: SkillName,
        new_hash: String,
        synced_copy_agents: Vec<AgentId>,
        tx_id: Option<String>,
    },
    WatchError {
        message: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watch_config_defaults_to_safe_notify_and_1500ms() {
        let cfg = WatchConfig::default();
        assert_eq!(cfg.policy, AbsorbPolicy::SafeNotify);
        assert_eq!(cfg.debounce, Duration::from_millis(1500));
    }

    #[test]
    fn watch_event_and_decision_round_trip_through_json() {
        let candidate = IntakeCandidate {
            id: "claude/my-skill".to_string(),
            agent: AgentId::new("claude").unwrap_or_else(|e| panic!("{e}")),
            skill: SkillName::new("my-skill").unwrap_or_else(|e| panic!("{e}")),
            incoming_path: PathBuf::from("/mock/.claude/skills/my-skill"),
            incoming_hash: "abc123".to_string(),
            metadata: SkillMetadata {
                name: Some("my-skill".to_string()),
                description: Some("Demo".to_string()),
                has_skill_md: true,
            },
            classification: IntakeClassification::NewSkill,
            detected_at: Utc::now(),
        };
        let ev = WatchEvent::CandidateDetected { candidate };
        let json = serde_json::to_string(&ev).unwrap_or_else(|e| panic!("{e}"));
        let decoded: WatchEvent = serde_json::from_str(&json).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(decoded, ev);

        let dec = AbsorbDecision::AbsorbNew {
            also_link_agents: vec![AgentId::new("codebuddy").unwrap_or_else(|e| panic!("{e}"))],
        };
        let djson = serde_json::to_string(&dec).unwrap_or_else(|e| panic!("{e}"));
        let ddec: AbsorbDecision = serde_json::from_str(&djson).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(ddec, dec);
    }
}
