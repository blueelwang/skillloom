use std::fs;
use std::path::Path;

use chrono::{Duration, Utc};
use skillloom_agent_registry::{AgentId, AgentRegistry, MockEnv};
use skillloom_context_hygiene::{AuditOptions, HygieneService};
use skillloom_package_lifecycle::{InstallOptions, InstallSource, PackageManager};
use skillloom_ssot_engine::{SkillName, SsotEngine};
use tempfile::TempDir;

fn write_skill(dir: &Path, name: &str, desc: &str) {
    fs::create_dir_all(dir).unwrap_or_else(|e| panic!("{e}"));
    fs::write(
        dir.join("SKILL.md"),
        format!("---\nname: {name}\ndescription: {desc}\n---\n# {name}\nBody content.\n"),
    )
    .unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn audit_computes_token_budgets_and_detects_stale_and_heavy_skills() {
    let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
    let home = tmp.path();

    fs::create_dir_all(home.join(".claude/skills")).unwrap_or_else(|e| panic!("{e}"));
    fs::create_dir_all(home.join(".qoder")).unwrap_or_else(|e| panic!("{e}"));
    fs::create_dir_all(home.join(".agents/skills")).unwrap_or_else(|e| panic!("{e}"));

    // 1. Active short skill (used 2 days ago in Qoder)
    let active_src = tmp.path().join("src/active-skill");
    write_skill(&active_src, "active-skill", "Short active skill.");

    // 2. Stale heavy skill (last used 60 days ago in Qoder, long description >= 100 tokens)
    let stale_src = tmp.path().join("src/stale-heavy");
    let long_desc = "Very verbose trigger description with lots of redundant keywords. ".repeat(15);
    write_skill(&stale_src, "stale-heavy", &long_desc);

    let recent_ms = (Utc::now() - Duration::days(2)).timestamp_millis();
    let old_ms = (Utc::now() - Duration::days(60)).timestamp_millis();
    fs::write(
        home.join(".qoder/skill-usage.json"),
        format!(
            r#"{{"active-skill":{{"usageCount":12,"lastUsedAt":{recent_ms}}},"stale-heavy":{{"usageCount":1,"lastUsedAt":{old_ms}}}}}"#
        ),
    )
    .unwrap_or_else(|e| panic!("{e}"));

    let env = MockEnv::with_home(home);
    let reg = AgentRegistry::load(&env, None).unwrap_or_else(|e| panic!("{e}"));
    let pm = PackageManager::new(SsotEngine::new(reg).unwrap_or_else(|e| panic!("{e}")));
    let claude = AgentId::new("claude").unwrap_or_else(|e| panic!("{e}"));

    for src in [&active_src, &stale_src] {
        pm.install(
            &InstallSource::LocalDir { path: src.clone() },
            InstallOptions {
                target_agents: vec![claude.clone()],
                ..InstallOptions::default()
            },
        )
        .unwrap_or_else(|e| panic!("{e}"));
    }

    let hygiene = HygieneService::new(pm);
    let report = hygiene
        .audit(AuditOptions {
            stale_days: 30,
            heavy_token_threshold: 100,
        })
        .unwrap_or_else(|e| panic!("{e}"));

    assert_eq!(report.total_hub_skills, 2);
    assert_eq!(report.stale_skill_count, 1);
    assert_eq!(report.heavy_skill_count, 1);

    // Sorted by startup_tokens desc -> stale-heavy first
    assert_eq!(report.skills[0].skill.as_str(), "stale-heavy");
    assert!(report.skills[0].is_stale);
    assert!(report.skills[0].is_heavy);
    assert!(report.skills[0].inactive_days >= 59);

    assert_eq!(report.skills[1].skill.as_str(), "active-skill");
    assert!(!report.skills[1].is_stale);
    assert!(!report.skills[1].is_heavy);

    let claude_budget = report
        .agent_budgets
        .iter()
        .find(|b| b.agent.as_str() == "claude")
        .unwrap_or_else(|| panic!("claude budget missing"));
    assert_eq!(claude_budget.loaded_skill_count, 2);
    assert_eq!(claude_budget.stale_skill_count, 1);
    assert_eq!(
        claude_budget.reclaimable_tokens,
        report.skills[0].startup_tokens
    );
}

#[test]
fn archive_and_restore_work_for_both_hub_and_dev_skills() {
    let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
    let home = tmp.path();

    fs::create_dir_all(home.join(".claude/skills")).unwrap_or_else(|e| panic!("{e}"));
    fs::create_dir_all(home.join(".agents/skills")).unwrap_or_else(|e| panic!("{e}"));

    let hub_src = tmp.path().join("src/old-hub-skill");
    write_skill(&hub_src, "old-hub-skill", "An old hub skill.");

    let dev_src = home.join("dev/skills/my-dev-skill");
    write_skill(&dev_src, "my-dev-skill", "A dev skill.");

    let env = MockEnv::with_home(home);
    let reg = AgentRegistry::load(&env, None).unwrap_or_else(|e| panic!("{e}"));
    let pm = PackageManager::new(SsotEngine::new(reg).unwrap_or_else(|e| panic!("{e}")));
    let claude = AgentId::new("claude").unwrap_or_else(|e| panic!("{e}"));

    pm.install(
        &InstallSource::LocalDir { path: hub_src },
        InstallOptions {
            target_agents: vec![claude.clone()],
            ..InstallOptions::default()
        },
    )
    .unwrap_or_else(|e| panic!("{e}"));

    pm.install(
        &InstallSource::LocalDir {
            path: dev_src.clone(),
        },
        InstallOptions {
            target_agents: vec![claude.clone()],
            link_as_dev: true,
            ..InstallOptions::default()
        },
    )
    .unwrap_or_else(|e| panic!("{e}"));

    let hygiene = HygieneService::new(pm);
    let hub_name = SkillName::new("old-hub-skill").unwrap_or_else(|e| panic!("{e}"));
    let dev_name = SkillName::new("my-dev-skill").unwrap_or_else(|e| panic!("{e}"));

    // 1. Archive Hub skill -> Hub & Claude link gone, appears in list_archived
    let arch_hub = hygiene.archive(&hub_name).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(arch_hub.detached_agents, vec![claude.clone()]);
    assert!(!home.join(".agents/skills/old-hub-skill").exists());
    assert!(!home.join(".claude/skills/old-hub-skill").exists());

    // 2. Archive Dev skill -> Hub symlink & Claude link gone, dev_src UNTOUCHED!
    let arch_dev = hygiene.archive(&dev_name).unwrap_or_else(|e| panic!("{e}"));
    assert!(arch_dev.preserved_dev_source.is_some());
    assert!(dev_src.join("SKILL.md").exists());
    assert!(!home.join(".agents/skills/my-dev-skill").exists());
    assert!(!home.join(".claude/skills/my-dev-skill").exists());

    let archived = hygiene.list_archived().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(archived.len(), 2);

    // 3. Restore both -> Hub & Claude links come right back!
    let rest_hub = hygiene.restore(&hub_name).unwrap_or_else(|e| panic!("{e}"));
    assert!(!rest_hub.restored_as_dev);
    assert_eq!(rest_hub.restored_agents, vec![claude.clone()]);
    assert!(home.join(".agents/skills/old-hub-skill/SKILL.md").exists());
    assert!(home.join(".claude/skills/old-hub-skill").is_symlink());

    let rest_dev = hygiene.restore(&dev_name).unwrap_or_else(|e| panic!("{e}"));
    assert!(rest_dev.restored_as_dev);
    assert_eq!(rest_dev.restored_agents, vec![claude]);
    assert!(home.join(".agents/skills/my-dev-skill").is_symlink());
    assert!(home.join(".claude/skills/my-dev-skill").is_symlink());
    assert!(
        hygiene
            .list_archived()
            .unwrap_or_else(|e| panic!("{e}"))
            .is_empty()
    );
}
