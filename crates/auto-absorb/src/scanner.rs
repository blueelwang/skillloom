use std::collections::BTreeSet;
use std::path::Path;

use chrono::Utc;
use skillloom_agent_registry::{AgentId, AgentRegistry, AgentSpec, SyncMode};
use skillloom_ssot_engine::{Manifest, SkillName, SsotEngine, TargetPolicy, read_skill_metadata};

use crate::error::AbsorbError;
use crate::model::{IntakeCandidate, IntakeClassification};

/// Classify a single `(agent, skill)` directory inside `agent.skills_dir`.
///
/// Returns `Ok(None)` when the entry should NOT be absorbed (missing, symlink, ignored,
/// lacks `SKILL.md`, explicitly allowed local-only / local-override, or a managed `SyncMode::Copy` target).
pub fn classify_candidate(
    engine: &SsotEngine,
    manifest: &Manifest,
    spec: &AgentSpec,
    skill: &SkillName,
) -> Result<Option<IntakeCandidate>, AbsorbError> {
    if AgentRegistry::is_ignored(spec, skill.as_str()) {
        return Ok(None);
    }
    let Some(skills_dir) = &spec.skills_dir else {
        return Ok(None);
    };
    let incoming_path = skills_dir.join(skill.as_str());
    let Ok(meta) = std::fs::symlink_metadata(&incoming_path) else {
        return Ok(None);
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Ok(None);
    }

    let empty_policy = TargetPolicy::default();
    let policy = manifest.targets.get(&spec.id).unwrap_or(&empty_policy);
    let effective_sync = policy.sync_mode_override.unwrap_or(spec.sync_mode);

    if policy.allow_local_only.contains(skill) || policy.allow_local_override.contains(skill) {
        return Ok(None);
    }
    if effective_sync == SyncMode::Copy && policy.skills.contains(skill) {
        // Managed Copy-mode mirror is governed by `sync`, not reverse-absorption.
        return Ok(None);
    }

    let skill_meta = read_skill_metadata(&incoming_path);
    if !skill_meta.has_skill_md {
        return Ok(None);
    }

    let incoming_hash = SsotEngine::hash_dir(&incoming_path)?;
    let hub_skill = engine.registry().hub_dir().join(skill.as_str());

    let classification = if hub_skill.exists() && hub_skill.is_dir() {
        let hub_hash = SsotEngine::hash_dir(&hub_skill)?;
        if hub_hash == incoming_hash {
            IntakeClassification::IdenticalDuplicate
        } else {
            let diff = SsotEngine::diff_dirs(&hub_skill, &incoming_path)?;
            IntakeClassification::DriftConflict { diff }
        }
    } else {
        IntakeClassification::NewSkill
    };

    Ok(Some(IntakeCandidate {
        id: IntakeCandidate::make_id(&spec.id, skill),
        agent: spec.id.clone(),
        skill: skill.clone(),
        incoming_path,
        incoming_hash,
        metadata: skill_meta,
        classification,
        detected_at: Utc::now(),
    }))
}

/// Scan all installed/configured agents for unmanaged real skill directories.
pub fn scan_candidates(engine: &SsotEngine) -> Result<Vec<IntakeCandidate>, AbsorbError> {
    let registry = engine.registry();
    let manifest = engine.load_manifest()?;

    let mut active_ids: BTreeSet<AgentId> = registry
        .detect_installed()
        .into_iter()
        .map(|d| d.spec.id)
        .collect();
    active_ids.extend(manifest.targets.keys().cloned());

    let mut candidates = Vec::new();

    for agent_id in active_ids {
        let Some(spec) = registry.get(agent_id.as_str()) else {
            continue;
        };
        let Some(skills_dir) = &spec.skills_dir else {
            continue;
        };
        if !skills_dir.exists() {
            continue;
        }
        scan_agent_dir(engine, &manifest, spec, skills_dir, &mut candidates)?;
    }

    candidates.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(candidates)
}

fn scan_agent_dir(
    engine: &SsotEngine,
    manifest: &Manifest,
    spec: &AgentSpec,
    skills_dir: &Path,
    out: &mut Vec<IntakeCandidate>,
) -> Result<(), AbsorbError> {
    for entry_res in
        std::fs::read_dir(skills_dir).map_err(|source| AbsorbError::io(skills_dir, source))?
    {
        let entry = entry_res.map_err(|source| AbsorbError::io(skills_dir, source))?;
        let fname = entry.file_name().to_string_lossy().to_string();
        if AgentRegistry::is_ignored(spec, &fname) {
            continue;
        }
        let Ok(skill) = SkillName::new(fname) else {
            continue;
        };
        if let Some(candidate) = classify_candidate(engine, manifest, spec, &skill)? {
            out.push(candidate);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use skillloom_agent_registry::MockEnv;
    use tempfile::TempDir;

    use super::*;

    fn write_skill(dir: &Path, name: &str, body: &str) {
        std::fs::create_dir_all(dir).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: {name} desc\n---\n{body}\n"),
        )
        .unwrap_or_else(|e| panic!("{e}"));
    }

    #[test]
    fn scanner_classifies_new_identical_drift_and_skips_ignored_entries() {
        let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
        let home = tmp.path();

        // Hub has `same-skill` and `drift-skill`
        write_skill(&home.join(".agents/skills/same-skill"), "same-skill", "v1");
        write_skill(
            &home.join(".agents/skills/drift-skill"),
            "drift-skill",
            "hub v1",
        );

        // Claude has brand-new skill + incomplete dir without SKILL.md
        write_skill(
            &home.join(".claude/skills/fresh-skill"),
            "fresh-skill",
            "new",
        );
        std::fs::create_dir_all(home.join(".claude/skills/incomplete-dir"))
            .unwrap_or_else(|e| panic!("{e}"));

        // Codex has identical copy + .system (ignored)
        write_skill(&home.join(".codex/skills/same-skill"), "same-skill", "v1");
        write_skill(&home.join(".codex/skills/.system"), "sys", "ignored");

        // CodeBuddy has drifted copy
        write_skill(
            &home.join(".codebuddy/skills/drift-skill"),
            "drift-skill",
            "agent v2 modified",
        );

        let env = MockEnv::with_home(home);
        let reg = AgentRegistry::load(&env, None).unwrap_or_else(|e| panic!("{e}"));
        let engine = SsotEngine::new(reg).unwrap_or_else(|e| panic!("{e}"));

        let candidates = scan_candidates(&engine).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(candidates.len(), 3);

        let find = |id: &str| {
            candidates
                .iter()
                .find(|c| c.id == id)
                .unwrap_or_else(|| panic!("missing candidate {id}"))
        };

        assert!(matches!(
            find("claude/fresh-skill").classification,
            IntakeClassification::NewSkill
        ));
        assert!(matches!(
            find("codex/same-skill").classification,
            IntakeClassification::IdenticalDuplicate
        ));
        match &find("codebuddy/drift-skill").classification {
            IntakeClassification::DriftConflict { diff } => {
                assert!(!diff.identical);
                assert_eq!(diff.files.len(), 1);
            }
            other => panic!("expected DriftConflict, got {other:?}"),
        }
    }
}
