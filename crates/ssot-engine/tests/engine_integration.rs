use std::fs;
use std::path::Path;

use skillloom_agent_registry::{AgentId, AgentRegistry, MockEnv, SyncMode};
use skillloom_ssot_engine::{
    CellState, DiagnosticKind, Manifest, PromoteDestination, SkillName, SkillSource, SsotEngine,
    SyncOptions, TargetPolicy,
};
use tempfile::TempDir;

fn write_skill(dir: &Path, name: &str, body: &str) {
    fs::create_dir_all(dir).unwrap_or_else(|e| panic!("{e}"));
    fs::write(
        dir.join("SKILL.md"),
        format!("---\nname: {name}\ndescription: Test skill {name}\n---\n{body}\n"),
    )
    .unwrap_or_else(|e| panic!("{e}"));
}

#[cfg(unix)]
fn make_rel_symlink(target: &str, link: &Path) {
    if let Some(p) = link.parent() {
        fs::create_dir_all(p).unwrap_or_else(|e| panic!("{e}"));
    }
    std::os::unix::fs::symlink(target, link).unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn full_sync_doctor_status_and_byte_exact_undo() {
    let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
    let home = tmp.path();

    // 1. Setup dev skill, hub skill, and realistic multi-agent duplicates/shadows
    let dev_git = home.join("dev/skills/git-workflow");
    write_skill(&dev_git, "git-workflow", "# Canonical git workflow v2");

    let hub_find = home.join(".agents/skills/find-skills");
    write_skill(&hub_find, "find-skills", "# Upstream find-skills");

    let hub_orca = home.join(".agents/skills/orca-cli");
    write_skill(&hub_orca, "orca-cli", "# Orca CLI");

    // Claude has a drifted duplicate copy of git-workflow + Orca relative symlink
    let claude_git = home.join(".claude/skills/git-workflow");
    write_skill(&claude_git, "git-workflow", "# Old drifted claude copy v1");
    let claude_git_before_hash =
        SsotEngine::hash_dir(&claude_git).unwrap_or_else(|e| panic!("{e}"));

    #[cfg(unix)]
    make_rel_symlink(
        "../../.agents/skills/orca-cli",
        &home.join(".claude/skills/orca-cli"),
    );

    // Codex (NativeHub) has a shadowing copy of git-workflow + local-only skill + .system
    let codex_git = home.join(".codex/skills/git-workflow");
    write_skill(&codex_git, "git-workflow", "# Canonical git workflow v2");
    let codex_git_before_hash = SsotEngine::hash_dir(&codex_git).unwrap_or_else(|e| panic!("{e}"));
    write_skill(
        &home.join(".codex/skills/finance-local"),
        "finance-local",
        "# Codex only",
    );
    fs::create_dir_all(home.join(".codex/skills/.system")).unwrap_or_else(|e| panic!("{e}"));

    // WorkBuddy has an intentional local override for find-skills
    write_skill(
        &home.join(".workbuddy/skills/find-skills"),
        "find-skills",
        "# WorkBuddy localized override",
    );

    let env = MockEnv::with_home(home);
    let reg = AgentRegistry::load(&env, None).unwrap_or_else(|e| panic!("{e}"));
    let engine = SsotEngine::new(reg).unwrap_or_else(|e| panic!("{e}"));

    let mut manifest = Manifest::default();
    manifest.dev_roots.push(home.join("dev/skills"));
    manifest.dev_sources.insert(
        SkillName::new("git-workflow").unwrap_or_else(|e| panic!("{e}")),
        dev_git.clone(),
    );

    let mut claude_policy = TargetPolicy::default();
    claude_policy
        .skills
        .insert(SkillName::new("git-workflow").unwrap_or_else(|e| panic!("{e}")));
    manifest.targets.insert(
        AgentId::new("claude").unwrap_or_else(|e| panic!("{e}")),
        claude_policy,
    );

    let mut codex_policy = TargetPolicy::default();
    codex_policy
        .allow_local_only
        .insert(SkillName::new("finance-local").unwrap_or_else(|e| panic!("{e}")));
    manifest.targets.insert(
        AgentId::new("codex").unwrap_or_else(|e| panic!("{e}")),
        codex_policy,
    );

    let mut wb_policy = TargetPolicy::default();
    wb_policy
        .allow_local_override
        .insert(SkillName::new("find-skills").unwrap_or_else(|e| panic!("{e}")));
    manifest.targets.insert(
        AgentId::new("workbuddy").unwrap_or_else(|e| panic!("{e}")),
        wb_policy,
    );
    engine
        .save_manifest(&manifest)
        .unwrap_or_else(|e| panic!("{e}"));

    // 2. Doctor before sync must detect unmounted dev source
    let before_doc = engine.doctor().unwrap_or_else(|e| panic!("{e}"));
    assert!(!before_doc.is_healthy());
    assert!(before_doc.diagnostics.iter().any(|d| matches!(
        &d.detail,
        DiagnosticKind::UnmountedDevSource { skill, .. } if skill.as_str() == "git-workflow"
    )));

    // 3. Dry-run plan_sync must not mutate disk
    let opts = SyncOptions {
        replace_copies: true,
        clean_shadows: true,
    };
    let plan = engine.plan_sync(opts).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(plan.actions.len(), 3); // mount dev, replace claude copy, clean codex shadow
    assert!(!home.join(".agents/skills/git-workflow").exists());
    assert!(!claude_git.is_symlink());

    // 4. Apply sync
    let sync_res = engine.apply_sync(opts).unwrap_or_else(|e| panic!("{e}"));
    assert!(sync_res.tx_id.is_some());
    assert_eq!(sync_res.applied_actions.len(), 3);
    assert!(home.join(".agents/skills/git-workflow").is_symlink());
    assert!(claude_git.is_symlink());
    assert!(!codex_git.exists());
    // Unmanaged Orca relative symlink must remain untouched!
    #[cfg(unix)]
    assert_eq!(
        fs::read_link(home.join(".claude/skills/orca-cli")).unwrap_or_else(|e| panic!("{e}")),
        std::path::PathBuf::from("../../.agents/skills/orca-cli")
    );

    // 5. Doctor after sync must be completely healthy (0 errors, 0 warnings)
    let after_doc = engine.doctor().unwrap_or_else(|e| panic!("{e}"));
    assert!(
        after_doc.is_healthy(),
        "expected healthy report, got: {:#?}",
        after_doc.diagnostics
    );
    assert_eq!(after_doc.warning_count, 0);

    // 6. Status matrix check + JSON round-trip
    let matrix = engine.status().unwrap_or_else(|e| panic!("{e}"));
    let git_row = matrix
        .rows
        .iter()
        .find(|r| r.skill.as_str() == "git-workflow")
        .unwrap_or_else(|| panic!("git-workflow row missing"));
    assert_eq!(git_row.source, SkillSource::Dev);
    assert_eq!(
        git_row
            .cells
            .get(&AgentId::new("claude").unwrap_or_else(|e| panic!("{e}"))),
        Some(&CellState::Linked)
    );
    assert_eq!(
        git_row
            .cells
            .get(&AgentId::new("codex").unwrap_or_else(|e| panic!("{e}"))),
        Some(&CellState::Native)
    );

    let find_row = matrix
        .rows
        .iter()
        .find(|r| r.skill.as_str() == "find-skills")
        .unwrap_or_else(|| panic!("find-skills row missing"));
    assert_eq!(
        find_row
            .cells
            .get(&AgentId::new("workbuddy").unwrap_or_else(|e| panic!("{e}"))),
        Some(&CellState::LocalOverride)
    );

    let matrix_json = serde_json::to_string(&matrix).unwrap_or_else(|e| panic!("{e}"));
    assert!(matrix_json.contains("\"local_override\""));

    // 7. Undo restores exact byte-for-byte pre-sync state!
    let undo_res = engine.undo(None).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(Some(undo_res.tx_id), sync_res.tx_id);
    assert!(!home.join(".agents/skills/git-workflow").exists());
    assert!(!claude_git.is_symlink());
    assert_eq!(
        SsotEngine::hash_dir(&claude_git).unwrap_or_else(|e| panic!("{e}")),
        claude_git_before_hash
    );
    assert!(!codex_git.is_symlink());
    assert_eq!(
        SsotEngine::hash_dir(&codex_git).unwrap_or_else(|e| panic!("{e}")),
        codex_git_before_hash
    );
}

#[test]
fn copy_mode_detects_drift_repairs_on_sync_and_reverts_on_undo() {
    let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
    let home = tmp.path();

    let hub_skill = home.join(".agents/skills/sql-lint");
    write_skill(&hub_skill, "sql-lint", "# SQL Lint v2");
    let kiro_skill = home.join(".kiro/skills/sql-lint");
    write_skill(&kiro_skill, "sql-lint", "# SQL Lint v1 stale");
    let stale_hash = SsotEngine::hash_dir(&kiro_skill).unwrap_or_else(|e| panic!("{e}"));

    let env = MockEnv::with_home(home);
    let reg = AgentRegistry::load(&env, None).unwrap_or_else(|e| panic!("{e}"));
    let engine = SsotEngine::new(reg).unwrap_or_else(|e| panic!("{e}"));

    let mut manifest = Manifest::default();
    let mut kiro_policy = TargetPolicy::default();
    kiro_policy
        .skills
        .insert(SkillName::new("sql-lint").unwrap_or_else(|e| panic!("{e}")));
    kiro_policy.sync_mode_override = Some(SyncMode::Copy);
    manifest.targets.insert(
        AgentId::new("kiro").unwrap_or_else(|e| panic!("{e}")),
        kiro_policy,
    );
    engine
        .save_manifest(&manifest)
        .unwrap_or_else(|e| panic!("{e}"));

    let doc_before = engine.doctor().unwrap_or_else(|e| panic!("{e}"));
    assert!(doc_before.diagnostics.iter().any(|d| matches!(
        &d.detail,
        DiagnosticKind::CopyOutOfSync { skill, .. } if skill.as_str() == "sql-lint"
    )));

    let matrix_before = engine.status().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        matrix_before.rows[0]
            .cells
            .get(&AgentId::new("kiro").unwrap_or_else(|e| panic!("{e}"))),
        Some(&CellState::OutOfSync)
    );

    engine
        .apply_sync(SyncOptions::default())
        .unwrap_or_else(|e| panic!("{e}"));

    assert!(!kiro_skill.is_symlink());
    assert_eq!(
        SsotEngine::hash_dir(&kiro_skill).unwrap_or_else(|e| panic!("{e}")),
        SsotEngine::hash_dir(&hub_skill).unwrap_or_else(|e| panic!("{e}"))
    );
    let doc_after = engine.doctor().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(doc_after.error_count, 0);
    assert_eq!(doc_after.warning_count, 0);

    engine.undo(None).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        SsotEngine::hash_dir(&kiro_skill).unwrap_or_else(|e| panic!("{e}")),
        stale_hash
    );
}

