use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use skillloom_ssot_engine::manifest::atomic_write;

use crate::error::AbsorbError;
use crate::model::IntakeCandidate;

#[derive(Debug, Default, Serialize, Deserialize)]
struct PersistedQueue {
    #[serde(default)]
    items: BTreeMap<String, IntakeCandidate>,
}

/// Persistent atomic JSON queue (`~/.config/skillloom/pending-absorb.json`) shared by CLI, watcher, and Desktop App.
#[derive(Debug, Clone)]
pub struct PendingQueue {
    path: PathBuf,
}

impl PendingQueue {
    pub fn new(config_dir: &Path) -> Self {
        Self {
            path: config_dir.join("pending-absorb.json"),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Load all live entries, automatically pruning entries whose incoming directory disappeared or became a symlink.
    pub fn list(&self) -> Result<Vec<IntakeCandidate>, AbsorbError> {
        let mut queue = self.load_raw()?;
        let before_len = queue.items.len();
        queue
            .items
            .retain(|_, cand| is_still_live_real_dir(&cand.incoming_path));
        if queue.items.len() != before_len {
            self.save_raw(&queue)?;
        }
        Ok(queue.items.into_values().collect())
    }

    pub fn get(&self, id: &str) -> Result<Option<IntakeCandidate>, AbsorbError> {
        let queue = self.load_raw()?;
        match queue.items.get(id) {
            Some(c) if is_still_live_real_dir(&c.incoming_path) => Ok(Some(c.clone())),
            _ => Ok(None),
        }
    }

    /// Insert or update a single candidate in the queue.
    pub fn upsert(&self, candidate: IntakeCandidate) -> Result<(), AbsorbError> {
        let mut queue = self.load_raw()?;
        queue.items.insert(candidate.id.clone(), candidate);
        self.save_raw(&queue)
    }

    /// Replace the entire queue with the freshly scanned candidate list.
    pub fn replace_all(&self, candidates: &[IntakeCandidate]) -> Result<(), AbsorbError> {
        let mut queue = PersistedQueue::default();
        for c in candidates {
            queue.items.insert(c.id.clone(), c.clone());
        }
        self.save_raw(&queue)
    }

    /// Remove a candidate by id (returns true if it was present).
    pub fn remove(&self, id: &str) -> Result<bool, AbsorbError> {
        let mut queue = self.load_raw()?;
        let existed = queue.items.remove(id).is_some();
        if existed {
            self.save_raw(&queue)?;
        }
        Ok(existed)
    }

    fn load_raw(&self) -> Result<PersistedQueue, AbsorbError> {
        if !self.path.exists() {
            return Ok(PersistedQueue::default());
        }
        let raw = std::fs::read_to_string(&self.path)
            .map_err(|source| AbsorbError::io(&self.path, source))?;
        serde_json::from_str(&raw).map_err(|source| AbsorbError::QueueJson {
            path: self.path.clone(),
            source,
        })
    }

    fn save_raw(&self, queue: &PersistedQueue) -> Result<(), AbsorbError> {
        let json =
            serde_json::to_string_pretty(queue).map_err(|source| AbsorbError::QueueJson {
                path: self.path.clone(),
                source,
            })?;
        atomic_write(&self.path, json.as_bytes())?;
        Ok(())
    }
}

fn is_still_live_real_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| !m.file_type().is_symlink() && m.is_dir())
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use skillloom_agent_registry::AgentId;
    use skillloom_ssot_engine::{SkillMetadata, SkillName};
    use tempfile::TempDir;

    use super::*;
    use crate::model::IntakeClassification;

    #[test]
    fn queue_persists_atomically_and_prunes_disappeared_entries() {
        let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
        let cfg = tmp.path().join("cfg");
        let live_dir = tmp.path().join("live-skill");
        let gone_dir = tmp.path().join("gone-skill");
        std::fs::create_dir_all(&live_dir).unwrap_or_else(|e| panic!("{e}"));

        let q = PendingQueue::new(&cfg);
        let mk = |name: &str, path: PathBuf| IntakeCandidate {
            id: format!("claude/{name}"),
            agent: AgentId::new("claude").unwrap_or_else(|e| panic!("{e}")),
            skill: SkillName::new(name).unwrap_or_else(|e| panic!("{e}")),
            incoming_path: path,
            incoming_hash: "h".to_string(),
            metadata: SkillMetadata::default(),
            classification: IntakeClassification::NewSkill,
            detected_at: Utc::now(),
        };

        q.upsert(mk("live-skill", live_dir))
            .unwrap_or_else(|e| panic!("{e}"));
        q.upsert(mk("gone-skill", gone_dir))
            .unwrap_or_else(|e| panic!("{e}"));

        let listed = q.list().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, "claude/live-skill");
    }
}
