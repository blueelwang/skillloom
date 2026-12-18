use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use skillloom_ssot_engine::SkillName;
use walkdir::WalkDir;

use crate::error::LifecycleError;

/// Parsed origin specification for `PackageManager::install`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum InstallSource {
    LocalDir {
        path: PathBuf,
    },
    Archive {
        path: PathBuf,
    },
    Git {
        url: String,
        git_ref: Option<String>,
        subdir: Option<String>,
    },
    SkillsSh {
        owner: String,
        repo: String,
        skill: Option<String>,
    },
}

impl InstallSource {
    pub fn description(&self) -> String {
        match self {
            Self::LocalDir { path } | Self::Archive { path } => path.display().to_string(),
            Self::Git { url, .. } => url.clone(),
            Self::SkillsSh { owner, repo, skill } => match skill {
                Some(s) => format!("{owner}/{repo}@{s}"),
                None => format!("{owner}/{repo}"),
            },
        }
    }
}

fn strip_surrounding_quotes(raw: &str) -> &str {
    let mut s = raw.trim();
    loop {
        if s.len() >= 2
            && ((s.starts_with('"') && s.ends_with('"'))
                || (s.starts_with('\'') && s.ends_with('\'')))
        {
            s = s[1..s.len() - 1].trim();
        } else {
            break;
        }
    }
    s
}

