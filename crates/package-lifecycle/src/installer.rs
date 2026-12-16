use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use skillloom_agent_registry::{AgentId, DiscoveryMode, SyncMode};
use skillloom_ssot_engine::{EngineError, SkillName, SsotEngine};
use tempfile::TempDir;

use crate::archive::extract_archive;
use crate::error::LifecycleError;
use crate::lockfile::{LockedSkill, LockedSource, load_lockfile};
use crate::source::{DiscoveredSkill, InstallSource, discover_skills};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallOptions {
    /// Select specific skill name(s) when source contains multiple skills.
    pub select_skills: Vec<SkillName>,
    /// Target `DedicatedDir` agents to enable & link immediately after install.
    pub target_agents: Vec<AgentId>,
    /// When installing from `LocalDir`, mount as a `dev_source` symlink instead of copying into Hub.
    pub link_as_dev: bool,
    /// Overwrite an existing Hub skill (previous version is backed up in Transaction).
    pub force: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledSkillInfo {
    pub skill: SkillName,
    pub hub_path: PathBuf,
    pub content_hash: String,
    pub commit_sha: Option<String>,
    pub linked_as_dev: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallResult {
    pub installed: Vec<InstalledSkillInfo>,
    pub linked_agents: Vec<AgentId>,
    pub tx_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum UpdateStatus {
    UpToDate {
        commit_sha: String,
    },
    UpdateAvailable {
        current_sha: String,
        remote_sha: String,
    },
    NotTrackable {
        reason: String,
    },
    CheckFailed {
        error: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillUpdateCheck {
    pub skill: SkillName,
    pub result: UpdateStatus,
}

struct StagedSource {
    _staging_guard: Option<TempDir>,
    discovered: Vec<DiscoveredSkill>,
    commit_sha: Option<String>,
}

/// Install one or more skills from `source` into Hub (or as `dev_source`) and optionally link agents.
pub fn install_from_source(
    engine: &SsotEngine,
    lockfile_path: &Path,
    source: &InstallSource,
    opts: InstallOptions,
) -> Result<InstallResult, LifecycleError> {
    if opts.link_as_dev {
        return install_local_as_dev(engine, source, opts);
    }

    let staged = stage_and_discover(source, &opts.select_skills)?;
    let hub_dir = engine.registry().hub_dir();
    let mut manifest = engine.load_manifest()?;
    let mut lockfile = load_lockfile(lockfile_path)?;

    // Pre-flight conflict check before mutating anything on disk.
    for item in &staged.discovered {
        let hub_dest = hub_dir.join(item.name.as_str());
        if hub_dest.symlink_metadata().is_ok() && !opts.force {
            return Err(LifecycleError::AlreadyInstalled(item.name.clone()));
        }
    }

    let mut tx = engine
        .journal()
        .begin(format!("install from {}", source.description()));
    let now = Utc::now();
    let mut installed = Vec::with_capacity(staged.discovered.len());

    for item in &staged.discovered {
        let hub_dest = hub_dir.join(item.name.as_str());
        if let Ok(meta) = std::fs::symlink_metadata(&hub_dest) {
            if meta.file_type().is_symlink() {
                tx.remove_symlink(&hub_dest)?;
            } else if meta.is_dir() {
                tx.backup_dir(&hub_dest, "hub-overwrite")?;
            }
        }
        tx.copy_dir(&item.dir, &hub_dest)?;
        let content_hash = SsotEngine::hash_dir(&hub_dest)?;

        let installed_at = lockfile
            .skills
            .get(&item.name)
            .map(|prev| prev.installed_at)
            .unwrap_or(now);

        let locked_source = build_locked_source(source, item.rel_subdir.clone());
        lockfile.skills.insert(
            item.name.clone(),
            LockedSkill {
                source: locked_source,
                commit_sha: staged.commit_sha.clone(),
                content_hash: content_hash.clone(),
                installed_at,
                updated_at: now,
            },
        );

        installed.push(InstalledSkillInfo {
            skill: item.name.clone(),
            hub_path: hub_dest,
            content_hash,
            commit_sha: staged.commit_sha.clone(),
            linked_as_dev: false,
        });
    }

    // Attach to requested DedicatedDir target agents inside the same transaction.
    let (linked_agents, manifest_changed) = attach_target_agents(
        engine,
        &mut manifest,
        &mut tx,
        &installed,
        &opts.target_agents,
    )?;

    if manifest_changed {
        let serialized =
            toml::to_string_pretty(&manifest).map_err(|err| EngineError::ManifestSerialize {
                path: engine.manifest_path().to_path_buf(),
                source: err,
            })?;
        tx.write_manifest(engine.manifest_path(), &serialized)?;
    }

    let lock_serialized =
        toml::to_string_pretty(&lockfile).map_err(|err| LifecycleError::LockfileSerialize {
            path: lockfile_path.to_path_buf(),
            source: err,
        })?;
    tx.write_manifest(lockfile_path, &lock_serialized)?;

    let record = tx.commit()?;
    Ok(InstallResult {
        installed,
        linked_agents,
        tx_id: Some(record.id),
    })
}

fn install_local_as_dev(
    engine: &SsotEngine,
    source: &InstallSource,
    opts: InstallOptions,
) -> Result<InstallResult, LifecycleError> {
    let InstallSource::LocalDir { path } = source else {
        return Err(LifecycleError::LinkAsDevRequiresLocalDir);
    };
    let canonical = std::fs::canonicalize(path).map_err(|err| LifecycleError::io(path, err))?;
    if !canonical.join("SKILL.md").is_file() {
        return Err(LifecycleError::NoSkillsFound(
            canonical.display().to_string(),
        ));
    }
    let dir_name = canonical
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .ok_or_else(|| LifecycleError::InvalidSource(canonical.display().to_string()))?;
    let skill = SkillName::new(dir_name)?;
    let hub_link = engine.registry().hub_dir().join(skill.as_str());

    if hub_link.symlink_metadata().is_ok() && !opts.force {
        return Err(LifecycleError::AlreadyInstalled(skill));
    }

    let mut manifest = engine.load_manifest()?;
    let mut tx = engine.journal().begin(format!("mount dev skill {skill}"));

    if let Ok(meta) = std::fs::symlink_metadata(&hub_link) {
        if meta.file_type().is_symlink() {
            tx.remove_symlink(&hub_link)?;
        } else if meta.is_dir() {
            tx.backup_dir(&hub_link, "hub-overwrite")?;
        }
    }
    tx.create_symlink(&hub_link, &canonical)?;
    manifest
        .dev_sources
        .insert(skill.clone(), canonical.clone());
    if let Some(parent) = canonical.parent() {
        let parent_buf = parent.to_path_buf();
        if !manifest.dev_roots.contains(&parent_buf) {
            manifest.dev_roots.push(parent_buf);
        }
    }

    let content_hash = SsotEngine::hash_dir(&canonical)?;
    let installed = vec![InstalledSkillInfo {
        skill,
        hub_path: hub_link,
        content_hash,
        commit_sha: None,
        linked_as_dev: true,
    }];

    let (linked_agents, _) = attach_target_agents(
        engine,
        &mut manifest,
        &mut tx,
        &installed,
        &opts.target_agents,
    )?;

    let serialized =
        toml::to_string_pretty(&manifest).map_err(|err| EngineError::ManifestSerialize {
            path: engine.manifest_path().to_path_buf(),
            source: err,
        })?;
    tx.write_manifest(engine.manifest_path(), &serialized)?;

    let record = tx.commit()?;
    Ok(InstallResult {
        installed,
        linked_agents,
        tx_id: Some(record.id),
    })
}

fn attach_target_agents(
    engine: &SsotEngine,
    manifest: &mut skillloom_ssot_engine::Manifest,
    tx: &mut skillloom_ssot_engine::journal::TransactionBuilder,
    installed: &[InstalledSkillInfo],
    target_agents: &[AgentId],
) -> Result<(Vec<AgentId>, bool), LifecycleError> {
    let mut linked_agents = BTreeSet::new();
    let mut manifest_changed = false;

    for agent_id in target_agents {
        let spec = engine
            .registry()
            .get(agent_id.as_str())
            .ok_or_else(|| EngineError::UnknownAgent(agent_id.to_string()))?;
        if spec.discovery != DiscoveryMode::DedicatedDir {
            continue; // NativeHub/HubOnly agents see Hub automatically
        }
        let Some(skills_dir) = &spec.skills_dir else {
            continue;
        };
        let policy = manifest.targets.entry(agent_id.clone()).or_default();
        let sync_mode = policy.sync_mode_override.unwrap_or(spec.sync_mode);

        for info in installed {
            if policy.skills.insert(info.skill.clone()) {
                manifest_changed = true;
            }
            let dest = skills_dir.join(info.skill.as_str());
            if let Ok(meta) = std::fs::symlink_metadata(&dest) {
                if meta.file_type().is_symlink() {
                    tx.remove_symlink(&dest)?;
                } else if meta.is_dir() {
                    tx.backup_dir(&dest, agent_id.as_str())?;
                }
            }
            match sync_mode {
                SyncMode::Symlink => tx.create_symlink(&dest, &info.hub_path)?,
                SyncMode::Copy => tx.copy_dir(&info.hub_path, &dest)?,
            }
            linked_agents.insert(agent_id.clone());
        }
    }

    Ok((linked_agents.into_iter().collect(), manifest_changed))
}

fn stage_and_discover(
    source: &InstallSource,
    explicit_select: &[SkillName],
) -> Result<StagedSource, LifecycleError> {
    let (staging_guard, scan_root, commit_sha, implicit_skill, fallback_name) = match source {
        InstallSource::LocalDir { path } => {
            if !path.is_dir() {
                return Err(LifecycleError::InvalidSource(path.display().to_string()));
            }
            (None, path.clone(), None, None, None)
        }
        InstallSource::Archive { path } => {
            let tmp = TempDir::new().map_err(|err| LifecycleError::io(path, err))?;
            extract_archive(path, tmp.path())?;
            let stem = path.file_stem().map(|s| s.to_string_lossy().to_string());
            let root = tmp.path().to_path_buf();
            (Some(tmp), root, None, None, stem)
        }
        InstallSource::Git {
            url,
            git_ref,
            subdir,
        } => {
            let tmp = TempDir::new().map_err(|err| LifecycleError::io(Path::new("."), err))?;
            let sha = clone_git_repo(url, git_ref.as_deref(), tmp.path())?;
            let scan = match subdir {
                Some(sub) => tmp.path().join(sub),
                None => tmp.path().to_path_buf(),
            };
            let fallback = subdir
                .as_deref()
                .and_then(|s| Path::new(s).file_name())
                .map(|n| n.to_string_lossy().to_string())
                .or_else(|| repo_basename(url));
            (Some(tmp), scan, Some(sha), None, fallback)
        }
        InstallSource::SkillsSh { owner, repo, skill } => {
            let url = format!("https://github.com/{owner}/{repo}.git");
            let tmp = TempDir::new().map_err(|err| LifecycleError::io(Path::new("."), err))?;
            let sha = clone_git_repo(&url, None, tmp.path())?;
            let scan = tmp.path().to_path_buf();
            (
                Some(tmp),
                scan,
                Some(sha),
                skill.clone(),
                Some(repo.clone()),
            )
        }
    };

    let all_found = discover_skills(&scan_root, fallback_name.as_deref())?;
    if all_found.is_empty() {
        return Err(LifecycleError::NoSkillsFound(source.description()));
    }

    let wanted: Vec<String> = if !explicit_select.is_empty() {
        explicit_select
            .iter()
            .map(|s| s.as_str().to_string())
            .collect()
    } else if let Some(s) = implicit_skill {
        vec![s]
    } else {
        Vec::new()
    };

    let selected: Vec<DiscoveredSkill> = if wanted.is_empty() {
        all_found.into_values().collect()
    } else {
        let available: Vec<String> = all_found.keys().map(|k| k.to_string()).collect();
        let mut chosen = Vec::with_capacity(wanted.len());
        for w in wanted {
            let key = SkillName::new(w.clone())?;
            match all_found.get(&key) {
                Some(found) => chosen.push(found.clone()),
                None => {
                    return Err(LifecycleError::RequestedSkillNotFound {
                        skill: w,
                        source_desc: source.description(),
                        available,
                    });
                }
            }
        }
        chosen
    };

    Ok(StagedSource {
        _staging_guard: staging_guard,
        discovered: selected,
        commit_sha,
    })
}

fn build_locked_source(source: &InstallSource, discovered_subdir: Option<String>) -> LockedSource {
    match source {
        InstallSource::LocalDir { path } => LockedSource::LocalDir { path: path.clone() },
        InstallSource::Archive { path } => LockedSource::Archive { path: path.clone() },
        InstallSource::Git {
            url,
            git_ref,
            subdir,
        } => LockedSource::Git {
            url: url.clone(),
            git_ref: git_ref.clone(),
            subdir: subdir.clone().or(discovered_subdir),
        },
        InstallSource::SkillsSh { owner, repo, .. } => LockedSource::SkillsSh {
            owner: owner.clone(),
            repo: repo.clone(),
            subdir: discovered_subdir,
        },
    }
}

fn repo_basename(url: &str) -> Option<String> {
    let trimmed = url.trim_end_matches('/');
    let seg = trimmed.rsplit(['/', ':']).next()?;
    let clean = seg.strip_suffix(".git").unwrap_or(seg);
    if clean.is_empty() {
        None
    } else {
        Some(clean.to_string())
    }
}

fn clone_git_repo(url: &str, git_ref: Option<&str>, dest: &Path) -> Result<String, LifecycleError> {
    let dest_str = dest.to_string_lossy().to_string();
    match git_ref {
        None => {
            run_git(&["clone", "--depth", "1", url, &dest_str], None)?;
        }
        Some(r) => {
            // Try shallow branch/tag clone first; fall back to full clone + checkout for raw commit SHAs.
            let shallow = run_git(
                &["clone", "--depth", "1", "--branch", r, url, &dest_str],
                None,
            );
            if shallow.is_err() {
                if dest.exists() {
                    let _ = std::fs::remove_dir_all(dest);
                    let _ = std::fs::create_dir_all(dest);
                }
                run_git(&["clone", url, &dest_str], None)?;
                run_git(&["checkout", r], Some(dest))?;
            }
        }
    }
    run_git(&["rev-parse", "HEAD"], Some(dest))
}

/// Check remote updates for locked skills via lightweight `git ls-remote`.
pub fn check_updates(
    lockfile_path: &Path,
    skills: Option<&[SkillName]>,
) -> Result<Vec<SkillUpdateCheck>, LifecycleError> {
    let lockfile = load_lockfile(lockfile_path)?;
    let filter: Option<BTreeSet<&SkillName>> = skills.map(|s| s.iter().collect());

    let mut results = Vec::new();
    for (skill, entry) in &lockfile.skills {
        if let Some(f) = &filter
            && !f.contains(skill)
        {
            continue;
        }
        let status = match &entry.source {
            LockedSource::Git { url, git_ref, .. } => {
                check_git_remote(url, git_ref.as_deref(), entry.commit_sha.as_deref())
            }
            LockedSource::SkillsSh { owner, repo, .. } => {
                let url = format!("https://github.com/{owner}/{repo}.git");
                check_git_remote(&url, None, entry.commit_sha.as_deref())
            }
            LockedSource::LocalDir { .. } => UpdateStatus::NotTrackable {
                reason: "installed from local directory".to_string(),
            },
            LockedSource::Archive { .. } => UpdateStatus::NotTrackable {
                reason: "installed from local archive".to_string(),
            },
        };
        results.push(SkillUpdateCheck {
            skill: skill.clone(),
            result: status,
        });
    }

    Ok(results)
}

fn check_git_remote(url: &str, git_ref: Option<&str>, current_sha: Option<&str>) -> UpdateStatus {
    let target_ref = git_ref.unwrap_or("HEAD");
    match run_git(&["ls-remote", url, target_ref], None) {
        Ok(out) => {
            let remote_sha = out
                .lines()
                .next()
                .and_then(|l| l.split_whitespace().next())
                .unwrap_or("")
                .to_string();
            if remote_sha.is_empty() {
                return UpdateStatus::CheckFailed {
                    error: format!("remote ref '{target_ref}' not found on {url}"),
                };
            }
            match current_sha {
                Some(cur) if cur == remote_sha => UpdateStatus::UpToDate {
                    commit_sha: remote_sha,
                },
                Some(cur) => UpdateStatus::UpdateAvailable {
                    current_sha: cur.to_string(),
                    remote_sha,
                },
                None => UpdateStatus::UpdateAvailable {
                    current_sha: "unknown".to_string(),
                    remote_sha,
                },
            }
        }
        Err(e) => UpdateStatus::CheckFailed {
            error: e.to_string(),
        },
    }
}

/// Transactionally update a locked Git / `skills.sh` skill in Hub (reversible via `engine.undo`).
pub fn update_skill(
    engine: &SsotEngine,
    lockfile_path: &Path,
    skill: &SkillName,
) -> Result<InstallResult, LifecycleError> {
    let lockfile = load_lockfile(lockfile_path)?;
    let locked = lockfile
        .skills
        .get(skill)
        .ok_or_else(|| LifecycleError::NotUpdatable(skill.clone()))?;

    let source = match &locked.source {
        LockedSource::Git {
            url,
            git_ref,
            subdir,
        } => InstallSource::Git {
            url: url.clone(),
            git_ref: git_ref.clone(),
            subdir: subdir.clone(),
        },
        LockedSource::SkillsSh { owner, repo, .. } => InstallSource::SkillsSh {
            owner: owner.clone(),
            repo: repo.clone(),
            skill: Some(skill.to_string()),
        },
        LockedSource::LocalDir { .. } | LockedSource::Archive { .. } => {
            return Err(LifecycleError::NotUpdatable(skill.clone()));
        }
    };

    install_from_source(
        engine,
        lockfile_path,
        &source,
        InstallOptions {
            select_skills: vec![skill.clone()],
            target_agents: Vec::new(),
            link_as_dev: false,
            force: true,
        },
    )
}

fn run_git(args: &[&str], cwd: Option<&Path>) -> Result<String, LifecycleError> {
    let mut cmd = Command::new("git");
    cmd.args(args).env("GIT_TERMINAL_PROMPT", "0");
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    let out = cmd.output().map_err(|source| LifecycleError::GitExec {
        args: args.iter().map(|s| (*s).to_string()).collect(),
        source,
    })?;
    if !out.status.success() {
        return Err(LifecycleError::GitFailed {
            args: args.iter().map(|s| (*s).to_string()).collect(),
            stderr: String::from_utf8_lossy(&out.stderr).trim().to_string(),
        });
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}
