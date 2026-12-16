pub mod builtin;
pub mod detector;
pub mod env;
pub mod error;
pub mod loader;
pub mod model;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub use env::{ENV_CONFIG_DIR, ENV_HUB_DIR, EnvProvider, MockEnv, SystemEnv};
pub use error::RegistryError;
pub use model::{AgentId, AgentSpec, DetectedAgent, DiscoveryMode, SyncMode};

/// Read-only registry of built-in and user-configured AI coding agent adapters.
#[derive(Debug, Clone)]
pub struct AgentRegistry {
    hub_dir: PathBuf,
    config_dir: PathBuf,
    agents: BTreeMap<AgentId, AgentSpec>,
}

impl AgentRegistry {
    /// Load all built-in adapters and optionally merge user overrides.
    ///
    /// When `user_config` is `None`, automatically checks `<config_dir>/agents.toml`
    /// (`~/.config/skillloom/agents.toml` by default) if it exists.
    pub fn load(env: &dyn EnvProvider, user_config: Option<&Path>) -> Result<Self, RegistryError> {
        let hub_dir = env::resolve_hub_dir(env)?;
        let config_dir = env::resolve_config_dir(env)?;
        let default_user_cfg = config_dir.join("agents.toml");
        let effective_cfg = user_config.unwrap_or(default_user_cfg.as_path());

        let builtins = builtin::load_builtins(env)?;
        let agents = loader::merge_user_config(builtins, Some(effective_cfg), env)?;

        Ok(Self {
            hub_dir,
            config_dir,
            agents,
        })
    }

    /// Return all registered agent specs sorted by `AgentId`.
    pub fn list(&self) -> Vec<&AgentSpec> {
        self.agents.values().collect()
    }

    /// Look up a registered agent spec by string id.
    pub fn get(&self, id: &str) -> Option<&AgentSpec> {
        let key = AgentId::new(id).ok()?;
        self.agents.get(&key)
    }

    /// Probe all registered agents and return every probe result (installed and uninstalled).
    pub fn probe_all(&self) -> Vec<DetectedAgent> {
        self.agents.values().map(detector::probe_agent).collect()
    }

    /// Probe the filesystem and return only agents whose home/probe dir or skills dir exists.
    pub fn detect_installed(&self) -> Vec<DetectedAgent> {
        self.agents
            .values()
            .map(detector::probe_agent)
            .filter(|d| d.home_exists || d.skills_dir_exists)
            .collect()
    }

    /// Check whether an entry inside an agent's `skills_dir` should be ignored.
    pub fn is_ignored(spec: &AgentSpec, entry_name: &str) -> bool {
        detector::is_ignored(spec, entry_name)
    }

    /// Return the resolved unified hub directory (`~/.agents/skills` or `$SKILLLOOM_HUB_DIR`).
    pub fn hub_dir(&self) -> &Path {
        &self.hub_dir
    }

    /// Return the resolved global config directory (`~/.config/skillloom` or `$SKILLLOOM_CONFIG_DIR`).
    pub fn config_dir(&self) -> &Path {
        &self.config_dir
    }
}
