pub mod error;
pub mod model;
pub mod queue;
pub mod resolver;
pub mod scanner;
pub mod watcher;

use std::sync::mpsc::Receiver;

use skillloom_ssot_engine::SsotEngine;

pub use error::AbsorbError;
pub use model::{
    AbsorbDecision, AbsorbPolicy, DEFAULT_DEBOUNCE_MS, IntakeCandidate, IntakeClassification,
    ResolveResult, WatchConfig, WatchEvent,
};
pub use queue::PendingQueue;
pub use watcher::WatchHandle;

/// High-level facade for scanning, queuing, resolving, and watching agent-installed skills.
#[derive(Debug, Clone)]
pub struct AbsorbService {
    engine: SsotEngine,
    queue: PendingQueue,
}

impl AbsorbService {
    pub fn new(engine: SsotEngine) -> Self {
        let queue = PendingQueue::new(engine.registry().config_dir());
        Self { engine, queue }
    }

    pub fn engine(&self) -> &SsotEngine {
        &self.engine
    }

    pub fn queue(&self) -> &PendingQueue {
        &self.queue
    }

    /// Scan all active agents on demand, refresh the persistent pending queue, and return candidates.
    pub fn scan_and_refresh(&self) -> Result<Vec<IntakeCandidate>, AbsorbError> {
        let candidates = scanner::scan_candidates(&self.engine)?;
        self.queue.replace_all(&candidates)?;
        Ok(candidates)
    }

    /// Load current persisted pending queue (pruning entries that disappeared on disk).
    pub fn list_pending(&self) -> Result<Vec<IntakeCandidate>, AbsorbError> {
        self.queue.list()
    }

    /// Apply a user decision to a pending candidate transactionally (reversible via `engine.undo`).
    pub fn resolve(
        &self,
        candidate_id: &str,
        decision: AbsorbDecision,
    ) -> Result<ResolveResult, AbsorbError> {
        let candidate = match self.queue.get(candidate_id)? {
            Some(c) => c,
            None => {
                // Fall back to live refresh in case CLI/UI resolved without prior scan.
                let fresh = self.scan_and_refresh()?;
                fresh
                    .into_iter()
                    .find(|c| c.id == candidate_id)
                    .ok_or_else(|| AbsorbError::CandidateNotFound(candidate_id.to_string()))?
            }
        };

        resolver::resolve_candidate(&self.engine, &self.queue, &candidate, decision)
    }

    /// Start native OS filesystem watcher with write-stability debounce.
    pub fn start_watcher(
        &self,
        config: WatchConfig,
    ) -> Result<(WatchHandle, Receiver<WatchEvent>), AbsorbError> {
        watcher::start_watcher(self.engine.clone(), self.queue.clone(), config)
    }
}
