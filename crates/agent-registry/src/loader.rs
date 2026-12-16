use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::env::{EnvProvider, expand_tilde};
use crate::error::RegistryError;
use crate::model::{AgentId, AgentSpec, DiscoveryMode, SyncMode};

#[derive(Debug, Deserialize)]
struct UserAgentsFile {
    #[serde(default)]
    agents: Vec<UserAgentEntry>,
}

/// A single `[[agents]]` entry in `~/.config/skillloom/agents.toml`.
///
/// - If `id` matches a built-in agent, only specified fields override the built-in spec.
/// - If `id` is new, `display_name`, `home_dir`, and `discovery` are required (plus `skills_dir`
///   unless `discovery = "hub_only"`).
#[derive(Debug, Deserialize)]
struct UserAgentEntry {
    id: String,
    display_name: Option<String>,
    home_dir: Option<String>,
    probe_dirs: Option<Vec<String>>,
    skills_dir: Option<String>,
    discovery: Option<DiscoveryMode>,
    sync_mode: Option<SyncMode>,
    /// Replaces the entire `ignore_patterns` list when set.
    ignore_patterns: Option<Vec<String>>,
    /// Appends additional ignore patterns without replacing built-in defaults.
    extra_ignore_patterns: Option<Vec<String>>,
    config_refs: Option<Vec<String>>,
}

fn expand_list(raws: &[String], env: &dyn EnvProvider) -> Result<Vec<PathBuf>, RegistryError> {
    raws.iter().map(|p| expand_tilde(p, env)).collect()
}

/// Merge built-in adapters with an optional user TOML config file.
pub fn merge_user_config(
    builtins: Vec<AgentSpec>,
    user_config_path: Option<&Path>,
    env: &dyn EnvProvider,
) -> Result<BTreeMap<AgentId, AgentSpec>, RegistryError> {
    let mut map: BTreeMap<AgentId, AgentSpec> = BTreeMap::new();
    for spec in builtins {
        if map.contains_key(&spec.id) {
            return Err(RegistryError::DuplicateAgentId(spec.id.to_string()));
        }
        map.insert(spec.id.clone(), spec);
    }

    let Some(path) = user_config_path else {
        return Ok(map);
    };
    if !path.exists() {
        return Ok(map);
    }

    let raw = std::fs::read_to_string(path).map_err(|source| RegistryError::ConfigRead {
        path: path.to_path_buf(),
        source,
    })?;
    let parsed: UserAgentsFile =
        toml::from_str(&raw).map_err(|source| RegistryError::ConfigParse {
            path: path.to_path_buf(),
            source,
        })?;

    let mut seen_in_file: HashSet<AgentId> = HashSet::new();

    for entry in parsed.agents {
        let id = AgentId::new(entry.id.clone())?;
        if !seen_in_file.insert(id.clone()) {
            return Err(RegistryError::DuplicateAgentId(id.to_string()));
        }

        if let Some(existing) = map.get_mut(&id) {
            apply_override(existing, entry, env)?;
        } else {
            let spec = build_custom_spec(id.clone(), entry, env)?;
            map.insert(id, spec);
        }
    }

    Ok(map)
}

fn apply_override(
    spec: &mut AgentSpec,
    entry: UserAgentEntry,
    env: &dyn EnvProvider,
) -> Result<(), RegistryError> {
    if let Some(name) = entry.display_name {
        spec.display_name = name;
    }
    if let Some(home) = entry.home_dir {
        spec.home_dir = expand_tilde(&home, env)?;
    }
    if let Some(probes) = entry.probe_dirs {
        spec.probe_dirs = expand_list(&probes, env)?;
    }
    if let Some(discovery) = entry.discovery {
        spec.discovery = discovery;
        if discovery == DiscoveryMode::HubOnly && entry.skills_dir.is_none() {
            spec.skills_dir = None;
        }
    }
    if let Some(skills_dir) = entry.skills_dir {
        if spec.discovery == DiscoveryMode::HubOnly {
            return Err(RegistryError::HubOnlyWithSkillsDir {
                id: spec.id.to_string(),
            });
        }
        spec.skills_dir = Some(expand_tilde(&skills_dir, env)?);
    }
    if let Some(sync_mode) = entry.sync_mode {
        spec.sync_mode = sync_mode;
    }
    if let Some(ignores) = entry.ignore_patterns {
        spec.ignore_patterns = ignores;
    }
    if let Some(extra) = entry.extra_ignore_patterns {
        for pat in extra {
            if !spec.ignore_patterns.contains(&pat) {
                spec.ignore_patterns.push(pat);
            }
        }
    }
    if let Some(refs) = entry.config_refs {
        spec.config_refs = expand_list(&refs, env)?;
    }
    Ok(())
}