fn is_windows_abs_or_rel_path(s: &str) -> bool {
    let bytes = s.as_bytes();
    // Drive-letter path: `C:\...` or `C:/...`
    let has_drive = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/');
    has_drive
        || s.starts_with(r"\\")
        || s.starts_with(r".\")
        || s.starts_with(r"..\")
        || s.starts_with(r"~\")
}

/// Parse a user-supplied source string into a structured `InstallSource`.
///
/// Supported formats:
/// - Git URLs: `https://...`, `http://...`, `ssh://...`, `git@...`, `file://...`
/// - Local `.zip` / `.skill` archives (existing file or explicit `.zip`/`.skill` path)
/// - Local directories (`./...`, `/...`, `~/...`, `C:\...`, `\\server\...`, or existing directory on disk)
/// - `skills.sh` shorthand: `owner/repo` or `owner/repo@skill-name`
pub fn parse_source(raw: &str) -> Result<InstallSource, LifecycleError> {
    let trimmed = strip_surrounding_quotes(raw);
    if trimmed.is_empty() {
        return Err(LifecycleError::InvalidSource(raw.to_string()));
    }

    // 1. Explicit Git URLs
    if trimmed.starts_with("https://")
        || trimmed.starts_with("http://")
        || trimmed.starts_with("ssh://")
        || trimmed.starts_with("git@")
        || trimmed.starts_with("file://")
    {
        return Ok(InstallSource::Git {
            url: trimmed.to_string(),
            git_ref: None,
            subdir: None,
        });
    }

    // 2. Local archive (.zip / .skill)
    let path = PathBuf::from(trimmed);
    let is_archive_ext = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("zip") || ext.eq_ignore_ascii_case("skill"));
    if is_archive_ext {
        return Ok(InstallSource::Archive { path });
    }

    // 3. Explicit local path (Unix or Windows) or existing directory
    if trimmed.starts_with('/')
        || trimmed.starts_with("./")
        || trimmed.starts_with("../")
        || trimmed.starts_with("~/")
        || is_windows_abs_or_rel_path(trimmed)
        || path.is_dir()
    {
        return Ok(InstallSource::LocalDir { path });
    }

    // 4. skills.sh shorthand: owner/repo[@skill]
    if let Some((owner_repo, skill_part)) = split_shorthand(trimmed) {
        let mut parts = owner_repo.split('/');
        let owner = parts.next().unwrap_or("");
        let repo = parts.next().unwrap_or("");
        let extra = parts.next();
        if extra.is_none() && is_valid_gh_segment(owner) && is_valid_gh_segment(repo) {
            return Ok(InstallSource::SkillsSh {
                owner: owner.to_string(),
                repo: repo.to_string(),
                skill: skill_part.map(String::from),
            });
        }
    }

    Err(LifecycleError::InvalidSource(raw.to_string()))
}

fn split_shorthand(raw: &str) -> Option<(&str, Option<&str>)> {
    if let Some((left, right)) = raw.split_once('@') {
        if right.is_empty() || right.contains('/') {
            return None;
        }
        Some((left, Some(right)))
    } else {
        Some((raw, None))
    }
}

fn is_valid_gh_segment(seg: &str) -> bool {
    !seg.is_empty()
        && !seg.starts_with('.')
        && seg
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// Discovered skill candidate inside a staged directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredSkill {
    pub name: SkillName,
    pub dir: PathBuf,
    /// Relative path inside the staging root (e.g. `""` for root skill, or `"skills/find-skills"`).
    pub rel_subdir: Option<String>,
}

/// Discover all directories containing a `SKILL.md` inside `root`.
///
/// Handles both:
/// - Single-skill directories (`root/SKILL.md`, using `fallback_name` or directory basename)
/// - Multi-skill repositories/archives (`root/skills/<name>/SKILL.md` or `<name>/SKILL.md`)
pub fn discover_skills(
    root: &Path,
    fallback_name: Option<&str>,
) -> Result<BTreeMap<SkillName, DiscoveredSkill>, LifecycleError> {
    let mut found = BTreeMap::new();

    if root.join("SKILL.md").is_file() {
        let dir_name = fallback_name
            .map(String::from)
            .or_else(|| root.file_name().map(|n| n.to_string_lossy().to_string()))
            .ok_or_else(|| LifecycleError::NoSkillsFound(root.display().to_string()))?;
        let name = SkillName::new(dir_name)?;
        found.insert(
            name.clone(),
            DiscoveredSkill {
                name,
                dir: root.to_path_buf(),
                rel_subdir: None,
            },
        );
        return Ok(found);
    }

    let walker = WalkDir::new(root)
        .max_depth(4)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|e| {
            if e.depth() == 0 {
                return true;
            }
            let fname = e.file_name().to_string_lossy();
            !fname.starts_with('.') && fname != "node_modules" && fname != "__MACOSX"
        });

    for entry_res in walker {
        let entry = entry_res.map_err(|e| {
            LifecycleError::Engine(skillloom_ssot_engine::EngineError::Walk {
                path: root.to_path_buf(),
                message: e.to_string(),
            })
        })?;
        if entry.file_type().is_file() && entry.file_name() == "SKILL.md" {
            let Some(parent) = entry.path().parent() else {
                continue;
            };
            let Some(folder_name) = parent.file_name().map(|n| n.to_string_lossy().to_string())
            else {
                continue;
            };
            let Ok(name) = SkillName::new(folder_name) else {
                continue;
            };
            let rel_subdir = parent
                .strip_prefix(root)
                .ok()
                .filter(|p| !p.as_os_str().is_empty())
                .map(|p| {
                    p.components()
                        .map(|c| c.as_os_str().to_string_lossy())
                        .collect::<Vec<_>>()
                        .join("/")
                });
            found.insert(
                name.clone(),
                DiscoveredSkill {
                    name,
                    dir: parent.to_path_buf(),
                    rel_subdir,
                },
            );
        }
    }

    Ok(found)
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn parse_source_classifies_all_supported_formats() {
        assert_eq!(
            parse_source("vercel-labs/agent-skills").unwrap_or_else(|e| panic!("{e}")),
            InstallSource::SkillsSh {
                owner: "vercel-labs".to_string(),
                repo: "agent-skills".to_string(),
                skill: None,
            }
        );
        assert_eq!(
            parse_source("vercel-labs/agent-skills@find-skills").unwrap_or_else(|e| panic!("{e}")),
            InstallSource::SkillsSh {
                owner: "vercel-labs".to_string(),
                repo: "agent-skills".to_string(),
                skill: Some("find-skills".to_string()),
            }
        );
        assert!(matches!(
            parse_source("https://gitlab.internal.corp/team/skills.git")
                .unwrap_or_else(|e| panic!("{e}")),
            InstallSource::Git { .. }
        ));
        assert!(matches!(
            parse_source("git@github.com:org/repo.git").unwrap_or_else(|e| panic!("{e}")),
            InstallSource::Git { .. }
        ));
        assert!(matches!(
            parse_source("./dist/git-workflow.skill").unwrap_or_else(|e| panic!("{e}")),
            InstallSource::Archive { .. }
        ));
        assert!(matches!(
            parse_source("/Users/wym/dev/skills/git-workflow").unwrap_or_else(|e| panic!("{e}")),
            InstallSource::LocalDir { .. }
        ));
        assert!(parse_source("").is_err());
        assert!(parse_source("not-a-valid-source").is_err());
    }

    #[test]
    fn discover_skills_handles_single_and_monorepo_layouts() {
        let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
        // Single skill
        let single = tmp.path().join("my-skill");
        std::fs::create_dir_all(&single).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(single.join("SKILL.md"), "# Single\n").unwrap_or_else(|e| panic!("{e}"));
        let found_single = discover_skills(&single, None).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(found_single.len(), 1);
        assert!(
            found_single
                .contains_key(&SkillName::new("my-skill").unwrap_or_else(|e| panic!("{e}")))
        );

        // Multi-skill monorepo
        let mono = tmp.path().join("repo");
        for name in ["alpha", "beta"] {
            let d = mono.join("skills").join(name);
            std::fs::create_dir_all(&d).unwrap_or_else(|e| panic!("{e}"));
            std::fs::write(d.join("SKILL.md"), format!("# {name}\n"))
                .unwrap_or_else(|e| panic!("{e}"));
        }
        let found_mono = discover_skills(&mono, None).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(found_mono.len(), 2);
        let alpha = found_mono
            .get(&SkillName::new("alpha").unwrap_or_else(|e| panic!("{e}")))
            .unwrap_or_else(|| panic!("alpha missing"));
        assert_eq!(alpha.rel_subdir.as_deref(), Some("skills/alpha"));
    }
}
