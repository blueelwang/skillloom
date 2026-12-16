use std::path::{Path, PathBuf};
use thiserror::Error;

/// Errors returned by `skillloom-ssot-engine`.
#[derive(Debug, Error)]
pub enum EngineError {
    #[error(
        "invalid skill name '{0}': must be non-empty, not start with '.', and contain no path separators"
    )]
    InvalidSkillName(String),

    #[error("I/O error at '{path}': {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("failed to parse manifest '{path}': {source}")]
    ManifestParse {
        path: PathBuf,
        #[source]
        source: toml::de::Error,
    },

    #[error("failed to serialize manifest '{path}': {source}")]
    ManifestSerialize {
        path: PathBuf,
        #[source]
        source: toml::ser::Error,
    },

    #[error("unsupported manifest version {found} (max supported: {supported})")]
    UnsupportedManifestVersion { found: u32, supported: u32 },

    #[error("failed to serialize/deserialize journal '{path}': {source}")]
    JournalJson {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },

    #[error("unknown agent id '{0}'")]
    UnknownAgent(String),

    #[error("agent '{0}' has no dedicated skills directory")]
    AgentHasNoSkillsDir(String),

    #[error("skill '{skill}' not found at expected path '{path}'")]
    SkillNotFound { skill: String, path: PathBuf },

    #[error("expected a real directory (not symlink) at '{path}'")]
    ExpectedRealDirectory { path: PathBuf },

    #[error("destination already exists: '{path}'")]
    DestinationExists { path: PathBuf },

    #[error("no transactions available to undo")]
    NoTransactionsToUndo,

    #[error("transaction '{0}' not found")]
    TransactionNotFound(String),

    #[error("transaction '{0}' was already undone")]
    TransactionAlreadyUndone(String),

    #[error("directory walk error at '{path}': {message}")]
    Walk { path: PathBuf, message: String },
}

impl EngineError {
    pub fn io(path: impl AsRef<Path>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.as_ref().to_path_buf(),
            source,
        }
    }
}