fn build_custom_spec(
    id: AgentId,
    entry: UserAgentEntry,
    env: &dyn EnvProvider,
) -> Result<AgentSpec, RegistryError> {
    let display_name = entry
        .display_name
        .ok_or_else(|| RegistryError::MissingRequiredField {
            id: id.to_string(),
            field: "display_name",
        })?;
    let home_raw = entry
        .home_dir
        .ok_or_else(|| RegistryError::MissingRequiredField {
            id: id.to_string(),
            field: "home_dir",
        })?;
    let discovery = entry.discovery.unwrap_or(DiscoveryMode::DedicatedDir);
    let home_dir = expand_tilde(&home_raw, env)?;

    let skills_dir = match (discovery, entry.skills_dir) {
        (DiscoveryMode::HubOnly, Some(_)) => {
            return Err(RegistryError::HubOnlyWithSkillsDir { id: id.to_string() });
        }
        (DiscoveryMode::HubOnly, None) => None,
        (_, Some(s)) => Some(expand_tilde(&s, env)?),
        (_, None) => Some(home_dir.join("skills")),
    };

    let probe_dirs = match entry.probe_dirs {
        Some(list) => expand_list(&list, env)?,
        None => Vec::new(),
    };

    let mut ignore_patterns = entry.ignore_patterns.unwrap_or_default();
    if let Some(extra) = entry.extra_ignore_patterns {
        for pat in extra {
            if !ignore_patterns.contains(&pat) {
                ignore_patterns.push(pat);
            }
        }
    }

    let config_refs = match entry.config_refs {
        Some(list) => expand_list(&list, env)?,
        None => Vec::new(),
    };

    Ok(AgentSpec {
        id,
        display_name,
        home_dir,
        probe_dirs,
        skills_dir,
        discovery,
        sync_mode: entry.sync_mode.unwrap_or(SyncMode::Symlink),
        ignore_patterns,
        config_refs,
        is_builtin: false,
    })
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;
    use crate::builtin::load_builtins;
    use crate::env::MockEnv;

    #[test]
    fn missing_user_config_is_a_noop() {
        let env = MockEnv::with_home("/mock/home");
        let builtins = load_builtins(&env).unwrap_or_else(|e| panic!("{e}"));
        let merged = merge_user_config(builtins, Some(Path::new("/nonexistent/agents.toml")), &env)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(merged.len(), 14);
    }

    #[test]
    fn partial_override_preserves_unspecified_builtin_fields() {
        let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
        let cfg_path = tmp.path().join("agents.toml");
        std::fs::write(
            &cfg_path,
            r#"
[[agents]]
id = "codex"
sync_mode = "copy"
extra_ignore_patterns = ["*.bak"]
"#,
        )
        .unwrap_or_else(|e| panic!("{e}"));

        let env = MockEnv::with_home("/mock/home");
        let builtins = load_builtins(&env).unwrap_or_else(|e| panic!("{e}"));
        let merged =
            merge_user_config(builtins, Some(&cfg_path), &env).unwrap_or_else(|e| panic!("{e}"));

        let codex_id = AgentId::new("codex").unwrap_or_else(|e| panic!("{e}"));
        let codex = merged
            .get(&codex_id)
            .unwrap_or_else(|| panic!("codex missing"));
        assert!(codex.is_builtin);
        assert_eq!(codex.display_name, "OpenAI Codex");
        assert_eq!(codex.discovery, DiscoveryMode::NativeHub);
        assert_eq!(codex.sync_mode, SyncMode::Copy);
        assert_eq!(
            codex.ignore_patterns,
            vec![".system".to_string(), "*.bak".to_string()]
        );
    }

    #[test]
    fn adds_brand_new_custom_agent_with_defaults() {
        let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
        let cfg_path = tmp.path().join("agents.toml");
        std::fs::write(
            &cfg_path,
            r#"
[[agents]]
id = "my-custom-agent"
display_name = "My Custom Agent"
home_dir = "~/.my-agent"
"#,
        )
        .unwrap_or_else(|e| panic!("{e}"));

        let env = MockEnv::with_home("/mock/home");
        let builtins = load_builtins(&env).unwrap_or_else(|e| panic!("{e}"));
        let merged =
            merge_user_config(builtins, Some(&cfg_path), &env).unwrap_or_else(|e| panic!("{e}"));

        assert_eq!(merged.len(), 15);
        let custom_id = AgentId::new("my-custom-agent").unwrap_or_else(|e| panic!("{e}"));
        let custom = merged
            .get(&custom_id)
            .unwrap_or_else(|| panic!("custom missing"));
        assert!(!custom.is_builtin);
        assert_eq!(custom.discovery, DiscoveryMode::DedicatedDir);
        assert_eq!(custom.sync_mode, SyncMode::Symlink);
        assert_eq!(
            custom.skills_dir,
            Some(PathBuf::from("/mock/home/.my-agent/skills"))
        );
    }

    #[test]
    fn rejects_malformed_toml_duplicate_id_and_missing_required_fields() {
        let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
        let env = MockEnv::with_home("/mock/home");

        // Malformed TOML
        let bad_toml = tmp.path().join("bad.toml");
        std::fs::write(&bad_toml, "[[agents]\nid = 123").unwrap_or_else(|e| panic!("{e}"));
        let builtins = load_builtins(&env).unwrap_or_else(|e| panic!("{e}"));
        assert!(matches!(
            merge_user_config(builtins, Some(&bad_toml), &env),
            Err(RegistryError::ConfigParse { .. })
        ));

        // Duplicate id in same file
        let dup_toml = tmp.path().join("dup.toml");
        std::fs::write(
            &dup_toml,
            "[[agents]]\nid = \"codex\"\n[[agents]]\nid = \"codex\"\n",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let builtins = load_builtins(&env).unwrap_or_else(|e| panic!("{e}"));
        assert!(matches!(
            merge_user_config(builtins, Some(&dup_toml), &env),
            Err(RegistryError::DuplicateAgentId(_))
        ));

        // Custom agent missing display_name
        let missing_field = tmp.path().join("missing.toml");
        std::fs::write(
            &missing_field,
            "[[agents]]\nid = \"new-one\"\nhome_dir = \"~/.new\"\n",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let builtins = load_builtins(&env).unwrap_or_else(|e| panic!("{e}"));
        assert!(matches!(
            merge_user_config(builtins, Some(&missing_field), &env),
            Err(RegistryError::MissingRequiredField {
                field: "display_name",
                ..
            })
        ));

        // HubOnly agent specifying skills_dir
        let hub_with_skills = tmp.path().join("hub_err.toml");
        std::fs::write(
            &hub_with_skills,
            r#"
[[agents]]
id = "hub-bad"
display_name = "Bad Hub"
home_dir = "~/.bad"
discovery = "hub_only"
skills_dir = "~/.bad/skills"
"#,
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let builtins = load_builtins(&env).unwrap_or_else(|e| panic!("{e}"));
        assert!(matches!(
            merge_user_config(builtins, Some(&hub_with_skills), &env),
            Err(RegistryError::HubOnlyWithSkillsDir { .. })
        ));
    }
}