#[test]
fn promote_to_hub_and_dev_are_fully_reversible_with_undo() {
    let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
    let home = tmp.path();

    let codex_local = home.join(".codex/skills/report-analyzer");
    write_skill(&codex_local, "report-analyzer", "# Financial analyzer");
    let wb_local = home.join(".workbuddy/skills/my-writer");
    write_skill(&wb_local, "my-writer", "# Writer skill");

    let env = MockEnv::with_home(home);
    let reg = AgentRegistry::load(&env, None).unwrap_or_else(|e| panic!("{e}"));
    let engine = SsotEngine::new(reg).unwrap_or_else(|e| panic!("{e}"));

    // Promote Codex (NativeHub) skill -> Hub
    let codex_id = AgentId::new("codex").unwrap_or_else(|e| panic!("{e}"));
    let report_skill = SkillName::new("report-analyzer").unwrap_or_else(|e| panic!("{e}"));
    engine
        .promote(&codex_id, &report_skill, PromoteDestination::Hub)
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(!codex_local.exists());
    assert!(
        home.join(".agents/skills/report-analyzer/SKILL.md")
            .exists()
    );

    // Promote WorkBuddy (DedicatedDir) skill -> Dev + Hub mount + symlink back
    let wb_id = AgentId::new("workbuddy").unwrap_or_else(|e| panic!("{e}"));
    let writer_skill = SkillName::new("my-writer").unwrap_or_else(|e| panic!("{e}"));
    let dev_root = home.join("dev/skills");
    engine
        .promote(
            &wb_id,
            &writer_skill,
            PromoteDestination::Dev {
                dev_root: dev_root.clone(),
            },
        )
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(dev_root.join("my-writer/SKILL.md").exists());
    assert!(home.join(".agents/skills/my-writer").is_symlink());
    assert!(wb_local.is_symlink());
    assert!(
        engine
            .doctor()
            .unwrap_or_else(|e| panic!("{e}"))
            .is_healthy()
    );

    // Undo WorkBuddy promote -> restored as real dir in workbuddy, removed from dev & hub
    engine.undo(None).unwrap_or_else(|e| panic!("{e}"));
    assert!(!wb_local.is_symlink());
    assert!(wb_local.join("SKILL.md").exists());
    assert!(!dev_root.join("my-writer").exists());
    assert!(!home.join(".agents/skills/my-writer").exists());

    // Undo Codex promote -> restored as real dir in codex
    engine.undo(None).unwrap_or_else(|e| panic!("{e}"));
    assert!(codex_local.join("SKILL.md").exists());
    assert!(!home.join(".agents/skills/report-analyzer").exists());
}

