use std::fs::{self, File};
use std::io::Write as _;
use std::path::Path;
use std::process::Command;

use skillloom_agent_registry::{AgentId, AgentRegistry, MockEnv};
use skillloom_package_lifecycle::{
    ConfigRefKind, InstallOptions, InstallSource, LifecycleError, PackageManager, UninstallOptions,
    UpdateStatus,
};
use skillloom_ssot_engine::{SkillName, SsotEngine};
use tempfile::TempDir;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

fn git_cmd(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "SkillLoom Test")
        .env("GIT_AUTHOR_EMAIL", "test@skillloom.dev")
        .env("GIT_COMMITTER_NAME", "SkillLoom Test")
        .env("GIT_COMMITTER_EMAIL", "test@skillloom.dev")
        .output()
        .unwrap_or_else(|e| panic!("git exec failed: {e}"));
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn init_local_skill_repo(repo_dir: &Path) {
    fs::create_dir_all(repo_dir.join("skills/alpha")).unwrap_or_else(|e| panic!("{e}"));
    fs::create_dir_all(repo_dir.join("skills/beta")).unwrap_or_else(|e| panic!("{e}"));
    fs::write(
        repo_dir.join("skills/alpha/SKILL.md"),
        "---\nname: alpha\ndescription: Alpha v1\n---\n# Alpha v1\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    fs::write(
        repo_dir.join("skills/beta/SKILL.md"),
        "---\nname: beta\ndescription: Beta v1\n---\n# Beta v1\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));

    git_cmd(repo_dir, &["init", "-b", "main"]);
    git_cmd(repo_dir, &["add", "."]);
    git_cmd(repo_dir, &["commit", "-m", "v1"]);
}

#[test]
fn offline_git_monorepo_install_check_update_and_undo() {
    let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
    let home = tmp.path().join("home");
    let repo_dir = tmp.path().join("remote-repo");
    fs::create_dir_all(home.join(".claude/skills")).unwrap_or_else(|e| panic!("{e}"));
    fs::create_dir_all(home.join(".codex/skills")).unwrap_or_else(|e| panic!("{e}"));
    init_local_skill_repo(&repo_dir);

    let env = MockEnv::with_home(&home);
    let reg = AgentRegistry::load(&env, None).unwrap_or_else(|e| panic!("{e}"));
    let engine = SsotEngine::new(reg).unwrap_or_else(|e| panic!("{e}"));
    let pm = PackageManager::new(engine);

    let repo_url = format!("file://{}", repo_dir.display());
    let source = PackageManager::parse_source(&repo_url).unwrap_or_else(|e| panic!("{e}"));
    let alpha = SkillName::new("alpha").unwrap_or_else(|e| panic!("{e}"));
    let claude = AgentId::new("claude").unwrap_or_else(|e| panic!("{e}"));

    // 1. Install only `alpha` from monorepo and link to Claude
    let res = pm
        .install(
            &source,
            InstallOptions {
                select_skills: vec![alpha.clone()],
                target_agents: vec![claude.clone()],
                link_as_dev: false,
                force: false,
            },
        )
        .unwrap_or_else(|e| panic!("{e}"));

    assert_eq!(res.installed.len(), 1);
    assert_eq!(res.installed[0].skill, alpha);
    assert!(res.installed[0].commit_sha.is_some());
    assert!(home.join(".agents/skills/alpha/SKILL.md").exists());
    assert!(!home.join(".agents/skills/beta").exists());
    assert!(home.join(".claude/skills/alpha").is_symlink());
    let v1_hash = res.installed[0].content_hash.clone();

    // 2. Duplicate install without force must be rejected
    let dup = pm.install(
        &source,
        InstallOptions {
            select_skills: vec![alpha.clone()],
            ..InstallOptions::default()
        },
    );
    assert!(matches!(dup, Err(LifecycleError::AlreadyInstalled(_))));

    // 3. Before upstream changes, check_updates reports UpToDate
    let checks_v1 = pm
        .check_updates(Some(std::slice::from_ref(&alpha)))
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(checks_v1[0].result, UpdateStatus::UpToDate { .. }));

    // 4. Commit v2 to local git repo -> check_updates reports UpdateAvailable
    fs::write(
        repo_dir.join("skills/alpha/SKILL.md"),
        "---\nname: alpha\ndescription: Alpha v2\n---\n# Alpha v2 updated!\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    git_cmd(&repo_dir, &["add", "."]);
    git_cmd(&repo_dir, &["commit", "-m", "v2"]);

    let checks_v2 = pm
        .check_updates(Some(std::slice::from_ref(&alpha)))
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(
        checks_v2[0].result,
        UpdateStatus::UpdateAvailable { .. }
    ));

    // 5. Update -> Hub gets v2, lockfile updated
    let upd = pm.update(&alpha).unwrap_or_else(|e| panic!("{e}"));
    assert_ne!(upd.installed[0].content_hash, v1_hash);
    let hub_md = fs::read_to_string(home.join(".agents/skills/alpha/SKILL.md"))
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(hub_md.contains("Alpha v2 updated!"));

    // 6. Undo update -> Hub and lockfile cleanly restored to v1!
    pm.engine().undo(None).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        SsotEngine::hash_dir(&home.join(".agents/skills/alpha")).unwrap_or_else(|e| panic!("{e}")),
        v1_hash
    );
    let checks_after_undo = pm
        .check_updates(Some(std::slice::from_ref(&alpha)))
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(
        checks_after_undo[0].result,
        UpdateStatus::UpdateAvailable { .. }
    ));
}

