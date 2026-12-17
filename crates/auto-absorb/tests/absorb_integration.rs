use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use skillloom_agent_registry::{AgentId, AgentRegistry, MockEnv};
use skillloom_auto_absorb::{
    AbsorbDecision, AbsorbError, AbsorbPolicy, AbsorbService, IntakeClassification, WatchConfig,
    WatchEvent,
};
use skillloom_ssot_engine::SsotEngine;
use tempfile::TempDir;

fn write_skill(dir: &Path, name: &str, body: &str) {
    fs::create_dir_all(dir).unwrap_or_else(|e| panic!("{e}"));
    fs::write(
        dir.join("SKILL.md"),
        format!("---\nname: {name}\ndescription: Test skill {name}\n---\n{body}\n"),
    )
    .unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn all_six_absorb_decisions_work_and_are_reversible_via_undo() {
    let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
    let home = tmp.path();

    fs::create_dir_all(home.join(".agents/skills")).unwrap_or_else(|e| panic!("{e}"));
    fs::create_dir_all(home.join(".claude/skills")).unwrap_or_else(|e| panic!("{e}"));
    fs::create_dir_all(home.join(".codebuddy/skills")).unwrap_or_else(|e| panic!("{e}"));
    fs::create_dir_all(home.join(".codex/skills")).unwrap_or_else(|e| panic!("{e}"));
    fs::create_dir_all(home.join(".workbuddy/skills")).unwrap_or_else(|e| panic!("{e}"));

    // Seed Hub skills
    write_skill(
        &home.join(".agents/skills/dup-skill"),
        "dup-skill",
        "same v1",
    );
    write_skill(&home.join(".agents/skills/drift-a"), "drift-a", "hub v1");
    write_skill(&home.join(".agents/skills/drift-b"), "drift-b", "hub v1");
    write_skill(
        &home.join(".agents/skills/find-skills"),
        "find-skills",
        "hub upstream",
    );

    // Incoming candidates across agents
    write_skill(&home.join(".claude/skills/brand-new"), "brand-new", "fresh");
    write_skill(
        &home.join(".codex/skills/codex-new"),
        "codex-new",
        "fresh codex",
    );
    write_skill(
        &home.join(".codex/skills/dup-skill"),
        "dup-skill",
        "same v1",
    );
    write_skill(
        &home.join(".claude/skills/drift-a"),
        "drift-a",
        "incoming v2",
    );
    write_skill(
        &home.join(".codebuddy/skills/drift-b"),
        "drift-b",
        "incoming stale",
    );
    write_skill(
        &home.join(".workbuddy/skills/wb-local"),
        "wb-local",
        "exclusive",
    );
    write_skill(
        &home.join(".workbuddy/skills/find-skills"),
        "find-skills",
        "wb zh",
    );

    let env = MockEnv::with_home(home);
    let reg = AgentRegistry::load(&env, None).unwrap_or_else(|e| panic!("{e}"));
    let svc = AbsorbService::new(SsotEngine::new(reg).unwrap_or_else(|e| panic!("{e}")));

    let pending = svc.scan_and_refresh().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(pending.len(), 7);

    // Incompatible decision must be rejected cleanly
    let bad = svc.resolve("claude/brand-new", AbsorbDecision::Deduplicate);
    assert!(matches!(bad, Err(AbsorbError::IncompatibleDecision { .. })));

    // 1. AbsorbNew from DedicatedDir (claude) + also link codebuddy -> reversible via undo
    let codebuddy = AgentId::new("codebuddy").unwrap_or_else(|e| panic!("{e}"));
    svc.resolve(
        "claude/brand-new",
        AbsorbDecision::AbsorbNew {
            also_link_agents: vec![codebuddy],
        },
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert!(home.join(".agents/skills/brand-new/SKILL.md").exists());
    assert!(home.join(".claude/skills/brand-new").is_symlink());
    assert!(home.join(".codebuddy/skills/brand-new").is_symlink());

    svc.engine().undo(None).unwrap_or_else(|e| panic!("{e}"));
    assert!(!home.join(".agents/skills/brand-new").exists());
    assert!(!home.join(".claude/skills/brand-new").is_symlink());
    assert!(home.join(".claude/skills/brand-new/SKILL.md").exists());
    assert!(!home.join(".codebuddy/skills/brand-new").exists());

    // 2. AbsorbNew from NativeHub (codex) -> moves to Hub, leaves ~/.codex/skills clean (no redundant symlink!)
    svc.resolve(
        "codex/codex-new",
        AbsorbDecision::AbsorbNew {
            also_link_agents: vec![],
        },
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert!(home.join(".agents/skills/codex-new/SKILL.md").exists());
    assert!(!home.join(".codex/skills/codex-new").exists());

    // 3. Deduplicate on NativeHub (codex/dup-skill) -> backs up & cleans shadow
    svc.resolve("codex/dup-skill", AbsorbDecision::Deduplicate)
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(!home.join(".codex/skills/dup-skill").exists());

    // 4. OverwriteHub on DriftConflict (claude/drift-a) -> Hub gets incoming v2, claude symlinked, undo restores hub v1
    let hub_drift_a = home.join(".agents/skills/drift-a");
    let old_hub_hash = SsotEngine::hash_dir(&hub_drift_a).unwrap_or_else(|e| panic!("{e}"));
    svc.resolve("claude/drift-a", AbsorbDecision::OverwriteHub)
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(home.join(".claude/skills/drift-a").is_symlink());
    assert!(
        fs::read_to_string(hub_drift_a.join("SKILL.md"))
            .unwrap_or_else(|e| panic!("{e}"))
            .contains("incoming v2")
    );
    svc.engine().undo(None).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        SsotEngine::hash_dir(&hub_drift_a).unwrap_or_else(|e| panic!("{e}")),
        old_hub_hash
    );
    assert!(!home.join(".claude/skills/drift-a").is_symlink());

    // 5. KeepHub on DriftConflict (codebuddy/drift-b) -> Hub unchanged, codebuddy symlinked
    svc.resolve("codebuddy/drift-b", AbsorbDecision::KeepHub)
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(home.join(".codebuddy/skills/drift-b").is_symlink());
    assert!(
        fs::read_to_string(home.join(".agents/skills/drift-b/SKILL.md"))
            .unwrap_or_else(|e| panic!("{e}"))
            .contains("hub v1")
    );

    // 6. KeepLocalOnly & MarkLocalOverride persist in manifest so future scans skip them
    svc.resolve("workbuddy/wb-local", AbsorbDecision::KeepLocalOnly)
        .unwrap_or_else(|e| panic!("{e}"));
    svc.resolve("workbuddy/find-skills", AbsorbDecision::MarkLocalOverride)
        .unwrap_or_else(|e| panic!("{e}"));

    let remaining = svc.scan_and_refresh().unwrap_or_else(|e| panic!("{e}"));
    let rem_ids: Vec<&str> = remaining.iter().map(|c| c.id.as_str()).collect();
    assert!(!rem_ids.contains(&"workbuddy/wb-local"));
    assert!(!rem_ids.contains(&"workbuddy/find-skills"));
    assert!(!rem_ids.contains(&"codex/codex-new"));
    assert!(!rem_ids.contains(&"codex/dup-skill"));
    assert!(!rem_ids.contains(&"codebuddy/drift-b"));
}

#[test]
fn live_watcher_safe_notify_detects_new_skill_after_debounce() {
    let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
    let home = tmp.path();
    fs::create_dir_all(home.join(".claude/skills")).unwrap_or_else(|e| panic!("{e}"));
    fs::create_dir_all(home.join(".agents/skills")).unwrap_or_else(|e| panic!("{e}"));

    let env = MockEnv::with_home(home);
    let reg = AgentRegistry::load(&env, None).unwrap_or_else(|e| panic!("{e}"));
    let svc = AbsorbService::new(SsotEngine::new(reg).unwrap_or_else(|e| panic!("{e}")));

    let (handle, rx) = svc
        .start_watcher(WatchConfig {
            policy: AbsorbPolicy::SafeNotify,
            debounce: Duration::from_millis(120),
        })
        .unwrap_or_else(|e| panic!("{e}"));

    // Simulate Claude installing a skill directly into ~/.claude/skills/live-new
    write_skill(&home.join(".claude/skills/live-new"), "live-new", "# Live!");

    let deadline = Instant::now() + Duration::from_secs(4);
    let mut detected = None;
    while Instant::now() < deadline {
        if let Ok(ev) = rx.recv_timeout(Duration::from_millis(200))
            && let WatchEvent::CandidateDetected { candidate } = ev
            && candidate.id == "claude/live-new"
        {
            detected = Some(candidate);
            break;
        }
    }

    handle.stop();

    let cand = detected.unwrap_or_else(|| panic!("expected CandidateDetected for claude/live-new"));
    assert!(matches!(
        cand.classification,
        IntakeClassification::NewSkill
    ));
    // SafeNotify must NOT move the skill automatically
    assert!(!home.join(".agents/skills/live-new").exists());
    assert!(
        svc.list_pending()
            .unwrap_or_else(|e| panic!("{e}"))
            .iter()
            .any(|c| c.id == "claude/live-new")
    );
}

#[test]
fn live_watcher_auto_safe_absorbs_new_skill_but_pauses_on_drift_conflict() {
    let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
    let home = tmp.path();
    fs::create_dir_all(home.join(".claude/skills")).unwrap_or_else(|e| panic!("{e}"));
    fs::create_dir_all(home.join(".agents/skills")).unwrap_or_else(|e| panic!("{e}"));
    write_skill(
        &home.join(".agents/skills/existing-skill"),
        "existing-skill",
        "# Canonical Hub v1",
    );

    let env = MockEnv::with_home(home);
    let reg = AgentRegistry::load(&env, None).unwrap_or_else(|e| panic!("{e}"));
    let svc = AbsorbService::new(SsotEngine::new(reg).unwrap_or_else(|e| panic!("{e}")));

    let (handle, rx) = svc
        .start_watcher(WatchConfig {
            policy: AbsorbPolicy::AutoSafe,
            debounce: Duration::from_millis(120),
        })
        .unwrap_or_else(|e| panic!("{e}"));

    // Drop 1: Brand-new skill -> must auto-absorb into Hub + symlink back!
    write_skill(
        &home.join(".claude/skills/auto-new"),
        "auto-new",
        "# Auto absorbed!",
    );
    // Drop 2: Drifted conflicting skill -> MUST NOT overwrite Hub; must emit CandidateDetected!
    write_skill(
        &home.join(".claude/skills/existing-skill"),
        "existing-skill",
        "# Conflicting v2 from claude",
    );

    let deadline = Instant::now() + Duration::from_secs(4);
    let mut saw_auto_absorbed = false;
    let mut saw_conflict_detected = false;
    while Instant::now() < deadline && (!saw_auto_absorbed || !saw_conflict_detected) {
        if let Ok(ev) = rx.recv_timeout(Duration::from_millis(200)) {
            match ev {
                WatchEvent::AutoAbsorbed { candidate, .. } if candidate.id == "claude/auto-new" => {
                    saw_auto_absorbed = true;
                }
                WatchEvent::CandidateDetected { candidate }
                    if candidate.id == "claude/existing-skill"
                        && matches!(
                            candidate.classification,
                            IntakeClassification::DriftConflict { .. }
                        ) =>
                {
                    saw_conflict_detected = true;
                }
                _ => {}
            }
        }
    }

    handle.stop();

    assert!(
        saw_auto_absorbed,
        "expected AutoAbsorbed for claude/auto-new"
    );
    assert!(
        saw_conflict_detected,
        "expected CandidateDetected(DriftConflict) for claude/existing-skill"
    );

    // Verify filesystem invariants
    assert!(home.join(".agents/skills/auto-new/SKILL.md").exists());
    assert!(home.join(".claude/skills/auto-new").is_symlink());
    // Hub's existing-skill must remain untouched!
    let hub_existing = fs::read_to_string(home.join(".agents/skills/existing-skill/SKILL.md"))
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(hub_existing.contains("Canonical Hub v1"));
}

#[test]
fn live_watcher_hub_inplace_edit_via_symlink_syncs_copy_agents_and_is_undoable() {
    use skillloom_agent_registry::SyncMode;
    use skillloom_ssot_engine::{Manifest, SkillName, SyncOptions, TargetPolicy};

    let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
    let home = tmp.path();

    // Hub has `shared-skill` v1
    let hub_skill = home.join(".agents/skills/shared-skill");
    write_skill(&hub_skill, "shared-skill", "# Shared v1");
    fs::create_dir_all(home.join(".workbuddy/skills")).unwrap_or_else(|e| panic!("{e}"));
    fs::create_dir_all(home.join(".kiro/skills")).unwrap_or_else(|e| panic!("{e}"));

    let env = MockEnv::with_home(home);
    let reg = AgentRegistry::load(&env, None).unwrap_or_else(|e| panic!("{e}"));
    let engine = SsotEngine::new(reg).unwrap_or_else(|e| panic!("{e}"));

    // WorkBuddy uses Symlink; Kiro uses Copy mode
    let skill_name = SkillName::new("shared-skill").unwrap_or_else(|e| panic!("{e}"));
    let mut manifest = Manifest::default();
    let mut wb_policy = TargetPolicy::default();
    wb_policy.skills.insert(skill_name.clone());
    manifest.targets.insert(
        AgentId::new("workbuddy").unwrap_or_else(|e| panic!("{e}")),
        wb_policy,
    );
    let mut kiro_policy = TargetPolicy::default();
    kiro_policy.skills.insert(skill_name.clone());
    kiro_policy.sync_mode_override = Some(SyncMode::Copy);
    manifest.targets.insert(
        AgentId::new("kiro").unwrap_or_else(|e| panic!("{e}")),
        kiro_policy,
    );
    engine
        .save_manifest(&manifest)
        .unwrap_or_else(|e| panic!("{e}"));
    engine
        .apply_sync(SyncOptions::default())
        .unwrap_or_else(|e| panic!("{e}"));

    let kiro_copy = home.join(".kiro/skills/shared-skill");
    let kiro_v1_hash = SsotEngine::hash_dir(&kiro_copy).unwrap_or_else(|e| panic!("{e}"));
    assert!(home.join(".workbuddy/skills/shared-skill").is_symlink());
    assert!(!kiro_copy.is_symlink());

    let svc = AbsorbService::new(engine);
    let (handle, rx) = svc
        .start_watcher(WatchConfig {
            policy: AbsorbPolicy::SafeNotify,
            debounce: Duration::from_millis(120),
        })
        .unwrap_or_else(|e| panic!("{e}"));

    // Scenario B: WorkBuddy writes v2 IN-PLACE through its symlink into ~/.agents/skills/shared-skill!
    fs::write(
        home.join(".workbuddy/skills/shared-skill/SKILL.md"),
        "---\nname: shared-skill\ndescription: Updated by WorkBuddy\n---\n# Shared v2!\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));

    let deadline = Instant::now() + Duration::from_secs(4);
    let mut hub_event = None;
    while Instant::now() < deadline {
        if let Ok(ev) = rx.recv_timeout(Duration::from_millis(200))
            && let WatchEvent::HubUpdated {
                ref skill,
                ref synced_copy_agents,
                ..
            } = ev
            && skill.as_str() == "shared-skill"
            && synced_copy_agents.iter().any(|a| a.as_str() == "kiro")
        {
            hub_event = Some(ev);
            break;
        }
    }

    handle.stop();

    assert!(
        hub_event.is_some(),
        "expected WatchEvent::HubUpdated syncing kiro Copy agent"
    );

    // Kiro's Copy-mode directory must now match Hub v2!
    let hub_v2_hash = SsotEngine::hash_dir(&hub_skill).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        SsotEngine::hash_dir(&kiro_copy).unwrap_or_else(|e| panic!("{e}")),
        hub_v2_hash
    );

    // And the automatic copy sync is reversible via undo!
    svc.engine().undo(None).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        SsotEngine::hash_dir(&kiro_copy).unwrap_or_else(|e| panic!("{e}")),
        kiro_v1_hash
    );
}
