pub mod archive;
pub mod error;
pub mod installer;
pub mod lockfile;
pub mod search;
pub mod side_effects;
pub mod source;
pub mod uninstall;

use std::path::{Path, PathBuf};

use skillloom_agent_registry::AgentId;
use skillloom_ssot_engine::{SkillName, SsotEngine};

pub use error::LifecycleError;
pub use installer::{
    InstallOptions, InstallResult, InstalledSkillInfo, SkillUpdateCheck, UpdateStatus,
};
pub use lockfile::{CURRENT_LOCKFILE_VERSION, LockedSkill, LockedSource, Lockfile};
pub use search::{RegistrySkillHit, search_skills_sh};
pub use side_effects::{ConfigRefHit, ConfigRefKind};
pub use source::{DiscoveredSkill, InstallSource, parse_source};
pub use uninstall::{DetachResult, SkillReferences, UninstallOptions, UninstallResult};

/// Facade for multi-source skill installation, updates, ref-counted uninstall, and side-effect auditing.
#[derive(Debug, Clone)]
pub struct PackageManager {
    engine: SsotEngine,
    lockfile_path: PathBuf,
}

impl PackageManager {
    pub fn new(engine: SsotEngine) -> Self {
        let lockfile_path = engine.registry().config_dir().join("lock.toml");
        Self {
            engine,
            lockfile_path,
        }
    }

    pub fn engine(&self) -> &SsotEngine {
        &self.engine
    }

    pub fn lockfile_path(&self) -> &Path {
        &self.lockfile_path
    }

    pub fn load_lockfile(&self) -> Result<Lockfile, LifecycleError> {
        lockfile::load_lockfile(&self.lockfile_path)
    }

    pub fn parse_source(raw: &str) -> Result<InstallSource, LifecycleError> {
        source::parse_source(raw)
    }

    pub fn search_registry(
        query: &str,
        limit: usize,
    ) -> Result<Vec<RegistrySkillHit>, LifecycleError> {
        search::search_skills_sh(query, limit)
    }

    pub fn install(
        &self,
        source: &InstallSource,
        opts: InstallOptions,
    ) -> Result<InstallResult, LifecycleError> {
        installer::install_from_source(&self.engine, &self.lockfile_path, source, opts)
    }

    pub fn inspect_references(&self, skill: &SkillName) -> Result<SkillReferences, LifecycleError> {
        uninstall::inspect_references(&self.engine, skill)
    }

    pub fn detach(
        &self,
        skill: &SkillName,
        agents: &[AgentId],
    ) -> Result<DetachResult, LifecycleError> {
        uninstall::detach_skill(&self.engine, skill, agents)
    }

    pub fn uninstall(
        &self,
        skill: &SkillName,
        opts: UninstallOptions,
    ) -> Result<UninstallResult, LifecycleError> {
        uninstall::uninstall_skill(&self.engine, &self.lockfile_path, skill, opts)
    }

    pub fn audit_side_effects(
        &self,
        skill: &SkillName,
    ) -> Result<Vec<ConfigRefHit>, LifecycleError> {
        side_effects::audit_side_effects(self.engine.registry(), skill)
    }

    pub fn check_updates(
        &self,
        skills: Option<&[SkillName]>,
    ) -> Result<Vec<SkillUpdateCheck>, LifecycleError> {
        installer::check_updates(&self.lockfile_path, skills)
    }

    pub fn update(&self, skill: &SkillName) -> Result<InstallResult, LifecycleError> {
        installer::update_skill(&self.engine, &self.lockfile_path, skill)
    }

    /// Refresh `content_hash` and `updated_at` in `lock.toml` when an already-locked Hub skill
    /// is edited in-place (e.g., an agent wrote through a symlink). Returns `Ok(true)` if updated.
    pub fn refresh_lock_hash(
        &self,
        skill: &SkillName,
        new_hash: &str,
    ) -> Result<bool, LifecycleError> {
        let mut lock = lockfile::load_lockfile(&self.lockfile_path)?;
        let Some(entry) = lock.skills.get_mut(skill) else {
            return Ok(false);
        };
        if entry.content_hash == new_hash {
            return Ok(false);
        }
        entry.content_hash = new_hash.to_string();
        entry.updated_at = chrono::Utc::now();
        lockfile::save_lockfile(&self.lockfile_path, &lock)?;
        Ok(true)
    }
}
