pub mod archive;
pub mod audit;
pub mod error;
pub mod tokens;
pub mod usage;

use skillloom_package_lifecycle::PackageManager;
use skillloom_ssot_engine::SkillName;

pub use archive::{ArchiveResult, ArchivedSkillMeta, RestoreResult};
pub use audit::{
    AgentTokenBudget, AuditOptions, DEFAULT_HEAVY_TOKENS, DEFAULT_STALE_DAYS, HygieneAuditReport,
    SkillHygieneEntry,
};
pub use error::HygieneError;
pub use tokens::{estimate_skill_tokens, estimate_text_tokens};
pub use usage::SkillUsageSummary;

/// Facade for prompt token budget auditing, stale skill detection, and reversible cold-archive.
#[derive(Debug, Clone)]
pub struct HygieneService {
    pm: PackageManager,
}

impl HygieneService {
    pub fn new(pm: PackageManager) -> Self {
        Self { pm }
    }

    pub fn package_manager(&self) -> &PackageManager {
        &self.pm
    }

    pub fn audit(&self, opts: AuditOptions) -> Result<HygieneAuditReport, HygieneError> {
        audit::run_audit(&self.pm, opts)
    }

    pub fn archive(&self, skill: &SkillName) -> Result<ArchiveResult, HygieneError> {
        archive::archive_skill(&self.pm, skill)
    }

    pub fn list_archived(&self) -> Result<Vec<ArchivedSkillMeta>, HygieneError> {
        archive::list_archived(self.pm.engine().registry().config_dir())
    }

    pub fn restore(&self, skill: &SkillName) -> Result<RestoreResult, HygieneError> {
        archive::restore_skill(&self.pm, skill)
    }
}
