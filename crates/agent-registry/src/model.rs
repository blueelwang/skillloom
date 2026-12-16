use std::fmt;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::RegistryError;

/// Validated lowercase kebab-case identifier for an AI agent (e.g. `claude`, `deepseek-harness`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct AgentId(String);

impl AgentId {
    /// Validate and construct a new `AgentId`.
    pub fn new(raw: impl Into<String>) -> Result<Self, RegistryError> {
        let s = raw.into();
        let bytes = s.as_bytes();
        let valid_first = bytes
            .first()
            .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
        let valid_rest = bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-');
        let no_trailing_dash = !s.ends_with('-');
        let no_double_dash = !s.contains("--");

        if !valid_first || !valid_rest || !no_trailing_dash || !no_double_dash {
            return Err(RegistryError::InvalidAgentId(s));
        }
        Ok(Self(s))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for AgentId {
    type Error = RegistryError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<AgentId> for String {
    fn from(value: AgentId) -> Self {
        value.0
    }
}

impl fmt::Display for AgentId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for AgentId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// How an agent discovers global skills on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiscoveryMode {
    /// Agent natively scans the unified hub (`~/.agents/skills`) in addition to its own `skills_dir`.
    /// Entries inside `skills_dir` shadow the hub.
    NativeHub,
    /// Agent only scans its own `skills_dir` and receives per-skill symlinks (or copies) from hub.
    DedicatedDir,
    /// Agent reads ONLY the unified hub and has no separate `skills_dir` (e.g., Antigravity).
    HubOnly,
}

/// Strategy used to materialize a hub skill into an agent's `skills_dir`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncMode {
    Symlink,
    Copy,
}

/// Full resolved specification of an AI agent adapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSpec {
    pub id: AgentId,
    pub display_name: String,
    /// Primary agent home directory (e.g. `~/.codex`).
    pub home_dir: PathBuf,
    /// Additional directories whose presence indicates the agent is installed (e.g. `~/.gemini/antigravity-cli`).
    pub probe_dirs: Vec<PathBuf>,
    /// Agent-specific global skills directory; `None` for `HubOnly` agents.
    pub skills_dir: Option<PathBuf>,
    pub discovery: DiscoveryMode,
    pub sync_mode: SyncMode,
    /// Filenames or simple glob patterns (e.g. `.system`, `*.json`) inside `skills_dir` that must never be touched.
    pub ignore_patterns: Vec<String>,
    /// Related agent config files (`AGENTS.md`, `settings.json`, etc.) that may reference skill/hook paths.
    pub config_refs: Vec<PathBuf>,
    pub is_builtin: bool,
}

/// Result of probing the local filesystem for a registered agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedAgent {
    pub spec: AgentSpec,
    /// True if `spec.home_dir` or any directory in `spec.probe_dirs` exists on disk.
    pub home_exists: bool,
    /// True if `spec.skills_dir` is `Some(p)` and `p` exists on disk.
    pub skills_dir_exists: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_id_accepts_valid_kebab_case() {
        assert!(AgentId::new("claude").is_ok());
        assert!(AgentId::new("deepseek-harness").is_ok());
        assert!(AgentId::new("agent2").is_ok());
    }

    #[test]
    fn agent_id_rejects_empty_uppercase_traversal_and_bad_dashes() {
        for bad in [
            "",
            "Claude",
            "../evil",
            "foo/bar",
            "foo bar",
            "-leading",
            "trailing-",
            "double--dash",
            "under_score",
        ] {
            let err = AgentId::new(bad);
            assert!(err.is_err(), "expected '{bad}' to be rejected");
        }
    }

    #[test]
    fn agent_spec_round_trips_through_json() {
        let id = AgentId::new("codex").unwrap_or_else(|e| panic!("unexpected: {e}"));
        let spec = AgentSpec {
            id,
            display_name: "OpenAI Codex".to_string(),
            home_dir: PathBuf::from("/mock/.codex"),
            probe_dirs: vec![],
            skills_dir: Some(PathBuf::from("/mock/.codex/skills")),
            discovery: DiscoveryMode::NativeHub,
            sync_mode: SyncMode::Symlink,
            ignore_patterns: vec![".system".to_string()],
            config_refs: vec![PathBuf::from("/mock/.codex/AGENTS.md")],
            is_builtin: true,
        };

        let json = serde_json::to_string(&spec).unwrap_or_else(|e| panic!("serialize: {e}"));
        assert!(json.contains("\"native_hub\""));
        assert!(json.contains("\"symlink\""));

        let decoded: AgentSpec =
            serde_json::from_str(&json).unwrap_or_else(|e| panic!("deserialize: {e}"));
        assert_eq!(decoded, spec);
    }

    #[test]
    fn agent_id_rejects_invalid_values_during_deserialization() {
        let res: Result<AgentId, _> = serde_json::from_str("\"../escape\"");
        assert!(res.is_err());
    }
}
