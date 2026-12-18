use std::path::{Path, PathBuf};

use skillloom_agent_registry::AgentId;
use skillloom_ssot_engine::{EngineError, SkillName};
use thiserror::Error;

/// Errors returned by `skillloom-package-lifecycle`.
#[derive(Debug, Error)]
pub enum LifecycleError {
    #[error(transparent)]
    Engine(#[from] EngineError),

    #[error("I/O error at '{path}': {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("failed to parse lockfile '{path}': {source}")]
    LockfileParse {
        path: PathBuf,
        #[source]
        source: toml::de::Error,
    },

    #[error("failed to serialize lockfile '{path}': {source}")]
    LockfileSerialize {
        path: PathBuf,
        #[source]
        source: toml::ser::Error,
    },

    #[error("unsupported lockfile version {found} (max supported: {supported})")]
    UnsupportedLockfileVersion { found: u32, supported: u32 },

    #[error("invalid install source '{0}'")]
    InvalidSource(String),

    #[error("archive error in '{path}': {message}")]
    Archive { path: PathBuf, message: String },

    #[error("unsafe path '{entry}' detected inside archive '{archive}' (Zip Slip blocked)")]
    UnsafeArchivePath { archive: PathBuf, entry: String },

    #[error("failed to execute git with args {args:?}: {source}")]
    GitExec {
        args: Vec<String>,
        #[source]
        source: std::io::Error,
    },

    #[error("git command failed ({args:?}): {stderr}")]
    GitFailed { args: Vec<String>, stderr: String },

    #[error("no valid skill (SKILL.md) found in source '{0}'")]
    NoSkillsFound(String),

    #[error(
        "requested skill '{skill}' not found in source '{source_desc}'; available: {available:?}"
    )]
    RequestedSkillNotFound {
        skill: String,
        source_desc: String,
        available: Vec<String>,
    },

    #[error("skill '{0}' already exists in Hub (pass force=true to backup and overwrite)")]
    AlreadyInstalled(SkillName),

    #[error("link_as_dev is only valid when installing from a local directory")]
    LinkAsDevRequiresLocalDir,

    #[error("skill '{0}' is not installed in Hub")]
    NotInstalled(SkillName),

    #[error(
        "skill '{skill}' is still referenced by agents {agents:?}; detach first or pass detach_all=true"
    )]
    SkillStillReferenced {
        skill: SkillName,
        agents: Vec<AgentId>,
    },

    #[error("skill '{0}' has no remote Git lock entry to update")]
    NotUpdatable(SkillName),

    #[error("skills.sh search failed: {0}")]
    SearchFailed(String),
}

impl LifecycleError {
    pub fn io(path: impl AsRef<Path>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.as_ref().to_path_buf(),
            source,
        }
    }
}