#[cfg(unix)]
#[test]
fn manually_symlinked_external_hub_skill_is_detected_as_dev_source() {
    let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
    let home = tmp.path();

    let dev_dir = home.join("dev/skills/mysql-ddl-checker");
    write_skill(&dev_dir, "mysql-ddl-checker", "# Custom local dev skill");
    let hub_dir = home.join(".agents/skills");
    fs::create_dir_all(&hub_dir).unwrap_or_else(|e| panic!("{e}"));
    std::os::unix::fs::symlink(&dev_dir, hub_dir.join("mysql-ddl-checker"))
        .unwrap_or_else(|e| panic!("{e}"));

    let env = MockEnv::with_home(home);
    let reg = AgentRegistry::load(&env, None).unwrap_or_else(|e| panic!("{e}"));
    let engine = SsotEngine::new(reg).unwrap_or_else(|e| panic!("{e}"));

    // Even with an empty manifest (not listed in dev_sources), status must classify it as Dev!
    let matrix = engine.status().unwrap_or_else(|e| panic!("{e}"));
    let row = matrix
        .rows
        .iter()
        .find(|r| r.skill.as_str() == "mysql-ddl-checker")
        .unwrap_or_else(|| panic!("mysql-ddl-checker row missing"));
    assert_eq!(row.source, SkillSource::Dev);
    assert!(!row.direct_dev);
}

