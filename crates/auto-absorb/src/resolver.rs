use skillloom_agent_registry::{DiscoveryMode, SyncMode};
use skillloom_ssot_engine::{EngineError, SsotEngine};

use crate::error::AbsorbError;
use crate::model::{AbsorbDecision, IntakeCandidate, IntakeClassification, ResolveResult};
use crate::queue::PendingQueue;

/// Execute a user or policy `AbsorbDecision` for `candidate` inside a reversible `JournalStore` transaction.
pub fn resolve_candidate(
    engine: &SsotEngine,
    queue: &PendingQueue,
    candidate: &IntakeCandidate,
    decision: AbsorbDecision,
) -> Result<ResolveResult, AbsorbError> {
    validate_decision(candidate, &decision)?;

    let registry = engine.registry();
    let spec = registry
        .get(candidate.agent.as_str())
        .ok_or_else(|| EngineError::UnknownAgent(candidate.agent.to_string()))?;
    let hub_skill = registry.hub_dir().join(candidate.skill.as_str());

    let mut manifest = engine.load_manifest()?;
    let mut tx = engine
        .journal()
        .begin(format!("absorb {} ({})", candidate.id, decision.label()));
    let mut manifest_changed = false;

    match &decision {
        AbsorbDecision::AbsorbNew { also_link_agents } => {
            tx.move_dir(&candidate.incoming_path, &hub_skill)?;

            if spec.discovery == DiscoveryMode::DedicatedDir {
                let policy = manifest.targets.entry(candidate.agent.clone()).or_default();
                let sync_mode = policy.sync_mode_override.unwrap_or(spec.sync_mode);
                match sync_mode {
                    SyncMode::Symlink => tx.create_symlink(&candidate.incoming_path, &hub_skill)?,
                    SyncMode::Copy => tx.copy_dir(&hub_skill, &candidate.incoming_path)?,
                }
                if policy.skills.insert(candidate.skill.clone()) {
                    manifest_changed = true;
                }
            }

            // Optionally link additional DedicatedDir agents requested by the user.
            for extra_agent in also_link_agents {
                if extra_agent == &candidate.agent {
                    continue;
                }
                let extra_spec = registry
                    .get(extra_agent.as_str())
                    .ok_or_else(|| EngineError::UnknownAgent(extra_agent.to_string()))?;
                if extra_spec.discovery != DiscoveryMode::DedicatedDir {
                    continue;
                }
                let Some(extra_dir) = &extra_spec.skills_dir else {
                    continue;
                };
                let extra_policy = manifest.targets.entry(extra_agent.clone()).or_default();
                let sync_mode = extra_policy
                    .sync_mode_override
                    .unwrap_or(extra_spec.sync_mode);
                let dest = extra_dir.join(candidate.skill.as_str());
                if dest.symlink_metadata().is_err() {
                    match sync_mode {
                        SyncMode::Symlink => tx.create_symlink(&dest, &hub_skill)?,
                        SyncMode::Copy => tx.copy_dir(&hub_skill, &dest)?,
                    }
                }
                if extra_policy.skills.insert(candidate.skill.clone()) {
                    manifest_changed = true;
                }
            }
        }

        AbsorbDecision::Deduplicate => {
            tx.backup_dir(&candidate.incoming_path, candidate.agent.as_str())?;
            if spec.discovery == DiscoveryMode::DedicatedDir {
                let policy = manifest.targets.entry(candidate.agent.clone()).or_default();
                let sync_mode = policy.sync_mode_override.unwrap_or(spec.sync_mode);
                match sync_mode {
                    SyncMode::Symlink => tx.create_symlink(&candidate.incoming_path, &hub_skill)?,
                    SyncMode::Copy => tx.copy_dir(&hub_skill, &candidate.incoming_path)?,
                }
                if policy.skills.insert(candidate.skill.clone()) {
                    manifest_changed = true;
                }
            }
        }

        AbsorbDecision::OverwriteHub => {
            if let Ok(meta) = std::fs::symlink_metadata(&hub_skill) {
                if meta.file_type().is_symlink() {
                    tx.remove_symlink(&hub_skill)?;
                } else if meta.is_dir() {
                    tx.backup_dir(&hub_skill, "hub-overwrite")?;
                }
            }
            tx.move_dir(&candidate.incoming_path, &hub_skill)?;
            if spec.discovery == DiscoveryMode::DedicatedDir {
                let policy = manifest.targets.entry(candidate.agent.clone()).or_default();
                let sync_mode = policy.sync_mode_override.unwrap_or(spec.sync_mode);
                match sync_mode {
                    SyncMode::Symlink => tx.create_symlink(&candidate.incoming_path, &hub_skill)?,
                    SyncMode::Copy => tx.copy_dir(&hub_skill, &candidate.incoming_path)?,
                }
                if policy.skills.insert(candidate.skill.clone()) {
                    manifest_changed = true;
                }
            }
        }

        AbsorbDecision::KeepHub => {
            tx.backup_dir(&candidate.incoming_path, candidate.agent.as_str())?;
            if spec.discovery == DiscoveryMode::DedicatedDir {
                let policy = manifest.targets.entry(candidate.agent.clone()).or_default();
                let sync_mode = policy.sync_mode_override.unwrap_or(spec.sync_mode);
                match sync_mode {
                    SyncMode::Symlink => tx.create_symlink(&candidate.incoming_path, &hub_skill)?,
                    SyncMode::Copy => tx.copy_dir(&hub_skill, &candidate.incoming_path)?,
                }
                if policy.skills.insert(candidate.skill.clone()) {
                    manifest_changed = true;
                }
            }
        }

        AbsorbDecision::KeepLocalOnly => {
            let policy = manifest.targets.entry(candidate.agent.clone()).or_default();
            if policy.allow_local_only.insert(candidate.skill.clone()) {
                manifest_changed = true;
            }
        }

        AbsorbDecision::MarkLocalOverride => {
            let policy = manifest.targets.entry(candidate.agent.clone()).or_default();
            if policy.allow_local_override.insert(candidate.skill.clone()) {
                manifest_changed = true;
            }
        }
    }

    if manifest_changed {
        let serialized =
            toml::to_string_pretty(&manifest).map_err(|source| EngineError::ManifestSerialize {
                path: engine.manifest_path().to_path_buf(),
                source,
            })?;
        tx.write_manifest(engine.manifest_path(), &serialized)?;
    }

    let tx_id = if tx.is_empty() {
        None
    } else {
        Some(tx.commit()?.id)
    };

    let _ = queue.remove(&candidate.id)?;

    Ok(ResolveResult {
        candidate_id: candidate.id.clone(),
        decision,
        tx_id,
    })
}

fn validate_decision(
    candidate: &IntakeCandidate,
    decision: &AbsorbDecision,
) -> Result<(), AbsorbError> {
    let valid = matches!(
        (&candidate.classification, decision),
        (
            IntakeClassification::NewSkill,
            AbsorbDecision::AbsorbNew { .. } | AbsorbDecision::KeepLocalOnly,
        ) | (
            IntakeClassification::IdenticalDuplicate,
            AbsorbDecision::Deduplicate | AbsorbDecision::MarkLocalOverride,
        ) | (
            IntakeClassification::DriftConflict { .. },
            AbsorbDecision::OverwriteHub
                | AbsorbDecision::KeepHub
                | AbsorbDecision::MarkLocalOverride,
        )
    );

    if !valid {
        return Err(AbsorbError::IncompatibleDecision {
            candidate: candidate.id.clone(),
            classification: candidate.classification.label(),
            decision: decision.label(),
        });
    }
    Ok(())
}
