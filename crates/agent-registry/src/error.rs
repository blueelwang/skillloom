use std::path::PathBuf;
use thiserror::Error;

/// Errors returned by `skillloom-agent-registry`.
#[derive(Debug, Error)]
pub enum RegistryError {
    #[error("invalid agent id '{0}': must match ^[a-z0-9][a-z0-9-]*$")]
    InvalidAgentId(String),

    #[error("unable to determine user home directory")]
    MissingHomeDir,

    #[error("failed to read user agent config '{path}': {source}")]
    ConfigRead {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("failed to parse user agent config '{path}': {source}")]
    ConfigParse {
        path: PathBuf,
        #[source]
        source: toml::de::Error,
    },

    #[error("custom agent '{id}' is missing required field '{field}'")]
    MissingRequiredField { id: String, field: &'static str },

    #[error("agent '{id}' has hub_only discovery mode and must not specify skills_dir")]
    HubOnlyWithSkillsDir { id: String },

    #[error("duplicate agent id '{0}' in configuration")]
    DuplicateAgentId(String),
}
