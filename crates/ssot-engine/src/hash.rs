use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use walkdir::WalkDir;

use crate::error::EngineError;

const IGNORED_DIRS: &[&str] = &[".git", "__pycache__", "node_modules"];
const IGNORED_FILES: &[&str] = &[".DS_Store", "Thumbs.db"];

fn is_ignored_entry(name: &str, is_dir: bool) -> bool {
    if is_dir {
        IGNORED_DIRS.contains(&name)
    } else {
        IGNORED_FILES.contains(&name)
    }
}

/// Collect all regular files under `root` mapped by normalized forward-slash relative paths.
///
/// Follows the root path itself if `root` is a symlink to a skill directory, while
/// skipping ignored directories (`.git`, `__pycache__`, `node_modules`) and OS noise
/// (`.DS_Store`, `Thumbs.db`).
pub fn collect_tree_files(root: &Path) -> Result<BTreeMap<String, PathBuf>, EngineError> {
    let resolved_root =
        std::fs::canonicalize(root).map_err(|source| EngineError::io(root, source))?;
    let mut files = BTreeMap::new();

    let walker = WalkDir::new(&resolved_root)
        .follow_links(false)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|entry| {
            if entry.depth() == 0 {
                return true;
            }
            let name = entry.file_name().to_string_lossy();
            !is_ignored_entry(&name, entry.file_type().is_dir())
        });

    for entry_res in walker {
        let entry = entry_res.map_err(|e| EngineError::Walk {
            path: root.to_path_buf(),
            message: e.to_string(),
        })?;
        if entry.file_type().is_file() {
            let rel = entry
                .path()
                .strip_prefix(&resolved_root)
                .map_err(|e| EngineError::Walk {
                    path: entry.path().to_path_buf(),
                    message: e.to_string(),
                })?;
            let rel_key = normalize_rel_path(rel);
            files.insert(rel_key, entry.into_path());
        }
    }

    Ok(files)
}

fn normalize_rel_path(rel: &Path) -> String {
    rel.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// Compute a deterministic SHA-256 hex digest of a skill directory's file tree.
pub fn hash_dir(dir: &Path) -> Result<String, EngineError> {
    let files = collect_tree_files(dir)?;
    let mut hasher = Sha256::new();

    for (rel_path, abs_path) in files {
        let bytes =
            std::fs::read(&abs_path).map_err(|source| EngineError::io(&abs_path, source))?;
        hasher.update(rel_path.as_bytes());
        hasher.update([0u8]);
        hasher.update((bytes.len() as u64).to_le_bytes());
        hasher.update(&bytes);
        hasher.update([0u8]);
    }

    let digest = hasher.finalize();
    Ok(hex_encode(&digest))
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn identical_trees_with_different_noise_produce_identical_hash() {
        let a = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
        let b = TempDir::new().unwrap_or_else(|e| panic!("{e}"));

        std::fs::write(a.path().join("SKILL.md"), "# Skill\n").unwrap_or_else(|e| panic!("{e}"));
        std::fs::create_dir_all(a.path().join("scripts")).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(a.path().join("scripts/run.sh"), "echo ok\n")
            .unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(a.path().join(".DS_Store"), "mac-noise-a").unwrap_or_else(|e| panic!("{e}"));
        std::fs::create_dir_all(a.path().join(".git")).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(a.path().join(".git/HEAD"), "ref: refs/heads/main\n")
            .unwrap_or_else(|e| panic!("{e}"));

        std::fs::write(b.path().join("SKILL.md"), "# Skill\n").unwrap_or_else(|e| panic!("{e}"));
        std::fs::create_dir_all(b.path().join("scripts")).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(b.path().join("scripts/run.sh"), "echo ok\n")
            .unwrap_or_else(|e| panic!("{e}"));

        let ha = hash_dir(a.path()).unwrap_or_else(|e| panic!("{e}"));
        let hb = hash_dir(b.path()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(ha, hb);
        assert_eq!(ha.len(), 64);
    }

    #[test]
    fn single_byte_change_alters_directory_hash() {
        let a = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
        let b = TempDir::new().unwrap_or_else(|e| panic!("{e}"));

        std::fs::write(a.path().join("SKILL.md"), "# Skill v1\n").unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(b.path().join("SKILL.md"), "# Skill v2\n").unwrap_or_else(|e| panic!("{e}"));

        let ha = hash_dir(a.path()).unwrap_or_else(|e| panic!("{e}"));
        let hb = hash_dir(b.path()).unwrap_or_else(|e| panic!("{e}"));
        assert_ne!(ha, hb);
    }
}
