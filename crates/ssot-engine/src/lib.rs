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
pub use skill::{
    DevRootScanResult, DevSkillEntry, SkillMetadata, SkillName, read_skill_metadata,
    resolve_dev_source_path, resolve_direct_dev_skill, scan_dev_root_skills,
};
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

    /// Return all configured custom dev skills folders (`manifest.dev_roots`).
    pub fn list_dev_roots(&self) -> Result<Vec<PathBuf>, EngineError> {
        Ok(self.load_manifest()?.dev_roots)
    }

    /// Add a custom dev skills folder to `manifest.dev_roots` (deduplicated).
    pub fn add_dev_root(&self, root: PathBuf) -> Result<Vec<PathBuf>, EngineError> {
        let mut m = self.load_manifest()?;
        if !m.dev_roots.contains(&root) {
            m.dev_roots.push(root);
            self.save_manifest(&m)?;
        }
        Ok(m.dev_roots)
    }

    /// Remove a custom dev skills folder from `manifest.dev_roots`.
    pub fn remove_dev_root(&self, root: &Path) -> Result<Vec<PathBuf>, EngineError> {
        let mut m = self.load_manifest()?;
        let before = m.dev_roots.len();
        m.dev_roots.retain(|p| p != root);
        if m.dev_roots.len() != before {
            self.save_manifest(&m)?;
        }
        Ok(m.dev_roots)
    }

    /// Discover all self-developed skills across `manifest.dev_roots` with their linked agents.
    pub fn list_dev_skills(&self) -> Result<Vec<DevSkillEntry>, EngineError> {
        let m = self.load_manifest()?;
        let hub_dir = self.registry.hub_dir();
        let dev_scan = scan_dev_root_skills(&m.dev_roots)?;
        let agents = doctor::active_agents(&self.registry, &m);

        let mut entries = Vec::with_capacity(dev_scan.skills.len());
        for (skill, (source_path, dev_root, metadata)) in dev_scan.skills {
            let in_hub = hub_dir.join(skill.as_str()).symlink_metadata().is_ok();
            let mut linked_agents = Vec::new();
            for spec in &agents {
                let Some(sdir) = &spec.skills_dir else {
                    continue;
                };
                let entry = sdir.join(skill.as_str());
                if entry.symlink_metadata().is_ok() {
                    linked_agents.push(spec.id.clone());
                }
            }
            entries.push(DevSkillEntry {
                skill,
                source_path,
                dev_root,
                in_hub,
                metadata,
                linked_agents,
            });
        }
        Ok(entries)
    }

    /// Symlink a dev skill from `dev_roots` directly into specific coding agents' `skills_dir`
    /// WITHOUT mounting into `~/.agents/skills/`.
    pub fn link_dev_skill(
        &self,
        skill: &SkillName,
        agents: &[AgentId],
    ) -> Result<TransactionRecord, EngineError> {
        let m = self.load_manifest()?;
        sync::link_dev_skill(
            &self.registry,
            &self.manifest_path,
            &m,
            &self.journal,
            skill,
            agents,
        )
    }

    /// Unlink a dev skill from specific coding agents without touching source code or Hub.
    pub fn unlink_dev_skill(
        &self,
        skill: &SkillName,
        agents: &[AgentId],
    ) -> Result<Option<TransactionRecord>, EngineError> {
        let m = self.load_manifest()?;
        sync::unlink_dev_skill(
            &self.registry,
            &self.manifest_path,
            &m,
            &self.journal,
            skill,
            agents,
        )
    }

    /// Mount a dev skill into `~/.agents/skills/` (Hub) so Hub-only / NativeHub agents load it.
    pub fn mount_dev_skill_to_hub(
        &self,
        skill: &SkillName,
    ) -> Result<TransactionRecord, EngineError> {
        let m = self.load_manifest()?;
        sync::mount_dev_skill_to_hub(
            &self.registry,
            &self.manifest_path,
            &m,
            &self.journal,
            skill,
        )
    }

    /// Unmount a dev skill from `~/.agents/skills/` (Hub) back to direct-link mode.
    pub fn unmount_dev_skill_from_hub(
        &self,
        skill: &SkillName,
    ) -> Result<Option<TransactionRecord>, EngineError> {
        let m = self.load_manifest()?;
        sync::unmount_dev_skill_from_hub(
            &self.registry,
            &self.manifest_path,
            &m,
            &self.journal,
            skill,
        )
    }
}
