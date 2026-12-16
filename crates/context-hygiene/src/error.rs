use std::path::{Path, PathBuf};

use skillloom_package_lifecycle::LifecycleError;
use skillloom_ssot_engine::{EngineError, SkillName};
use thiserror::Error;

/// Errors returned by `skillloom-context-hygiene`.
#[derive(Debug, Error)]
pub enum HygieneError {
    #[error(transparent)]
    Engine(#[from] Box<EngineError>),

    #[error(transparent)]
    Lifecycle(#[from] Box<LifecycleError>),

    #[error("I/O error at '{path}': {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("failed to parse/serialize archive metadata '{path}': {source}")]
    ArchiveMetaJson {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },

    #[error("skill '{0}' is not installed in Hub")]
    SkillNotInHub(SkillName),

    #[error("skill '{0}' is already archived")]
    AlreadyArchived(SkillName),

    #[error("archived skill '{0}' not found")]
    ArchivedNotFound(SkillName),

    #[error("cannot restore '{skill}': Hub already has an active entry at '{path}'")]
    HubConflict { skill: SkillName, path: PathBuf },

    #[error("cannot restore dev skill '{skill}': original dev source missing at '{path}'")]
    MissingDevSource { skill: SkillName, path: PathBuf },
}

impl HygieneError {
    pub fn io(path: impl AsRef<Path>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.as_ref().to_path_buf(),
            source,
        }
    }
}

impl From<EngineError> for HygieneError {
    fn from(err: EngineError) -> Self {
        Self::Engine(Box::new(err))
    }
}

impl From<LifecycleError> for HygieneError {
    fn from(err: LifecycleError) -> Self {
        Self::Lifecycle(Box::new(err))
    }
}
