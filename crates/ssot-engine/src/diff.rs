use std::collections::BTreeSet;
use std::path::Path;

use serde::{Deserialize, Serialize};
use similar::TextDiff;

use crate::error::EngineError;
use crate::hash::{collect_tree_files, hash_dir};

/// Structural diff between two skill directories (`left` -> `right`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirDiff {
    pub left_hash: String,
    pub right_hash: String,
    pub identical: bool,
    pub files: Vec<FileDiff>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileDiffStatus {
    Added,
    Removed,
    Modified,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FileDiffContent {
    Text {
        unified_diff: String,
    },
    Binary {
        left_size: Option<u64>,
        right_size: Option<u64>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileDiff {
    pub rel_path: String,
    pub status: FileDiffStatus,
    pub content: FileDiffContent,
}

/// Compare two skill directories and produce a structured file-level + unified text diff.
pub fn diff_dirs(left: &Path, right: &Path) -> Result<DirDiff, EngineError> {
    let left_hash = hash_dir(left)?;
    let right_hash = hash_dir(right)?;

    if left_hash == right_hash {
        return Ok(DirDiff {
            left_hash,
            right_hash,
            identical: true,
            files: Vec::new(),
        });
    }

    let left_files = collect_tree_files(left)?;
    let right_files = collect_tree_files(right)?;

    let mut all_keys: BTreeSet<&String> = BTreeSet::new();
    all_keys.extend(left_files.keys());
    all_keys.extend(right_files.keys());

    let mut diffs = Vec::new();

    for rel_path in all_keys {
        match (left_files.get(rel_path), right_files.get(rel_path)) {
            (None, Some(rp)) => {
                let bytes = std::fs::read(rp).map_err(|source| EngineError::io(rp, source))?;
                let content = match std::str::from_utf8(&bytes) {
                    Ok(text) => FileDiffContent::Text {
                        unified_diff: build_unified_diff(rel_path, "", text),
                    },
                    Err(_) => FileDiffContent::Binary {
                        left_size: None,
                        right_size: Some(bytes.len() as u64),
                    },
                };
                diffs.push(FileDiff {
                    rel_path: rel_path.clone(),
                    status: FileDiffStatus::Added,
                    content,
                });
            }
            (Some(lp), None) => {
                let bytes = std::fs::read(lp).map_err(|source| EngineError::io(lp, source))?;
                let content = match std::str::from_utf8(&bytes) {
                    Ok(text) => FileDiffContent::Text {
                        unified_diff: build_unified_diff(rel_path, text, ""),
                    },
                    Err(_) => FileDiffContent::Binary {
                        left_size: Some(bytes.len() as u64),
                        right_size: None,
                    },
                };
                diffs.push(FileDiff {
                    rel_path: rel_path.clone(),
                    status: FileDiffStatus::Removed,
                    content,
                });
            }
            (Some(lp), Some(rp)) => {
                let lbytes = std::fs::read(lp).map_err(|source| EngineError::io(lp, source))?;
                let rbytes = std::fs::read(rp).map_err(|source| EngineError::io(rp, source))?;
                if lbytes == rbytes {
                    continue;
                }
                let content = match (std::str::from_utf8(&lbytes), std::str::from_utf8(&rbytes)) {
                    (Ok(lt), Ok(rt)) => FileDiffContent::Text {
                        unified_diff: build_unified_diff(rel_path, lt, rt),
                    },
                    _ => FileDiffContent::Binary {
                        left_size: Some(lbytes.len() as u64),
                        right_size: Some(rbytes.len() as u64),
                    },
                };
                diffs.push(FileDiff {
                    rel_path: rel_path.clone(),
                    status: FileDiffStatus::Modified,
                    content,
                });
            }
            (None, None) => {}
        }
    }

    Ok(DirDiff {
        left_hash,
        right_hash,
        identical: false,
        files: diffs,
    })
}

fn build_unified_diff(rel_path: &str, left: &str, right: &str) -> String {
    TextDiff::from_lines(left, right)
        .unified_diff()
        .context_radius(3)
        .header(&format!("a/{rel_path}"), &format!("b/{rel_path}"))
        .to_string()
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn diff_dirs_reports_identical_for_equal_trees() {
        let a = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
        let b = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(a.path().join("SKILL.md"), "same\n").unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(b.path().join("SKILL.md"), "same\n").unwrap_or_else(|e| panic!("{e}"));

        let d = diff_dirs(a.path(), b.path()).unwrap_or_else(|e| panic!("{e}"));
        assert!(d.identical);
        assert!(d.files.is_empty());
    }

    #[test]
    fn diff_dirs_detects_added_removed_modified_and_binary_files() {
        let left = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
        let right = TempDir::new().unwrap_or_else(|e| panic!("{e}"));

        std::fs::write(left.path().join("SKILL.md"), "line 1\nold line\n")
            .unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(left.path().join("removed.txt"), "bye\n").unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(left.path().join("blob.bin"), [0xff, 0x00, 0xfe])
            .unwrap_or_else(|e| panic!("{e}"));

        std::fs::write(right.path().join("SKILL.md"), "line 1\nnew line\n")
            .unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(right.path().join("added.txt"), "hello\n").unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(right.path().join("blob.bin"), [0xff, 0x00, 0xfe, 0x01])
            .unwrap_or_else(|e| panic!("{e}"));

        let d = diff_dirs(left.path(), right.path()).unwrap_or_else(|e| panic!("{e}"));
        assert!(!d.identical);
        assert_eq!(d.files.len(), 4);

        let find = |p: &str| {
            d.files
                .iter()
                .find(|f| f.rel_path == p)
                .unwrap_or_else(|| panic!("missing diff for {p}"))
        };

        assert_eq!(find("added.txt").status, FileDiffStatus::Added);
        assert_eq!(find("removed.txt").status, FileDiffStatus::Removed);

        let skill_diff = find("SKILL.md");
        assert_eq!(skill_diff.status, FileDiffStatus::Modified);
        match &skill_diff.content {
            FileDiffContent::Text { unified_diff } => {
                assert!(unified_diff.contains("-old line"));
                assert!(unified_diff.contains("+new line"));
            }
            FileDiffContent::Binary { .. } => panic!("SKILL.md should be text diff"),
        }

        let bin_diff = find("blob.bin");
        assert_eq!(bin_diff.status, FileDiffStatus::Modified);
        assert_eq!(
            bin_diff.content,
            FileDiffContent::Binary {
                left_size: Some(3),
                right_size: Some(4),
            }
        );
    }
}
