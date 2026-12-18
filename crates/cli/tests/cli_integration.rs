use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use tempfile::TempDir;

fn run_cli(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_skillloom"))
        .args(args)
        .env("HOME", home)
        .env_remove("CODEX_HOME")
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("PI_CODING_AGENT_DIR")
        .env_remove("SKILLLOOM_HUB_DIR")
        .env_remove("SKILLLOOM_CONFIG_DIR")
        .output()
        .unwrap_or_else(|e| panic!("failed to run skillloom binary: {e}"))
}

fn git_cmd(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@skillloom.dev")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_COMMITTER_EMAIL", "test@skillloom.dev")
        .output()
        .unwrap_or_else(|e| panic!("git exec failed: {e}"));
    assert!(out.status.success());
}

#[test]
fn cli_end_to_end_install_doctor_refs_uninstall_undo_and_absorb() {
    let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
    let home = tmp.path().join("home");
    let repo = tmp.path().join("skill-repo");

    fs::create_dir_all(home.join(".claude/skills")).unwrap_or_else(|e| panic!("{e}"));
    fs::create_dir_all(home.join(".codex/skills")).unwrap_or_else(|e| panic!("{e}"));
    fs::create_dir_all(home.join(".agents/skills")).unwrap_or_else(|e| panic!("{e}"));

    // Build offline local git skill repository
    fs::create_dir_all(repo.join("skills/alpha")).unwrap_or_else(|e| panic!("{e}"));
    fs::write(
        repo.join("skills/alpha/SKILL.md"),
        "---\nname: alpha\ndescription: Alpha test skill\n---\n# Alpha\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    git_cmd(&repo, &["init", "-b", "main"]);
    git_cmd(&repo, &["add", "."]);
    git_cmd(&repo, &["commit", "-m", "init"]);

    // 1. `skillloom agents --json`
    let agents_out = run_cli(&home, &["agents", "--json"]);
    assert!(agents_out.status.success());
    let agents_val: serde_json::Value =
        serde_json::from_slice(&agents_out.stdout).unwrap_or_else(|e| panic!("{e}"));
    assert!(agents_val.as_array().is_some_and(|a| a.len() >= 2));

    // 2. `skillloom install <git> --skill alpha --agents claude --json`
    let repo_url = format!("file://{}", repo.display());
    let inst_out = run_cli(
        &home,
        &[
            "install", &repo_url, "--skill", "alpha", "--agents", "claude", "--json",
        ],
    );
    assert!(
        inst_out.status.success(),
        "install stderr: {}",
        String::from_utf8_lossy(&inst_out.stderr)
    );
    assert!(home.join(".agents/skills/alpha/SKILL.md").exists());
    assert!(home.join(".claude/skills/alpha").is_symlink());

    // 3. `skillloom doctor` -> exit 0
    let doc_out = run_cli(&home, &["doctor"]);
    assert!(
        doc_out.status.success(),
        "doctor stdout: {}",
        String::from_utf8_lossy(&doc_out.stdout)
    );

    // 4. `skillloom status --json`
    let status_out = run_cli(&home, &["status", "--json"]);
    assert!(status_out.status.success());
    let status_text = String::from_utf8_lossy(&status_out.stdout);
    assert!(status_text.contains("\"alpha\""));

    // 5. `skillloom uninstall alpha` (without --detach-all) MUST fail with exit code 1
    let blocked = run_cli(&home, &["uninstall", "alpha"]);
    assert!(!blocked.status.success());

    // 6. `skillloom uninstall alpha --detach-all` -> succeeds, then `skillloom undo` restores!
    let uninst = run_cli(&home, &["uninstall", "alpha", "--detach-all"]);
    assert!(uninst.status.success());
    assert!(!home.join(".agents/skills/alpha").exists());

    let undo = run_cli(&home, &["undo"]);
    assert!(undo.status.success());
    assert!(home.join(".agents/skills/alpha/SKILL.md").exists());
    assert!(home.join(".claude/skills/alpha").is_symlink());

    // 7. Reverse-absorb flow via CLI: drop new skill into Claude -> scan -> apply -> doctor 0
    fs::create_dir_all(home.join(".claude/skills/dropped-skill")).unwrap_or_else(|e| panic!("{e}"));
    fs::write(
        home.join(".claude/skills/dropped-skill/SKILL.md"),
        "---\nname: dropped-skill\ndescription: Dropped inside claude\n---\n# Dropped\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));

    let scan = run_cli(&home, &["absorb", "scan", "--json"]);
    assert!(scan.status.success());
    let scan_str = String::from_utf8_lossy(&scan.stdout);
    assert!(scan_str.contains("claude/dropped-skill"));

    let apply = run_cli(
        &home,
        &[
            "absorb",
            "apply",
            "claude/dropped-skill",
            "--action",
            "absorb",
        ],
    );
    assert!(
        apply.status.success(),
        "absorb apply stderr: {}",
        String::from_utf8_lossy(&apply.stderr)
    );
    assert!(home.join(".agents/skills/dropped-skill/SKILL.md").exists());
    assert!(home.join(".claude/skills/dropped-skill").is_symlink());

    let doc_final = run_cli(&home, &["doctor"]);
    assert!(doc_final.status.success());

    // 8. Context hygiene flow: audit -> archive -> archive --list -> restore
    let audit_out = run_cli(&home, &["audit", "--json"]);
    assert!(audit_out.status.success());
    let audit_str = String::from_utf8_lossy(&audit_out.stdout);
    assert!(audit_str.contains("\"dropped-skill\""));

    let arch_out = run_cli(&home, &["archive", "dropped-skill"]);
    assert!(arch_out.status.success());
    assert!(!home.join(".agents/skills/dropped-skill").exists());
    assert!(!home.join(".claude/skills/dropped-skill").exists());

    let list_arch = run_cli(&home, &["archive", "--list", "--json"]);
    assert!(list_arch.status.success());
    assert!(String::from_utf8_lossy(&list_arch.stdout).contains("\"dropped-skill\""));

    let rest_out = run_cli(&home, &["restore", "dropped-skill"]);
    assert!(rest_out.status.success());
    assert!(home.join(".agents/skills/dropped-skill/SKILL.md").exists());
    assert!(home.join(".claude/skills/dropped-skill").is_symlink());
}

#[cfg(unix)]
#[test]
fn cli_dev_custom_root_direct_link_and_unlink() {
    let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
    let home = tmp.path().join("home");
    fs::create_dir_all(home.join(".claude/skills")).unwrap_or_else(|e| panic!("{e}"));
    fs::create_dir_all(home.join(".codex/skills")).unwrap_or_else(|e| panic!("{e}"));
    fs::create_dir_all(home.join(".qoder/skills")).unwrap_or_else(|e| panic!("{e}"));

    let dev_root = home.join("custom-dev-skills");
    let skill_dir = dev_root.join("my-custom-skill");
    fs::create_dir_all(&skill_dir).unwrap_or_else(|e| panic!("{e}"));
    fs::write(
        skill_dir.join("SKILL.md"),
        "---\nname: my-custom-skill\ndescription: Custom dev skill\n---\n# Body\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));

    // 1. Add custom dev root using ~ path
    let add = run_cli(&home, &["dev", "add-root", "~/custom-dev-skills", "--json"]);
    assert!(
        add.status.success(),
        "add-root stderr: {}",
        String::from_utf8_lossy(&add.stderr)
    );
    assert!(String::from_utf8_lossy(&add.stdout).contains("custom-dev-skills"));

    // 2. List discovered dev skills
    let list = run_cli(&home, &["dev", "list", "--json"]);
    assert!(list.status.success());
    let list_json = String::from_utf8_lossy(&list.stdout);
    assert!(list_json.contains("\"my-custom-skill\""));
    assert!(list_json.contains("\"in_hub\": false"));

    // 3. Direct link to claude and codex (bypassing ~/.agents/skills/)
    let link = run_cli(
        &home,
        &["dev", "link", "my-custom-skill", "--agents", "claude,codex"],
    );
    assert!(
        link.status.success(),
        "dev link stderr: {}",
        String::from_utf8_lossy(&link.stderr)
    );
    assert!(home.join(".claude/skills/my-custom-skill").is_symlink());
    assert!(home.join(".codex/skills/my-custom-skill").is_symlink());
    assert!(
        home.join(".qoder/skills/my-custom-skill")
            .symlink_metadata()
            .is_err()
    );
    assert!(
        home.join(".agents/skills/my-custom-skill")
            .symlink_metadata()
            .is_err()
    );

    // 4. Doctor must be healthy and status shows direct_dev = true
    let doc = run_cli(&home, &["doctor"]);
    assert!(doc.status.success());

    let st = run_cli(&home, &["status", "--json"]);
    assert!(st.status.success());
    let st_json = String::from_utf8_lossy(&st.stdout);
    assert!(st_json.contains("\"direct_dev\": true"));

    // 5. Unlink from codex
    let unlink = run_cli(
        &home,
        &["dev", "unlink", "my-custom-skill", "--agents", "codex"],
    );
    assert!(unlink.status.success());
    assert!(
        home.join(".codex/skills/my-custom-skill")
            .symlink_metadata()
            .is_err()
    );
    assert!(home.join(".claude/skills/my-custom-skill").is_symlink());
    assert!(skill_dir.join("SKILL.md").exists());

    // 6. Remove custom dev root
    let rm = run_cli(
        &home,
        &["dev", "remove-root", "~/custom-dev-skills", "--json"],
    );
    assert!(rm.status.success());
    assert_eq!(String::from_utf8_lossy(&rm.stdout).trim(), "[]");
}
