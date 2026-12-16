use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use skillloom_agent_registry::{AgentId, AgentRegistry};
use skillloom_ssot_engine::SkillName;

use crate::error::LifecycleError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfigRefKind {
    MarkerBlock,
    HookCommand,
    PathReference,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigRefHit {
    pub agent: AgentId,
    pub file: PathBuf,
    pub line_number: usize,
    pub kind: ConfigRefKind,
    pub excerpt: String,
}

/// Scan all agents' `config_refs` (e.g. `AGENTS.md`, `CLAUDE.md`, `settings.json`) for references
/// to `skill`. Strictly read-only.
pub fn audit_side_effects(
    registry: &AgentRegistry,
    skill: &SkillName,
) -> Result<Vec<ConfigRefHit>, LifecycleError> {
    let mut hits = Vec::new();
    let needle = skill.as_str();

    for spec in registry.list() {
        for cfg_path in &spec.config_refs {
            if !cfg_path.exists() {
                continue;
            }
            if cfg_path.is_file() {
                scan_file(&spec.id, cfg_path, needle, &mut hits)?;
            } else if cfg_path.is_dir() {
                for entry_res in std::fs::read_dir(cfg_path)
                    .map_err(|source| LifecycleError::io(cfg_path, source))?
                {
                    let entry = entry_res.map_err(|source| LifecycleError::io(cfg_path, source))?;
                    let p = entry.path();
                    if p.is_file() {
                        scan_file(&spec.id, &p, needle, &mut hits)?;
                    }
                }
            }
        }
    }

    Ok(hits)
}

fn scan_file(
    agent: &AgentId,
    file: &Path,
    skill: &str,
    hits: &mut Vec<ConfigRefHit>,
) -> Result<(), LifecycleError> {
    let Ok(content) = std::fs::read_to_string(file) else {
        return Ok(()); // skip non-UTF-8 files silently
    };

    let is_json = file
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("json"));

    let begin_marker = format!("BEGIN {skill}");
    let end_marker = format!("END {skill}");
    let path_patterns = [
        format!("/skills/{skill}/"),
        format!("/skills/{skill}\""),
        format!("/skills/{skill}`"),
        format!("/skills/{skill}'"),
        format!("\\skills\\{skill}\\"),
        format!("/{skill}/SKILL.md"),
        format!("/{skill}/scripts/"),
        format!("/{skill}/references/"),
    ];

    for (idx, raw_line) in content.lines().enumerate() {
        let trimmed = raw_line.trim();
        let kind = if trimmed.contains(&begin_marker) || trimmed.contains(&end_marker) {
            Some(ConfigRefKind::MarkerBlock)
        } else if is_json
            && (trimmed.contains("\"command\"") || trimmed.contains("hook"))
            && path_patterns.iter().any(|p| trimmed.contains(p))
        {
            Some(ConfigRefKind::HookCommand)
        } else if path_patterns.iter().any(|p| trimmed.contains(p)) {
            Some(ConfigRefKind::PathReference)
        } else {
            None
        };

        if let Some(kind) = kind {
            hits.push(ConfigRefHit {
                agent: agent.clone(),
                file: file.to_path_buf(),
                line_number: idx + 1,
                kind,
                excerpt: truncate_excerpt(trimmed, 200),
            });
        }
    }

    Ok(())
}

fn truncate_excerpt(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{collected}...")
    } else {
        collected
    }
}

#[cfg(test)]
mod tests {
    use skillloom_agent_registry::MockEnv;
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn detects_markers_hooks_and_path_references_without_modifying_files() {
        let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
        let home = tmp.path();

        let claude_dir = home.join(".claude");
        std::fs::create_dir_all(&claude_dir).unwrap_or_else(|e| panic!("{e}"));
        let settings = r#"{
  "hooks": {
    "PreToolUse": [
      { "command": "bash \"/Users/demo/.claude/skills/git-workflow/scripts/hooks/guard-hook.sh\" pre-bash" }
    ]
  }
}
"#;
        std::fs::write(claude_dir.join("settings.json"), settings)
            .unwrap_or_else(|e| panic!("{e}"));

        let codex_dir = home.join(".codex");
        std::fs::create_dir_all(&codex_dir).unwrap_or_else(|e| panic!("{e}"));
        let agents_md = r#"<!-- BEGIN git-workflow -->
Use `/Users/demo/.agents/skills/git-workflow/SKILL.md` before committing.
<!-- END git-workflow -->
"#;
        std::fs::write(codex_dir.join("AGENTS.md"), agents_md).unwrap_or_else(|e| panic!("{e}"));

        let env = MockEnv::with_home(home);
        let reg = AgentRegistry::load(&env, None).unwrap_or_else(|e| panic!("{e}"));
        let skill = SkillName::new("git-workflow").unwrap_or_else(|e| panic!("{e}"));

        let hits = audit_side_effects(&reg, &skill).unwrap_or_else(|e| panic!("{e}"));
        assert!(hits.iter().any(|h| {
            h.agent.as_str() == "claude"
                && h.kind == ConfigRefKind::HookCommand
                && h.line_number == 4
        }));
        assert!(hits.iter().any(|h| {
            h.agent.as_str() == "codex"
                && h.kind == ConfigRefKind::MarkerBlock
                && h.line_number == 1
        }));
        assert!(hits.iter().any(|h| {
            h.agent.as_str() == "codex"
                && h.kind == ConfigRefKind::PathReference
                && h.line_number == 2
        }));
    }
}
