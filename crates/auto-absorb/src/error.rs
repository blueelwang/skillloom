use std::path::{Path, PathBuf};

use skillloom_ssot_engine::EngineError;
use thiserror::Error;

/// Errors returned by `skillloom-auto-absorb`.
#[derive(Debug, Error)]
pub enum AbsorbError {
    #[error(transparent)]
    Engine(#[from] EngineError),

    #[error("I/O error at '{path}': {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("failed to parse/serialize pending queue '{path}': {source}")]
    QueueJson {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },

    #[error("pending candidate '{0}' not found")]
    CandidateNotFound(String),

    #[error("decision '{decision}' is not valid for candidate '{candidate}' ({classification})")]
    IncompatibleDecision {
        candidate: String,
        classification: &'static str,
        decision: &'static str,
    },

    #[error("filesystem watcher error: {0}")]
    Watcher(String),
}

impl AbsorbError {
    pub fn io(path: impl AsRef<Path>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.as_ref().to_path_buf(),
            source,
        }
    }
}
