pub mod diff;
pub mod doctor;
pub mod error;
pub mod hash;
pub mod journal;
pub mod manifest;
pub mod skill;
pub mod status;
pub mod sync;

use std::path::{Path, PathBuf};

use skillloom_agent_registry::{AgentId, AgentRegistry};

pub use diff::{DirDiff, FileDiff, FileDiffContent, FileDiffStatus, diff_dirs};
pub use doctor::{Diagnostic, DiagnosticKind, DoctorReport, Severity};
pub use error::EngineError;
pub use hash::hash_dir;
pub use journal::{JournalStore, TransactionRecord, TransactionSummary, TxAction, UndoResult};
pub use manifest::{CURRENT_MANIFEST_VERSION, Manifest, TargetPolicy};
pub use skill::{SkillMetadata, SkillName, read_skill_metadata, resolve_dev_source_path};
pub use status::{CellState, SkillMatrix, SkillMatrixRow, SkillSource};
pub use sync::{PromoteDestination, SyncAction, SyncOptions, SyncPlan, SyncResult};

/// Facade for local SSOT skill governance, sync, diagnostics, diffing, and transactional rollback.
#[derive(Debug, Clone)]
pub struct SsotEngine {
    registry: AgentRegistry,
    manifest_path: PathBuf,
    journal: JournalStore,
}

impl SsotEngine {
    pub fn new(registry: AgentRegistry) -> Result<Self, EngineError> {
        let config_dir = registry.config_dir().to_path_buf();
        let manifest_path = config_dir.join("manifest.toml");
        let journal = JournalStore::new(&config_dir);
        Ok(Self {
            registry,
            manifest_path,
            journal,
        })
    }

    pub fn registry(&self) -> &AgentRegistry {
        &self.registry
    }

    pub fn manifest_path(&self) -> &Path {
        &self.manifest_path
    }

    pub fn journal(&self) -> &JournalStore {
        &self.journal
    }

    pub fn load_manifest(&self) -> Result<Manifest, EngineError> {
        manifest::load_manifest(&self.manifest_path)
    }

    pub fn save_manifest(&self, m: &Manifest) -> Result<(), EngineError> {
        manifest::save_manifest(&self.manifest_path, m)
    }

    /// Run a read-only diagnostic audit across dev sources, hub, and all active agents.
    pub fn doctor(&self) -> Result<DoctorReport, EngineError> {
        let m = self.load_manifest()?;
        doctor::run_doctor(&self.registry, &m)
    }

    /// Build the `Skill × Agent` distribution matrix.
    pub fn status(&self) -> Result<SkillMatrix, EngineError> {
        let m = self.load_manifest()?;
        status::build_status_matrix(&self.registry, &m)
    }

    /// Compute deterministic SHA-256 content hash of a skill directory.
    pub fn hash_dir(dir: &Path) -> Result<String, EngineError> {
        hash::hash_dir(dir)
    }

    /// Compute file-level + unified text diff between two skill directories.
    pub fn diff_dirs(left: &Path, right: &Path) -> Result<DirDiff, EngineError> {
        diff::diff_dirs(left, right)
    }

    /// Pure dry-run preview of sync operations.
    pub fn plan_sync(&self, opts: SyncOptions) -> Result<SyncPlan, EngineError> {
        let m = self.load_manifest()?;
        sync::plan_sync(&self.registry, &m, opts)
    }

    /// Execute sync inside a recorded, reversible transaction.
    pub fn apply_sync(&self, opts: SyncOptions) -> Result<SyncResult, EngineError> {
        let m = self.load_manifest()?;
        sync::apply_sync(&self.registry, &m, &self.journal, opts)
    }

    /// Promote a local-only real directory from an agent into Hub or Dev + Hub mount.
    pub fn promote(
        &self,
        agent: &AgentId,
        skill: &SkillName,
        dest: PromoteDestination,
    ) -> Result<TransactionRecord, EngineError> {
        let m = self.load_manifest()?;
        sync::promote_skill(
            &self.registry,
            &self.manifest_path,
            &m,
            &self.journal,
            agent,
            skill,
            dest,
        )
    }

    pub fn list_transactions(&self) -> Result<Vec<TransactionSummary>, EngineError> {
        self.journal.list_transactions()
    }

    pub fn undo(&self, tx_id: Option<&str>) -> Result<UndoResult, EngineError> {
        self.journal.undo(tx_id)
    }

    pub fn prune_backups(&self, keep_last: usize) -> Result<usize, EngineError> {
        self.journal.prune_backups(keep_last)
    }
}
