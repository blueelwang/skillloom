use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use skillloom_ssot_engine::SkillName;
use skillloom_ssot_engine::manifest::atomic_write;

use crate::error::LifecycleError;

pub const CURRENT_LOCKFILE_VERSION: u32 = 1;

/// Provenance record describing where a Hub skill originated.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LockedSource {
    LocalDir {
        path: PathBuf,
    },
    Archive {
        path: PathBuf,
    },
    Git {
        url: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        git_ref: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        subdir: Option<String>,
    },
    SkillsSh {
        owner: String,
        repo: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        subdir: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockedSkill {
    pub source: LockedSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit_sha: Option<String>,
    pub content_hash: String,
    pub installed_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Lockfile persisted at `~/.config/skillloom/lock.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lockfile {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub skills: BTreeMap<SkillName, LockedSkill>,
}

fn default_version() -> u32 {
    CURRENT_LOCKFILE_VERSION
}

impl Default for Lockfile {
    fn default() -> Self {
        Self {
            version: CURRENT_LOCKFILE_VERSION,
            skills: BTreeMap::new(),
        }
    }
}

pub fn load_lockfile(path: &Path) -> Result<Lockfile, LifecycleError> {
    if !path.exists() {
        return Ok(Lockfile::default());
    }
    let raw = std::fs::read_to_string(path).map_err(|source| LifecycleError::io(path, source))?;
    let lock: Lockfile = toml::from_str(&raw).map_err(|source| LifecycleError::LockfileParse {
        path: path.to_path_buf(),
        source,
    })?;
    if lock.version > CURRENT_LOCKFILE_VERSION {
        return Err(LifecycleError::UnsupportedLockfileVersion {
            found: lock.version,
            supported: CURRENT_LOCKFILE_VERSION,
        });
    }
    Ok(lock)
}

pub fn save_lockfile(path: &Path, lock: &Lockfile) -> Result<(), LifecycleError> {
    let serialized =
        toml::to_string_pretty(lock).map_err(|source| LifecycleError::LockfileSerialize {
            path: path.to_path_buf(),
            source,
        })?;
    atomic_write(path, serialized.as_bytes())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn missing_lockfile_returns_default_and_round_trips() {
        let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
        let path = tmp.path().join("lock.toml");
        let empty = load_lockfile(&path).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(empty.version, 1);
        assert!(empty.skills.is_empty());

        let mut lock = Lockfile::default();
        let now = Utc::now();
        lock.skills.insert(
            SkillName::new("find-skills").unwrap_or_else(|e| panic!("{e}")),
            LockedSkill {
                source: LockedSource::SkillsSh {
                    owner: "vercel-labs".to_string(),
                    repo: "agent-skills".to_string(),
                    subdir: Some("skills/find-skills".to_string()),
                },
                commit_sha: Some("abcdef123456".to_string()),
                content_hash: "0123456789abcdef".to_string(),
                installed_at: now,
                updated_at: now,
            },
        );
        save_lockfile(&path, &lock).unwrap_or_else(|e| panic!("{e}"));
        let loaded = load_lockfile(&path).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(loaded, lock);
    }
}
