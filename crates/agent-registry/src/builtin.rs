use std::path::PathBuf;

use crate::env::{EnvProvider, expand_tilde};
use crate::error::RegistryError;
use crate::model::{AgentId, AgentSpec, DiscoveryMode, SyncMode};

struct BuiltinTemplate {
    id: &'static str,
    display_name: &'static str,
    default_home: &'static str,
    home_env_var: Option<&'static str>,
    probe_dirs: &'static [&'static str],
    /// Relative path under `home_dir` for `skills_dir`, or `None` for `HubOnly`.
    skills_rel: Option<&'static str>,
    discovery: DiscoveryMode,
    ignore_patterns: &'static [&'static str],
    /// Relative paths under `home_dir` for `config_refs`.
    config_refs_rel: &'static [&'static str],
}

const BUILTIN_TEMPLATES: &[BuiltinTemplate] = &[
    BuiltinTemplate {
        id: "claude",
        display_name: "Claude Code",
        default_home: "~/.claude",
        home_env_var: Some("CLAUDE_CONFIG_DIR"),
        probe_dirs: &[],
        skills_rel: Some("skills"),
        discovery: DiscoveryMode::DedicatedDir,
        ignore_patterns: &[],
        config_refs_rel: &["CLAUDE.md", "settings.json"],
    },
    BuiltinTemplate {
        id: "codex",
        display_name: "OpenAI Codex",
        default_home: "~/.codex",
        home_env_var: Some("CODEX_HOME"),
        probe_dirs: &[],
        skills_rel: Some("skills"),
        discovery: DiscoveryMode::NativeHub,
        ignore_patterns: &[".system"],
        config_refs_rel: &["AGENTS.md", "config.toml"],
    },
    BuiltinTemplate {
        id: "qoder",
        display_name: "Qoder",
        default_home: "~/.qoder",
        home_env_var: None,
        probe_dirs: &[],
        skills_rel: Some("skills"),
        discovery: DiscoveryMode::NativeHub,
        ignore_patterns: &[],
        config_refs_rel: &["AGENTS.md"],
    },
    BuiltinTemplate {
        id: "codebuddy",
        display_name: "CodeBuddy",
        default_home: "~/.codebuddy",
        home_env_var: None,
        probe_dirs: &[],
        skills_rel: Some("skills"),
        discovery: DiscoveryMode::DedicatedDir,
        ignore_patterns: &[],
        config_refs_rel: &["AGENTS.md"],
    },
    BuiltinTemplate {
        id: "workbuddy",
        display_name: "WorkBuddy",
        default_home: "~/.workbuddy",
        home_env_var: None,
        probe_dirs: &[],
        skills_rel: Some("skills"),
        discovery: DiscoveryMode::DedicatedDir,
        ignore_patterns: &[".backup", "*.json"],
        config_refs_rel: &[],
    },
    BuiltinTemplate {
        id: "cursor",
        display_name: "Cursor",
        default_home: "~/.cursor",
        home_env_var: None,
        probe_dirs: &[],
        skills_rel: Some("skills"),
        discovery: DiscoveryMode::DedicatedDir,
        ignore_patterns: &[],
        config_refs_rel: &["rules"],
    },
    BuiltinTemplate {
        id: "windsurf",
        display_name: "Windsurf",
        default_home: "~/.codeium/windsurf",
        home_env_var: None,
        probe_dirs: &[],
        skills_rel: Some("skills"),
        discovery: DiscoveryMode::DedicatedDir,
        ignore_patterns: &[],
        config_refs_rel: &["memories/global_rules.md"],
    },
    BuiltinTemplate {
        id: "gemini",
        display_name: "Gemini CLI",
        default_home: "~/.gemini",
        home_env_var: None,
        probe_dirs: &[],
        skills_rel: Some("config/skills"),
        discovery: DiscoveryMode::DedicatedDir,
        ignore_patterns: &[],
        config_refs_rel: &["GEMINI.md"],
    },
    BuiltinTemplate {
        id: "antigravity",
        display_name: "Antigravity",
        default_home: "~/.gemini/antigravity",
        home_env_var: None,
        probe_dirs: &["~/.gemini/antigravity-cli"],
        skills_rel: None,
        discovery: DiscoveryMode::HubOnly,
        ignore_patterns: &[],
        config_refs_rel: &[],
    },
    BuiltinTemplate {
        id: "opencode",
        display_name: "OpenCode",
        default_home: "~/.config/opencode",
        home_env_var: None,
        probe_dirs: &[],
        skills_rel: Some("skills"),
        discovery: DiscoveryMode::DedicatedDir,
        ignore_patterns: &[],
        config_refs_rel: &["AGENTS.md"],
    },
    BuiltinTemplate {
        id: "trae",
        display_name: "Trae",
        default_home: "~/.trae",
        home_env_var: None,
        probe_dirs: &[],
        skills_rel: Some("skills"),
        discovery: DiscoveryMode::DedicatedDir,
        ignore_patterns: &[],
        config_refs_rel: &[],
    },
    BuiltinTemplate {
        id: "pi",
        display_name: "Pi Coding Agent",
        default_home: "~/.pi/agent",
        home_env_var: Some("PI_CODING_AGENT_DIR"),
        probe_dirs: &[],
        skills_rel: Some("skills"),
        discovery: DiscoveryMode::NativeHub,
        ignore_patterns: &[],
        config_refs_rel: &["AGENTS.md"],
    },
    BuiltinTemplate {
        id: "kiro",
        display_name: "Kiro",
        default_home: "~/.kiro",
        home_env_var: None,
        probe_dirs: &[],
        skills_rel: Some("skills"),
        discovery: DiscoveryMode::DedicatedDir,
        ignore_patterns: &[],
        config_refs_rel: &["steering"],
    },
    BuiltinTemplate {
        id: "deepseek-harness",
        display_name: "DeepSeek Harness",
        default_home: "~/.dsh",
        home_env_var: None,
        probe_dirs: &[],
        skills_rel: Some("skills"),
        discovery: DiscoveryMode::NativeHub,
        ignore_patterns: &[],
        config_refs_rel: &["AGENTS.md"],
    },
];

