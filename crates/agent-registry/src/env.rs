use std::collections::HashMap;
use std::path::PathBuf;

use crate::error::RegistryError;

pub const ENV_HUB_DIR: &str = "SKILLLOOM_HUB_DIR";
pub const ENV_CONFIG_DIR: &str = "SKILLLOOM_CONFIG_DIR";

/// Abstraction over process environment variables and home directory resolution.
///
/// Injecting `EnvProvider` allows every registry operation to be tested deterministically
/// in parallel without mutating process-wide environment variables.
pub trait EnvProvider: Send + Sync {
    fn home_dir(&self) -> Option<PathBuf>;
    fn var(&self, key: &str) -> Option<String>;
}

/// Production `EnvProvider` backed by `std::env`.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemEnv;

impl EnvProvider for SystemEnv {
    fn home_dir(&self) -> Option<PathBuf> {
        #[cfg(windows)]
        {
            std::env::var_os("USERPROFILE")
                .or_else(|| std::env::var_os("HOME"))
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        }
        #[cfg(not(windows))]
        {
            std::env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        }
    }

    fn var(&self, key: &str) -> Option<String> {
        std::env::var(key).ok().filter(|v| !v.trim().is_empty())
    }
}

/// Deterministic in-memory `EnvProvider` for unit and integration tests.
#[derive(Debug, Default, Clone)]
pub struct MockEnv {
    home: Option<PathBuf>,
    vars: HashMap<String, String>,
}

impl MockEnv {
    pub fn with_home(home: impl Into<PathBuf>) -> Self {
        Self {
            home: Some(home.into()),
            vars: HashMap::new(),
        }
    }

    pub fn without_home() -> Self {
        Self {
            home: None,
            vars: HashMap::new(),
        }
    }

    pub fn with_var(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.vars.insert(key.into(), value.into());
        self
    }
}

impl EnvProvider for MockEnv {
    fn home_dir(&self) -> Option<PathBuf> {
        self.home.clone()
    }

    fn var(&self, key: &str) -> Option<String> {
        self.vars.get(key).filter(|v| !v.trim().is_empty()).cloned()
    }
}

/// Expand leading `~` or `~/` using `env.home_dir()`.
pub fn expand_tilde(raw: &str, env: &dyn EnvProvider) -> Result<PathBuf, RegistryError> {
    if raw == "~" {
        return env.home_dir().ok_or(RegistryError::MissingHomeDir);
    }
    if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\")) {
        let home = env.home_dir().ok_or(RegistryError::MissingHomeDir)?;
        let mut out = home;
        for segment in rest.split(['/', '\\']).filter(|s| !s.is_empty()) {
            out.push(segment);
        }
        return Ok(out);
    }
    Ok(PathBuf::from(raw))
}

/// Resolve the unified skill hub directory (`$SKILLLOOM_HUB_DIR` or `~/.agents/skills`).
pub fn resolve_hub_dir(env: &dyn EnvProvider) -> Result<PathBuf, RegistryError> {
    if let Some(override_dir) = env.var(ENV_HUB_DIR) {
        return expand_tilde(&override_dir, env);
    }
    expand_tilde("~/.agents/skills", env)
}

/// Resolve skillloom's global config directory (`$SKILLLOOM_CONFIG_DIR` or `~/.config/skillloom`).
pub fn resolve_config_dir(env: &dyn EnvProvider) -> Result<PathBuf, RegistryError> {
    if let Some(override_dir) = env.var(ENV_CONFIG_DIR) {
        return expand_tilde(&override_dir, env);
    }
    expand_tilde("~/.config/skillloom", env)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expand_tilde_resolves_home_and_subpaths() {
        let env = MockEnv::with_home("/mock/home");
        assert_eq!(
            expand_tilde("~", &env).unwrap_or_else(|e| panic!("{e}")),
            PathBuf::from("/mock/home")
        );
        assert_eq!(
            expand_tilde("~/.agents/skills", &env).unwrap_or_else(|e| panic!("{e}")),
            PathBuf::from("/mock/home/.agents/skills")
        );
        assert_eq!(
            expand_tilde("/abs/path", &env).unwrap_or_else(|e| panic!("{e}")),
            PathBuf::from("/abs/path")
        );
    }

    #[test]
    fn expand_tilde_errors_when_home_missing() {
        let env = MockEnv::without_home();
        let err = expand_tilde("~/.codex", &env);
        assert!(matches!(err, Err(RegistryError::MissingHomeDir)));
    }

    #[test]
    fn resolve_hub_and_config_dirs_respect_env_overrides() {
        let env = MockEnv::with_home("/mock/home")
            .with_var(ENV_HUB_DIR, "~/custom-hub")
            .with_var(ENV_CONFIG_DIR, "/etc/skillloom");

        assert_eq!(
            resolve_hub_dir(&env).unwrap_or_else(|e| panic!("{e}")),
            PathBuf::from("/mock/home/custom-hub")
        );
        assert_eq!(
            resolve_config_dir(&env).unwrap_or_else(|e| panic!("{e}")),
            PathBuf::from("/etc/skillloom")
        );
    }

    #[test]
    fn resolve_hub_and_config_dirs_fall_back_to_defaults() {
        let env = MockEnv::with_home("/mock/home");
        assert_eq!(
            resolve_hub_dir(&env).unwrap_or_else(|e| panic!("{e}")),
            PathBuf::from("/mock/home/.agents/skills")
        );
        assert_eq!(
            resolve_config_dir(&env).unwrap_or_else(|e| panic!("{e}")),
            PathBuf::from("/mock/home/.config/skillloom")
        );
    }
}
