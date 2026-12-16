use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use skillloom_agent_registry::{AgentId, SyncMode};

use crate::error::EngineError;
use crate::skill::SkillName;

pub const CURRENT_MANIFEST_VERSION: u32 = 1;

/// Declarative SSOT manifest stored at `~/.config/skillloom/manifest.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    #[serde(default = "default_version")]
    pub version: u32,
    /// Directories where self-developed skills live (e.g. `~/dev/skills`).
    #[serde(default)]
    pub dev_roots: Vec<PathBuf>,
    /// Explicitly mounted self-developed skills mapped to their source paths.
    #[serde(default)]
    pub dev_sources: BTreeMap<SkillName, PathBuf>,
    /// Per-agent distribution policies keyed by `AgentId`.
    #[serde(default)]
    pub targets: BTreeMap<AgentId, TargetPolicy>,
}

fn default_version() -> u32 {
    CURRENT_MANIFEST_VERSION
}

impl Default for Manifest {
    fn default() -> Self {
        Self {
            version: CURRENT_MANIFEST_VERSION,
            dev_roots: Vec::new(),
            dev_sources: BTreeMap::new(),
            targets: BTreeMap::new(),
        }
    }
}

/// Per-agent policy declared inside `manifest.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetPolicy {
    /// Hub skills enabled for this agent (used for `DedicatedDir` agents).
    #[serde(default)]
    pub skills: BTreeSet<SkillName>,
    /// Real directories inside this agent's `skills_dir` intentionally kept agent-exclusive.
    #[serde(default)]
    pub allow_local_only: BTreeSet<SkillName>,
    /// Real directories inside this agent's `skills_dir` that intentionally override a hub skill.
    #[serde(default)]
    pub allow_local_override: BTreeSet<SkillName>,
    /// Optional per-agent sync mode override (`symlink` or `copy`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_mode_override: Option<SyncMode>,
}

/// Crash-safe atomic write via sibling temp file + rename.
pub fn atomic_write(path: &Path, content: &[u8]) -> Result<(), EngineError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|source| EngineError::io(parent, source))?;
    }
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".to_string());
    let tmp_name = format!(
        ".{file_name}.tmp.{}.{}",
        std::process::id(),
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
    );
    let tmp_path = path.with_file_name(tmp_name);

    std::fs::write(&tmp_path, content).map_err(|source| EngineError::io(&tmp_path, source))?;
    if let Err(source) = std::fs::rename(&tmp_path, path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(EngineError::io(path, source));
    }
    Ok(())
}

/// Load `manifest.toml`, returning a clean default `Manifest` if the file does not yet exist.
pub fn load_manifest(path: &Path) -> Result<Manifest, EngineError> {
    if !path.exists() {
        return Ok(Manifest::default());
    }
    let raw = std::fs::read_to_string(path).map_err(|source| EngineError::io(path, source))?;
    let manifest: Manifest = toml::from_str(&raw).map_err(|source| EngineError::ManifestParse {
        path: path.to_path_buf(),
        source,
    })?;
    if manifest.version > CURRENT_MANIFEST_VERSION {
        return Err(EngineError::UnsupportedManifestVersion {
            found: manifest.version,
            supported: CURRENT_MANIFEST_VERSION,
        });
    }
    Ok(manifest)
}

/// Serialize and atomically write `manifest.toml`.
pub fn save_manifest(path: &Path, manifest: &Manifest) -> Result<(), EngineError> {
    let serialized =
        toml::to_string_pretty(manifest).map_err(|source| EngineError::ManifestSerialize {
            path: path.to_path_buf(),
            source,
        })?;
    atomic_write(path, serialized.as_bytes())
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn missing_manifest_returns_default_v1() {
        let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
        let m = load_manifest(&tmp.path().join("manifest.toml")).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(m.version, 1);
        assert!(m.dev_sources.is_empty());
        assert!(m.targets.is_empty());
    }

    #[test]
    fn save_and_load_manifest_round_trip_cleanly_without_leftover_tmp() {
        let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
        let path = tmp.path().join("cfg/manifest.toml");

        let mut manifest = Manifest::default();
        manifest.dev_roots.push(PathBuf::from("/dev/skills"));
        manifest.dev_sources.insert(
            SkillName::new("git-workflow").unwrap_or_else(|e| panic!("{e}")),
            PathBuf::from("/dev/skills/git-workflow"),
        );
        let mut claude_policy = TargetPolicy::default();
        claude_policy
            .skills
            .insert(SkillName::new("git-workflow").unwrap_or_else(|e| panic!("{e}")));
        claude_policy.sync_mode_override = Some(SyncMode::Symlink);
        manifest.targets.insert(
            AgentId::new("claude").unwrap_or_else(|e| panic!("{e}")),
            claude_policy,
        );

        save_manifest(&path, &manifest).unwrap_or_else(|e| panic!("{e}"));
        let loaded = load_manifest(&path).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(loaded, manifest);

        let entries: Vec<_> = std::fs::read_dir(tmp.path().join("cfg"))
            .unwrap_or_else(|e| panic!("{e}"))
            .collect();
        assert_eq!(entries.len(), 1, "no leftover temp files should remain");
    }

    #[test]
    fn rejects_unsupported_manifest_version_and_malformed_toml() {
        let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));

        let future = tmp.path().join("future.toml");
        std::fs::write(&future, "version = 99\n").unwrap_or_else(|e| panic!("{e}"));
        assert!(matches!(
            load_manifest(&future),
            Err(EngineError::UnsupportedManifestVersion { found: 99, .. })
        ));

        let bad = tmp.path().join("bad.toml");
        std::fs::write(&bad, "version = [broken").unwrap_or_else(|e| panic!("{e}"));
        assert!(matches!(
            load_manifest(&bad),
            Err(EngineError::ManifestParse { .. })
        ));
    }
}
