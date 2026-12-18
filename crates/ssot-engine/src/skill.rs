use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use skillloom_agent_registry::AgentId;

use crate::error::EngineError;
use crate::manifest::Manifest;

/// Validated single-segment skill directory name.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct SkillName(String);

impl SkillName {
    pub fn new(raw: impl Into<String>) -> Result<Self, EngineError> {
        let s = raw.into();
        if s.is_empty()
            || s.starts_with('.')
            || s == ".."
            || s.contains('/')
            || s.contains('\\')
            || s.contains('\0')
            || s.trim() != s
        {
            return Err(EngineError::InvalidSkillName(s));
        }
        Ok(Self(s))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for SkillName {
    type Error = EngineError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<SkillName> for String {
    fn from(value: SkillName) -> Self {
        value.0
    }
}

impl fmt::Display for SkillName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for SkillName {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Lightweight metadata extracted from a skill's `SKILL.md` YAML frontmatter.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillMetadata {
    pub name: Option<String>,
    pub description: Option<String>,
    pub has_skill_md: bool,
}

/// Parse `SKILL.md` YAML frontmatter inside `skill_dir`.
///
/// Degrades gracefully: never returns an error for missing or malformed frontmatter.
pub fn read_skill_metadata(skill_dir: &Path) -> SkillMetadata {
    let skill_md = skill_dir.join("SKILL.md");
    let Ok(content) = std::fs::read_to_string(&skill_md) else {
        return SkillMetadata::default();
    };
    let mut meta = parse_frontmatter(&content);
    meta.has_skill_md = true;
    meta
}

/// Parse `name` and `description` fields from leading YAML frontmatter (`--- ... ---`).
pub fn parse_frontmatter(content: &str) -> SkillMetadata {
    let mut meta = SkillMetadata::default();
    let trimmed = content.strip_prefix('\u{feff}').unwrap_or(content);
    let mut lines = trimmed.lines();

    let Some(first) = lines.next() else {
        return meta;
    };
    if first.trim() != "---" {
        return meta;
    }

    let mut current_key: Option<&'static str> = None;
    let mut multiline_buf = String::new();

    for line in lines {
        if line.trim() == "---" || line.trim() == "..." {
            break;
        }
        if let Some(key) = current_key {
            if line.starts_with(' ') || line.starts_with('\t') {
                if !multiline_buf.is_empty() {
                    multiline_buf.push(' ');
                }
                multiline_buf.push_str(line.trim());
                continue;
            } else {
                assign_field(&mut meta, key, &multiline_buf);
                current_key = None;
                multiline_buf.clear();
            }
        }

        if let Some((raw_k, raw_v)) = line.split_once(':') {
            let key = raw_k.trim();
            let val = raw_v.trim();
            let target_key = match key {
                "name" => Some("name"),
                "description" => Some("description"),
                _ => None,
            };
            if let Some(k) = target_key {
                if val == "|" || val == ">" || val == "|-" || val == ">-" || val.is_empty() {
                    current_key = Some(k);
                    multiline_buf.clear();
                } else {
                    assign_field(&mut meta, k, unquote_yaml(val));
                }
            }
        }
    }

    if let Some(key) = current_key {
        assign_field(&mut meta, key, &multiline_buf);
    }

    meta
}

fn assign_field(meta: &mut SkillMetadata, key: &str, value: &str) {
    let cleaned = value.trim();
    if cleaned.is_empty() {
        return;
    }
    match key {
        "name" => meta.name = Some(cleaned.to_string()),
        "description" => meta.description = Some(cleaned.to_string()),
        _ => {}
    }
}

fn unquote_yaml(raw: &str) -> &str {
    let s = raw.trim();
    if s.len() >= 2
        && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')))
    {
        &s[1..s.len() - 1]
    } else {
        s
    }
}

/// A self-developed skill discovered inside one of `manifest.dev_roots`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DevSkillEntry {
    pub skill: SkillName,
    pub source_path: PathBuf,
    pub dev_root: PathBuf,
    pub in_hub: bool,
    pub metadata: SkillMetadata,
    pub linked_agents: Vec<AgentId>,
}

/// Discovered skills from `manifest.dev_roots` along with any missing/non-directory roots.
pub struct DevRootScanResult {
    /// Maps `SkillName` -> `(skill_dir_path, owning_dev_root, metadata)`.
    pub skills: BTreeMap<SkillName, (PathBuf, PathBuf, SkillMetadata)>,
    pub missing_roots: Vec<PathBuf>,
}

/// Scan all configured `dev_roots` for direct child skill directories containing `SKILL.md`.
///
/// Earlier `dev_roots` take precedence when duplicate skill names appear across roots.
pub fn scan_dev_root_skills(dev_roots: &[PathBuf]) -> Result<DevRootScanResult, EngineError> {
    let mut skills = BTreeMap::new();
    let mut missing_roots = Vec::new();

    for root in dev_roots {
        if !root.exists() || !root.is_dir() {
            missing_roots.push(root.clone());
            continue;
        }
        for entry_res in std::fs::read_dir(root).map_err(|source| EngineError::io(root, source))? {
            let entry = entry_res.map_err(|source| EngineError::io(root, source))?;
            let fname = entry.file_name().to_string_lossy().to_string();
            let Ok(skill_name) = SkillName::new(fname) else {
                continue;
            };
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let meta = read_skill_metadata(&path);
            if !meta.has_skill_md {
                continue;
            }
            skills
                .entry(skill_name)
                .or_insert_with(|| (path, root.clone(), meta));
        }
    }

    Ok(DevRootScanResult {
        skills,
        missing_roots,
    })
}

/// Resolve a direct dev skill (present in `manifest.dev_roots` and NOT in `hub_dir`).
///
/// Direct dev skills are symlinked straight into specific coding agents' `skills_dir`
/// without being mounted into `~/.agents/skills/`.
pub fn resolve_direct_dev_skill(
    manifest: &Manifest,
    hub_dir: &Path,
    skill: &SkillName,
) -> Option<PathBuf> {
    if hub_dir.join(skill.as_str()).symlink_metadata().is_ok() {
        return None;
    }
    for root in &manifest.dev_roots {
        if !root.is_dir() {
            continue;
        }
        let candidate = root.join(skill.as_str());
        if candidate.is_dir() && candidate.join("SKILL.md").is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Determine whether a Hub skill is a self-developed source and return its source path.
///
/// Recognizes BOTH:
/// 1. Explicitly declared entries in `manifest.dev_sources`, AND
/// 2. Manually symlinked entries in `hub_dir/<skill>` pointing outside `hub_dir`
///    (e.g., `ln -s ~/dev/skills/foo ~/.agents/skills/foo`).
pub fn resolve_dev_source_path(
    manifest: &Manifest,
    hub_dir: &Path,
    skill: &SkillName,
) -> Option<PathBuf> {
    if let Some(declared) = manifest.dev_sources.get(skill) {
        return Some(declared.clone());
    }
    let hub_entry = hub_dir.join(skill.as_str());
    let meta = std::fs::symlink_metadata(&hub_entry).ok()?;
    if !meta.file_type().is_symlink() {
        return None;
    }
    let target = std::fs::canonicalize(&hub_entry).ok()?;
    let canonical_hub = std::fs::canonicalize(hub_dir).unwrap_or_else(|_| hub_dir.to_path_buf());
    if target.starts_with(&canonical_hub) {
        return None;
    }
    Some(target)
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn skill_name_validation_accepts_valid_and_rejects_unsafe() {
        for ok in ["git-workflow", "mysql_table_standard", "a-stock-2026"] {
            assert!(SkillName::new(ok).is_ok(), "expected '{ok}' valid");
        }
        for bad in [
            "",
            ".hidden",
            "..",
            "../escape",
            "a/b",
            "a\\b",
            " leading",
            "trailing ",
        ] {
            assert!(SkillName::new(bad).is_err(), "expected '{bad}' rejected");
        }
    }

    #[test]
    fn parse_frontmatter_handles_quoted_unquoted_and_multiline() {
        let md = r#"---
name: "git-workflow"
description: >
  Safe multi-agent git workflow
  that prevents conflicts.
---
# Body
"#;
        let meta = parse_frontmatter(md);
        assert_eq!(meta.name.as_deref(), Some("git-workflow"));
        assert_eq!(
            meta.description.as_deref(),
            Some("Safe multi-agent git workflow that prevents conflicts.")
        );
    }

    #[test]
    fn read_skill_metadata_degrades_gracefully_when_missing_or_malformed() {
        let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
        let empty_meta = read_skill_metadata(tmp.path());
        assert!(!empty_meta.has_skill_md);
        assert_eq!(empty_meta.name, None);

        std::fs::write(tmp.path().join("SKILL.md"), "# No frontmatter at all\n")
            .unwrap_or_else(|e| panic!("{e}"));
        let no_fm = read_skill_metadata(tmp.path());
        assert!(no_fm.has_skill_md);
        assert_eq!(no_fm.name, None);
    }
}