#[cfg(unix)]
#[test]
fn custom_dev_root_direct_links_to_specific_agents_without_touching_hub() {
    let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
    let home = tmp.path();

    // Prepare installed agents: Claude (DedicatedDir), Codex & Qoder (NativeHub), Antigravity (HubOnly)
    fs::create_dir_all(home.join(".claude/skills")).unwrap_or_else(|e| panic!("{e}"));
    fs::create_dir_all(home.join(".codex/skills")).unwrap_or_else(|e| panic!("{e}"));
    fs::create_dir_all(home.join(".qoder/skills")).unwrap_or_else(|e| panic!("{e}"));
    fs::create_dir_all(home.join(".gemini/antigravity")).unwrap_or_else(|e| panic!("{e}"));

    // Custom dev skills folder with one real skill and one non-skill helper folder
    let custom_dev_root = home.join("workspace/my-dev-skills");
    let skill_dir = custom_dev_root.join("private-dev-skill");
    write_skill(&skill_dir, "private-dev-skill", "# Internal dev skill");
    fs::create_dir_all(custom_dev_root.join("notes-not-a-skill")).unwrap_or_else(|e| panic!("{e}"));

    let env = MockEnv::with_home(home);
    let reg = AgentRegistry::load(&env, None).unwrap_or_else(|e| panic!("{e}"));
    let engine = SsotEngine::new(reg).unwrap_or_else(|e| panic!("{e}"));

    // 1. Register custom dev root
    let roots = engine
        .add_dev_root(custom_dev_root.clone())
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(roots, vec![custom_dev_root.clone()]);

    let dev_skills = engine.list_dev_skills().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(dev_skills.len(), 1);
    assert_eq!(dev_skills[0].skill.as_str(), "private-dev-skill");
    assert!(!dev_skills[0].in_hub);
    assert!(dev_skills[0].linked_agents.is_empty());

    // 2. Link directly to claude (DedicatedDir) and codex (NativeHub), leaving qoder untouched
    let skill = SkillName::new("private-dev-skill").unwrap_or_else(|e| panic!("{e}"));
    let claude = AgentId::new("claude").unwrap_or_else(|e| panic!("{e}"));
    let codex = AgentId::new("codex").unwrap_or_else(|e| panic!("{e}"));
    let qoder = AgentId::new("qoder").unwrap_or_else(|e| panic!("{e}"));
    let agy = AgentId::new("antigravity").unwrap_or_else(|e| panic!("{e}"));

    // HubOnly agent must be rejected for direct linking
    assert!(
        engine
            .link_dev_skill(&skill, std::slice::from_ref(&agy))
            .is_err()
    );

    engine
        .link_dev_skill(&skill, &[claude.clone(), codex.clone()])
        .unwrap_or_else(|e| panic!("{e}"));

    // Crucially: NOT mounted in ~/.agents/skills/!
    assert!(
        home.join(".agents/skills/private-dev-skill")
            .symlink_metadata()
            .is_err(),
        "direct dev skill must NOT be linked into ~/.agents/skills/"
    );

    // Symlinks point directly to custom_dev_root/private-dev-skill
    let claude_link = home.join(".claude/skills/private-dev-skill");
    let codex_link = home.join(".codex/skills/private-dev-skill");
    let qoder_link = home.join(".qoder/skills/private-dev-skill");
    assert!(claude_link.is_symlink());
    assert!(codex_link.is_symlink());
    assert!(qoder_link.symlink_metadata().is_err());
    assert_eq!(
        fs::read_link(&claude_link).unwrap_or_else(|e| panic!("{e}")),
        skill_dir
    );
    assert_eq!(
        fs::read_link(&codex_link).unwrap_or_else(|e| panic!("{e}")),
        skill_dir
    );

    // 3. Status matrix shows direct_dev = true, Linked for claude & codex, Absent for qoder & antigravity
    let matrix = engine.status().unwrap_or_else(|e| panic!("{e}"));
    let row = matrix
        .rows
        .iter()
        .find(|r| r.skill == skill)
        .unwrap_or_else(|| panic!("private-dev-skill row missing"));
    assert_eq!(row.source, SkillSource::Dev);
    assert!(row.direct_dev);
    assert_eq!(row.dev_path.as_deref(), Some(skill_dir.as_path()));
    assert_eq!(row.cells.get(&claude), Some(&CellState::Linked));
    assert_eq!(row.cells.get(&codex), Some(&CellState::Linked));
    assert_eq!(row.cells.get(&qoder), Some(&CellState::Absent));
    assert_eq!(row.cells.get(&agy), Some(&CellState::Absent));

    // 4. Doctor must report completely healthy (no NativeHubShadow, no UnmountedDevSource)
    let doc = engine.doctor().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        doc.error_count, 0,
        "unexpected errors: {:?}",
        doc.diagnostics
    );
    assert_eq!(
        doc.warning_count, 0,
        "unexpected warnings: {:?}",
        doc.diagnostics
    );

    // 5. Removing codex symlink is detected by doctor and repaired by sync (still without touching Hub)
    fs::remove_file(&codex_link).unwrap_or_else(|e| panic!("{e}"));
    let doc_missing = engine.doctor().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(doc_missing.error_count, 1);

    engine
        .apply_sync(SyncOptions::default())
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(codex_link.is_symlink());
    assert_eq!(
        fs::read_link(&codex_link).unwrap_or_else(|e| panic!("{e}")),
        skill_dir
    );
    assert!(
        home.join(".agents/skills/private-dev-skill")
            .symlink_metadata()
            .is_err()
    );

    // 6. Unlink from codex leaves claude & dev source intact, and is undoable
    engine
        .unlink_dev_skill(&skill, std::slice::from_ref(&codex))
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(codex_link.symlink_metadata().is_err());
    assert!(claude_link.is_symlink());
    assert!(skill_dir.join("SKILL.md").exists());

    engine.undo(None).unwrap_or_else(|e| panic!("{e}"));
    assert!(codex_link.is_symlink());

    // 7. Mount direct dev skill to Hub (~/.agents/skills/) -> Antigravity becomes Native,
    //    redundant codex direct link is cleaned, claude repointed to hub, doctor stays healthy.
    engine
        .mount_dev_skill_to_hub(&skill)
        .unwrap_or_else(|e| panic!("{e}"));
    let hub_link = home.join(".agents/skills/private-dev-skill");
    assert!(hub_link.is_symlink());
    assert!(codex_link.symlink_metadata().is_err());
    assert_eq!(
        fs::read_link(&claude_link).unwrap_or_else(|e| panic!("{e}")),
        hub_link
    );
    let matrix_mounted = engine.status().unwrap_or_else(|e| panic!("{e}"));
    let row_m = matrix_mounted
        .rows
        .iter()
        .find(|r| r.skill == skill)
        .unwrap_or_else(|| panic!("row missing"));
    assert!(!row_m.direct_dev);
    assert_eq!(row_m.cells.get(&agy), Some(&CellState::Native));
    assert_eq!(row_m.cells.get(&claude), Some(&CellState::Linked));
    let doc_m = engine.doctor().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(doc_m.error_count, 0, "errors: {:?}", doc_m.diagnostics);
    assert_eq!(doc_m.warning_count, 0, "warnings: {:?}", doc_m.diagnostics);

    // 8. Unmount back to direct mode -> hub link removed, claude repointed directly to dev source,
    //    source code preserved, Antigravity returns to Absent, doctor stays healthy.
    engine
        .unmount_dev_skill_from_hub(&skill)
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(hub_link.symlink_metadata().is_err());
    assert!(skill_dir.join("SKILL.md").exists());
    assert_eq!(
        fs::read_link(&claude_link).unwrap_or_else(|e| panic!("{e}")),
        skill_dir
    );
    let matrix_unmounted = engine.status().unwrap_or_else(|e| panic!("{e}"));
    let row_u = matrix_unmounted
        .rows
        .iter()
        .find(|r| r.skill == skill)
        .unwrap_or_else(|| panic!("row missing"));
    assert!(row_u.direct_dev);
    assert_eq!(row_u.cells.get(&agy), Some(&CellState::Absent));
    assert_eq!(row_u.cells.get(&claude), Some(&CellState::Linked));
    let doc_u = engine.doctor().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(doc_u.error_count, 0, "errors: {:?}", doc_u.diagnostics);
    assert_eq!(doc_u.warning_count, 0, "warnings: {:?}", doc_u.diagnostics);
}
