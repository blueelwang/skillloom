use std::fs;

use skillloom_agent_registry::{
    AgentRegistry, DiscoveryMode, ENV_CONFIG_DIR, ENV_HUB_DIR, MockEnv, RegistryError, SyncMode,
};
use tempfile::TempDir;

#[test]
fn end_to_end_detection_in_isolated_temp_home() {
    let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
    let home = tmp.path();

    // Simulate a realistic multi-agent machine inside TempDir
    fs::create_dir_all(home.join(".claude/skills")).unwrap_or_else(|e| panic!("{e}"));
    fs::create_dir_all(home.join(".codex/skills/.system")).unwrap_or_else(|e| panic!("{e}"));
    fs::create_dir_all(home.join(".qoder")).unwrap_or_else(|e| panic!("{e}"));
    fs::create_dir_all(home.join(".gemini/antigravity-cli")).unwrap_or_else(|e| panic!("{e}"));
    fs::create_dir_all(home.join(".pi/agent/skills")).unwrap_or_else(|e| panic!("{e}"));
    fs::create_dir_all(home.join(".kiro/skills")).unwrap_or_else(|e| panic!("{e}"));
    fs::create_dir_all(home.join(".dsh/skills")).unwrap_or_else(|e| panic!("{e}"));

    let env = MockEnv::with_home(home);
    let reg = AgentRegistry::load(&env, None).unwrap_or_else(|e| panic!("{e}"));

    assert_eq!(reg.hub_dir(), home.join(".agents/skills"));
    assert_eq!(reg.config_dir(), home.join(".config/skillloom"));
    assert_eq!(reg.list().len(), 14);

    let detected = reg.detect_installed();
    let detected_ids: Vec<&str> = detected.iter().map(|d| d.spec.id.as_str()).collect();

    // Note: `.gemini` also exists because of `.gemini/antigravity-cli`, so `gemini` home_exists=true, skills_dir_exists=false
    for expected in [
        "antigravity",
        "claude",
        "codex",
        "deepseek-harness",
        "gemini",
        "kiro",
        "pi",
        "qoder",
    ] {
        assert!(
            detected_ids.contains(&expected),
            "expected '{expected}' to be detected, got: {detected_ids:?}"
        );
    }

    let qoder = detected
        .iter()
        .find(|d| d.spec.id.as_str() == "qoder")
        .unwrap_or_else(|| panic!("qoder missing"));
    assert!(qoder.home_exists);
    assert!(!qoder.skills_dir_exists);
    assert_eq!(qoder.spec.discovery, DiscoveryMode::NativeHub);

    let agy = detected
        .iter()
        .find(|d| d.spec.id.as_str() == "antigravity")
        .unwrap_or_else(|| panic!("antigravity missing"));
    assert!(agy.home_exists);
    assert!(!agy.skills_dir_exists);
    assert_eq!(agy.spec.discovery, DiscoveryMode::HubOnly);
}

#[test]
fn loads_default_agents_toml_from_config_dir_automatically() {
    let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
    let home = tmp.path();
    let cfg_dir = home.join(".config/skillloom");
    fs::create_dir_all(&cfg_dir).unwrap_or_else(|e| panic!("{e}"));

    fs::write(
        cfg_dir.join("agents.toml"),
        r#"
[[agents]]
id = "qoder"
sync_mode = "copy"

[[agents]]
id = "corp-agent"
display_name = "Internal Corp Agent"
home_dir = "~/.corp-agent"
discovery = "dedicated_dir"
ignore_patterns = ["*.tmp"]
"#,
    )
    .unwrap_or_else(|e| panic!("{e}"));

    let env = MockEnv::with_home(home)
        .with_var(ENV_HUB_DIR, "~/shared-hub")
        .with_var(ENV_CONFIG_DIR, cfg_dir.to_string_lossy().to_string());
    let reg = AgentRegistry::load(&env, None).unwrap_or_else(|e| panic!("{e}"));

    assert_eq!(reg.hub_dir(), home.join("shared-hub"));
    assert_eq!(reg.list().len(), 15);

    let qoder = reg.get("qoder").unwrap_or_else(|| panic!("qoder missing"));
    assert_eq!(qoder.sync_mode, SyncMode::Copy);
    assert_eq!(qoder.discovery, DiscoveryMode::NativeHub);

    let corp = reg
        .get("corp-agent")
        .unwrap_or_else(|| panic!("corp-agent missing"));
    assert!(!corp.is_builtin);
    assert_eq!(corp.skills_dir, Some(home.join(".corp-agent/skills")));
    assert!(AgentRegistry::is_ignored(corp, "cache.tmp"));
    assert!(!AgentRegistry::is_ignored(corp, "git-workflow"));

    // Verify full JSON round-trip of detected list for CLI/Tauri IPC compatibility
    let all = reg.probe_all();
    let serialized = serde_json::to_string(&all).unwrap_or_else(|e| panic!("{e}"));
    let deserialized: Vec<skillloom_agent_registry::DetectedAgent> =
        serde_json::from_str(&serialized).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(deserialized, all);
}

#[test]
fn invalid_user_config_returns_typed_error() {
    let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
    let cfg = tmp.path().join("bad-agents.toml");
    fs::write(
        &cfg,
        r#"
[[agents]]
id = "../escape"
display_name = "Bad"
home_dir = "~/.bad"
"#,
    )
    .unwrap_or_else(|e| panic!("{e}"));

    let env = MockEnv::with_home(tmp.path());
    let err = AgentRegistry::load(&env, Some(&cfg));
    assert!(matches!(err, Err(RegistryError::InvalidAgentId(_))));
}