fn join_rel(base: &std::path::Path, rel: &str) -> PathBuf {
    let mut path = base.to_path_buf();
    for seg in rel.split('/').filter(|s| !s.is_empty()) {
        path.push(seg);
    }
    path
}

/// Resolve all 14 built-in agent adapters against `env`.
pub fn load_builtins(env: &dyn EnvProvider) -> Result<Vec<AgentSpec>, RegistryError> {
    let mut specs = Vec::with_capacity(BUILTIN_TEMPLATES.len());

    for tpl in BUILTIN_TEMPLATES {
        let id = AgentId::new(tpl.id)?;
        let home_dir = match tpl.home_env_var.and_then(|k| env.var(k)) {
            Some(override_val) => expand_tilde(&override_val, env)?,
            None => expand_tilde(tpl.default_home, env)?,
        };

        let mut probe_dirs = Vec::with_capacity(tpl.probe_dirs.len());
        for raw_probe in tpl.probe_dirs {
            probe_dirs.push(expand_tilde(raw_probe, env)?);
        }

        let skills_dir = tpl.skills_rel.map(|rel| join_rel(&home_dir, rel));
        let config_refs = tpl
            .config_refs_rel
            .iter()
            .map(|rel| join_rel(&home_dir, rel))
            .collect();

        specs.push(AgentSpec {
            id,
            display_name: tpl.display_name.to_string(),
            home_dir,
            probe_dirs,
            skills_dir,
            discovery: tpl.discovery,
            sync_mode: SyncMode::Symlink,
            ignore_patterns: tpl
                .ignore_patterns
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            config_refs,
            is_builtin: true,
        });
    }

    Ok(specs)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::env::MockEnv;

    #[test]
    fn loads_all_14_builtin_agents_with_unique_ids() {
        let env = MockEnv::with_home("/mock/home");
        let specs = load_builtins(&env).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(specs.len(), 14);

        let ids: HashSet<&str> = specs.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids.len(), 14);

        for expected in [
            "claude",
            "codex",
            "qoder",
            "codebuddy",
            "workbuddy",
            "cursor",
            "windsurf",
            "gemini",
            "antigravity",
            "opencode",
            "trae",
            "pi",
            "kiro",
            "deepseek-harness",
        ] {
            assert!(
                ids.contains(expected),
                "missing built-in agent '{expected}'"
            );
        }
    }

    #[test]
    fn discovery_modes_and_antigravity_probes_match_spec() {
        let env = MockEnv::with_home("/mock/home");
        let specs = load_builtins(&env).unwrap_or_else(|e| panic!("{e}"));
        let find = |id: &str| {
            specs
                .iter()
                .find(|s| s.id.as_str() == id)
                .unwrap_or_else(|| panic!("missing {id}"))
        };

        for native_id in ["codex", "qoder", "pi", "deepseek-harness"] {
            assert_eq!(
                find(native_id).discovery,
                DiscoveryMode::NativeHub,
                "{native_id} should be NativeHub"
            );
        }

        let agy = find("antigravity");
        assert_eq!(agy.discovery, DiscoveryMode::HubOnly);
        assert_eq!(agy.skills_dir, None);
        assert_eq!(
            agy.home_dir,
            PathBuf::from("/mock/home/.gemini/antigravity")
        );
        assert_eq!(
            agy.probe_dirs,
            vec![PathBuf::from("/mock/home/.gemini/antigravity-cli")]
        );

        let kiro = find("kiro");
        assert_eq!(kiro.discovery, DiscoveryMode::DedicatedDir);
        assert_eq!(
            kiro.skills_dir,
            Some(PathBuf::from("/mock/home/.kiro/skills"))
        );
    }

    #[test]
    fn env_overrides_redirect_home_skills_and_config_refs() {
        let env = MockEnv::with_home("/mock/home")
            .with_var("CODEX_HOME", "/custom/codex")
            .with_var("CLAUDE_CONFIG_DIR", "~/my-claude")
            .with_var("PI_CODING_AGENT_DIR", "/opt/pi-agent");
        let specs = load_builtins(&env).unwrap_or_else(|e| panic!("{e}"));
        let find = |id: &str| {
            specs
                .iter()
                .find(|s| s.id.as_str() == id)
                .unwrap_or_else(|| panic!("missing {id}"))
        };

        let codex = find("codex");
        assert_eq!(codex.home_dir, PathBuf::from("/custom/codex"));
        assert_eq!(
            codex.skills_dir,
            Some(PathBuf::from("/custom/codex/skills"))
        );
        assert!(
            codex
                .config_refs
                .contains(&PathBuf::from("/custom/codex/AGENTS.md"))
        );

        let claude = find("claude");
        assert_eq!(claude.home_dir, PathBuf::from("/mock/home/my-claude"));
        assert_eq!(
            claude.skills_dir,
            Some(PathBuf::from("/mock/home/my-claude/skills"))
        );

        let pi = find("pi");
        assert_eq!(pi.home_dir, PathBuf::from("/opt/pi-agent"));
        assert_eq!(pi.skills_dir, Some(PathBuf::from("/opt/pi-agent/skills")));
    }
}
