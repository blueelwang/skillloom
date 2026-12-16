use crate::model::{AgentSpec, DetectedAgent};

/// Probe a single agent specification against the local filesystem.
pub fn probe_agent(spec: &AgentSpec) -> DetectedAgent {
    let home_exists = spec.home_dir.exists() || spec.probe_dirs.iter().any(|p| p.exists());
    let skills_dir_exists = spec.skills_dir.as_ref().is_some_and(|p| p.exists());

    DetectedAgent {
        spec: spec.clone(),
        home_exists,
        skills_dir_exists,
    }
}

/// Check whether an entry name inside an agent's `skills_dir` should be ignored.
///
/// Dotfiles (`.DS_Store`, `.system`, `.backup`, etc.) are always ignored in addition
/// to any exact or wildcard (`*`) patterns configured on `spec.ignore_patterns`.
pub fn is_ignored(spec: &AgentSpec, entry_name: &str) -> bool {
    if entry_name.is_empty() || entry_name.starts_with('.') {
        return true;
    }
    spec.ignore_patterns
        .iter()
        .any(|pat| matches_simple_glob(pat, entry_name))
}

fn matches_simple_glob(pattern: &str, value: &str) -> bool {
    if let Some((prefix, suffix)) = pattern.split_once('*') {
        value.len() >= prefix.len() + suffix.len()
            && value.starts_with(prefix)
            && value.ends_with(suffix)
    } else {
        pattern == value
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tempfile::TempDir;

    use super::*;
    use crate::model::{AgentId, DiscoveryMode, SyncMode};

    fn sample_spec(
        id: &str,
        home_dir: PathBuf,
        probe_dirs: Vec<PathBuf>,
        skills_dir: Option<PathBuf>,
        ignore_patterns: Vec<&str>,
    ) -> AgentSpec {
        AgentSpec {
            id: AgentId::new(id).unwrap_or_else(|e| panic!("{e}")),
            display_name: id.to_string(),
            home_dir,
            probe_dirs,
            skills_dir,
            discovery: DiscoveryMode::DedicatedDir,
            sync_mode: SyncMode::Symlink,
            ignore_patterns: ignore_patterns.into_iter().map(String::from).collect(),
            config_refs: vec![],
            is_builtin: true,
        }
    }

    #[test]
    fn is_ignored_filters_dotfiles_and_glob_patterns() {
        let spec = sample_spec(
            "workbuddy",
            PathBuf::from("/mock/.workbuddy"),
            vec![],
            Some(PathBuf::from("/mock/.workbuddy/skills")),
            vec![".backup", "*.json", "_bm_*"],
        );

        assert!(is_ignored(&spec, ""));
        assert!(is_ignored(&spec, ".DS_Store"));
        assert!(is_ignored(&spec, ".system"));
        assert!(is_ignored(&spec, ".backup"));
        assert!(is_ignored(&spec, "_bm_skillid_migration.json"));
        assert!(is_ignored(&spec, "_bm_temp"));
        assert!(!is_ignored(&spec, "git-workflow"));
        assert!(!is_ignored(&spec, "json-formatter"));
    }

    #[test]
    fn probe_agent_detects_home_probe_dirs_and_skills_dir() {
        let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
        let primary = tmp.path().join(".gemini/antigravity");
        let cli_probe = tmp.path().join(".gemini/antigravity-cli");
        std::fs::create_dir_all(&cli_probe).unwrap_or_else(|e| panic!("{e}"));

        let agy = sample_spec("antigravity", primary, vec![cli_probe], None, vec![]);
        let detected = probe_agent(&agy);
        assert!(detected.home_exists);
        assert!(!detected.skills_dir_exists);
    }
}