#[test]
fn ref_counted_uninstall_detach_dev_protection_and_side_effect_audit() {
    let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
    let home = tmp.path().join("home");
    fs::create_dir_all(home.join(".claude/skills")).unwrap_or_else(|e| panic!("{e}"));
    fs::create_dir_all(home.join(".codebuddy/skills")).unwrap_or_else(|e| panic!("{e}"));
    fs::create_dir_all(home.join(".codex/skills")).unwrap_or_else(|e| panic!("{e}"));

    // Seed hook & AGENTS.md side-effect references
    fs::write(
        home.join(".claude/settings.json"),
        r#"{ "command": "bash \"/Users/test/.claude/skills/my-dev-skill/scripts/guard.sh\"" }"#,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    fs::write(
        home.join(".codex/AGENTS.md"),
        "<!-- BEGIN my-dev-skill -->\nUse `/Users/test/.agents/skills/my-dev-skill/SKILL.md`\n<!-- END my-dev-skill -->\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));

    // Create a local dev skill and a .skill zip archive
    let dev_skill_dir = home.join("dev/skills/my-dev-skill");
    fs::create_dir_all(&dev_skill_dir).unwrap_or_else(|e| panic!("{e}"));
    fs::write(dev_skill_dir.join("SKILL.md"), "# My Dev Skill\n").unwrap_or_else(|e| panic!("{e}"));

    let archive_path = tmp.path().join("packed.skill");
    {
        let file = File::create(&archive_path).unwrap_or_else(|e| panic!("{e}"));
        let mut w = ZipWriter::new(file);
        w.start_file("zip-skill/SKILL.md", SimpleFileOptions::default())
            .unwrap_or_else(|e| panic!("{e}"));
        w.write_all(b"# Packed Zip Skill\n")
            .unwrap_or_else(|e| panic!("{e}"));
        w.finish().unwrap_or_else(|e| panic!("{e}"));
    }

    let env = MockEnv::with_home(&home);
    let reg = AgentRegistry::load(&env, None).unwrap_or_else(|e| panic!("{e}"));
    let pm = PackageManager::new(SsotEngine::new(reg).unwrap_or_else(|e| panic!("{e}")));

    let claude = AgentId::new("claude").unwrap_or_else(|e| panic!("{e}"));
    let codebuddy = AgentId::new("codebuddy").unwrap_or_else(|e| panic!("{e}"));
    let codex = AgentId::new("codex").unwrap_or_else(|e| panic!("{e}"));
    let dev_skill = SkillName::new("my-dev-skill").unwrap_or_else(|e| panic!("{e}"));
    let zip_skill = SkillName::new("zip-skill").unwrap_or_else(|e| panic!("{e}"));

    // 1. Install dev skill with link_as_dev = true to Claude + CodeBuddy
    pm.install(
        &InstallSource::LocalDir {
            path: dev_skill_dir.clone(),
        },
        InstallOptions {
            target_agents: vec![claude.clone(), codebuddy.clone()],
            link_as_dev: true,
            ..InstallOptions::default()
        },
    )
    .unwrap_or_else(|e| panic!("{e}"));

    // 2. Inspect references: sees claude, codebuddy, native codex, and side-effect config hits
    let refs = pm
        .inspect_references(&dev_skill)
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(refs.is_dev_source);
    assert_eq!(
        refs.dedicated_agents,
        vec![claude.clone(), codebuddy.clone()]
    );
    assert!(refs.native_hub_agents.contains(&codex));
    assert!(
        refs.config_refs
            .iter()
            .any(|h| h.kind == ConfigRefKind::HookCommand)
    );
    assert!(
        refs.config_refs
            .iter()
            .any(|h| h.kind == ConfigRefKind::MarkerBlock)
    );

    // 3. Safe uninstall refuses while agents still link it
    let blocked = pm.uninstall(&dev_skill, UninstallOptions::default());
    assert!(matches!(
        blocked,
        Err(LifecycleError::SkillStillReferenced { .. })
    ));

    // 4. Detach from Claude only (and verify Codex native is skipped cleanly)
    let detach_res = pm
        .detach(&dev_skill, &[claude.clone(), codex.clone()])
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(detach_res.detached_agents, vec![claude.clone()]);
    assert_eq!(detach_res.skipped_native_agents, vec![codex.clone()]);
    assert!(!home.join(".claude/skills/my-dev-skill").exists());
    assert!(home.join(".codebuddy/skills/my-dev-skill").is_symlink());
    assert!(home.join(".agents/skills/my-dev-skill").is_symlink());

    // 5. Uninstall dev_source with detach_all = true -> unmounts Hub & CodeBuddy, NEVER deletes dev_skill_dir!
    let uninst = pm
        .uninstall(
            &dev_skill,
            UninstallOptions {
                detach_all: true,
                force: false,
            },
        )
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(uninst.detached_agents, vec![codebuddy.clone()]);
    assert!(uninst.removed_from_hub);
    assert!(uninst.preserved_dev_source.is_some());
    assert!(
        dev_skill_dir.join("SKILL.md").exists(),
        "dev source must NEVER be deleted!"
    );
    assert!(!home.join(".agents/skills/my-dev-skill").exists());
    assert!(!home.join(".codebuddy/skills/my-dev-skill").exists());

    // 6. Install from .skill archive -> uninstall with detach_all -> undo restores Hub & symlink!
    pm.install(
        &InstallSource::Archive { path: archive_path },
        InstallOptions {
            target_agents: vec![claude.clone()],
            ..InstallOptions::default()
        },
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert!(home.join(".agents/skills/zip-skill/SKILL.md").exists());
    assert!(home.join(".claude/skills/zip-skill").is_symlink());

    pm.uninstall(
        &zip_skill,
        UninstallOptions {
            detach_all: true,
            force: false,
        },
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert!(!home.join(".agents/skills/zip-skill").exists());
    assert!(!home.join(".claude/skills/zip-skill").exists());

    pm.engine().undo(None).unwrap_or_else(|e| panic!("{e}"));
    assert!(home.join(".agents/skills/zip-skill/SKILL.md").exists());
    assert!(home.join(".claude/skills/zip-skill").is_symlink());
    assert!(
        pm.load_lockfile()
            .unwrap_or_else(|e| panic!("{e}"))
            .skills
            .contains_key(&zip_skill)
    );

    // 7. Scenario B: in-place Hub edit refreshes lock.toml content_hash idempotently
    let refreshed = pm
        .refresh_lock_hash(&zip_skill, "new_sha256_after_inplace_edit")
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(refreshed);
    assert_eq!(
        pm.load_lockfile()
            .unwrap_or_else(|e| panic!("{e}"))
            .skills
            .get(&zip_skill)
            .map(|e| e.content_hash.as_str()),
        Some("new_sha256_after_inplace_edit")
    );
    assert!(
        !pm.refresh_lock_hash(&zip_skill, "new_sha256_after_inplace_edit")
            .unwrap_or_else(|e| panic!("{e}"))
    );
}
