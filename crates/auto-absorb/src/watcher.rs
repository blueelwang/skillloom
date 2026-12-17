use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use skillloom_agent_registry::{AgentId, AgentRegistry, DiscoveryMode, SyncMode};
use skillloom_ssot_engine::{SkillName, SsotEngine};

use crate::error::AbsorbError;
use crate::model::{
    AbsorbDecision, AbsorbPolicy, IntakeCandidate, IntakeClassification, WatchConfig, WatchEvent,
};
use crate::queue::PendingQueue;
use crate::resolver::resolve_candidate;
use crate::scanner::classify_candidate;

/// Handle controlling a running background filesystem watcher.
///
/// Automatically signals shutdown and joins the worker thread on `stop()` or `Drop`.
pub struct WatchHandle {
    stop_flag: Arc<AtomicBool>,
    join_handle: Option<JoinHandle<()>>,
    _watcher: RecommendedWatcher,
}

impl WatchHandle {
    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(handle) = self.join_handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for WatchHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

struct WatchedRoot {
    agent: AgentId,
    canonical_dir: PathBuf,
}

struct WatchedDevSource {
    skill: SkillName,
    canonical_dir: PathBuf,
}

/// Start a native OS filesystem watcher over:
/// 1. All installed agent `skills/` directories (reverse-absorb newly dropped real skill folders), and
/// 2. The unified Hub directory (`~/.agents/skills`) + mounted `dev_sources` (detect in-place writes
///    through symlinks and automatically re-sync `SyncMode::Copy` agents).
pub fn start_watcher(
    engine: SsotEngine,
    queue: PendingQueue,
    config: WatchConfig,
) -> Result<(WatchHandle, Receiver<WatchEvent>), AbsorbError> {
    let (fs_tx, fs_rx) = mpsc::channel::<notify::Result<Event>>();
    let (ev_tx, ev_rx) = mpsc::channel::<WatchEvent>();

    let mut watcher = notify::recommended_watcher(move |res| {
        let _ = fs_tx.send(res);
    })
    .map_err(|e| AbsorbError::Watcher(e.to_string()))?;

    // 1. Watch all existing agent skills directories.
    let mut roots: Vec<WatchedRoot> = Vec::new();
    for detected in engine.registry().detect_installed() {
        let Some(skills_dir) = &detected.spec.skills_dir else {
            continue;
        };
        if !skills_dir.exists() {
            continue;
        }
        let canonical = std::fs::canonicalize(skills_dir).unwrap_or_else(|_| skills_dir.clone());
        watcher
            .watch(&canonical, RecursiveMode::Recursive)
            .map_err(|e| AbsorbError::Watcher(format!("{}: {e}", canonical.display())))?;
        roots.push(WatchedRoot {
            agent: detected.spec.id,
            canonical_dir: canonical,
        });
    }

    // 2. Watch unified Hub directory + mounted dev_sources for Scenario B (in-place writes via symlink).
    let hub_dir = engine.registry().hub_dir();
    let canonical_hub = if hub_dir.exists() {
        let c = std::fs::canonicalize(hub_dir).unwrap_or_else(|_| hub_dir.to_path_buf());
        watcher
            .watch(&c, RecursiveMode::Recursive)
            .map_err(|e| AbsorbError::Watcher(format!("{}: {e}", c.display())))?;
        Some(c)
    } else {
        None
    };

    let mut dev_roots: Vec<WatchedDevSource> = Vec::new();
    let mut watched_dev_skills: HashSet<SkillName> = HashSet::new();
    if let Ok(manifest) = engine.load_manifest() {
        for (skill, src_path) in manifest.dev_sources {
            if src_path.exists() {
                let c = std::fs::canonicalize(&src_path).unwrap_or(src_path);
                if watcher.watch(&c, RecursiveMode::Recursive).is_ok() {
                    watched_dev_skills.insert(skill.clone());
                    dev_roots.push(WatchedDevSource {
                        skill,
                        canonical_dir: c,
                    });
                }
            }
        }
    }
    // Also watch manually symlinked Hub entries (e.g. ~/.agents/skills/foo -> ~/dev/skills/foo)
    if let Ok(rd) = std::fs::read_dir(hub_dir) {
        let canonical_hub_ref = canonical_hub.as_deref();
        for entry in rd.flatten() {
            let fname = entry.file_name().to_string_lossy().to_string();
            let Ok(skill) = SkillName::new(fname) else {
                continue;
            };
            if watched_dev_skills.contains(&skill) {
                continue;
            }
            let p = entry.path();
            if std::fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_symlink())
                && let Ok(target) = std::fs::canonicalize(&p)
                && target.is_dir()
                && canonical_hub_ref.is_none_or(|h| !target.starts_with(h))
                && watcher.watch(&target, RecursiveMode::Recursive).is_ok()
            {
                watched_dev_skills.insert(skill.clone());
                dev_roots.push(WatchedDevSource {
                    skill,
                    canonical_dir: target,
                });
            }
        }
    }

    let initial_hub_hashes = snapshot_hub_hashes(hub_dir);

    let stop_flag = Arc::new(AtomicBool::new(false));
    let worker_stop = Arc::clone(&stop_flag);

    let join_handle = thread::spawn(move || {
        debounce_worker_loop(
            engine,
            queue,
            config,
            roots,
            canonical_hub,
            dev_roots,
            initial_hub_hashes,
            fs_rx,
            ev_tx,
            worker_stop,
        );
    });

    let handle = WatchHandle {
        stop_flag,
        join_handle: Some(join_handle),
        _watcher: watcher,
    };

    Ok((handle, ev_rx))
}

fn snapshot_hub_hashes(hub_dir: &Path) -> BTreeMap<SkillName, String> {
    let mut map = BTreeMap::new();
    let Ok(rd) = std::fs::read_dir(hub_dir) else {
        return map;
    };
    for entry in rd.flatten() {
        let fname = entry.file_name().to_string_lossy().to_string();
        let Ok(skill) = SkillName::new(fname) else {
            continue;
        };
        let path = entry.path();
        if path.is_dir()
            && let Ok(hash) = SsotEngine::hash_dir(&path)
        {
            map.insert(skill, hash);
        }
    }
    map
}

#[allow(clippy::too_many_arguments)]
fn debounce_worker_loop(
    engine: SsotEngine,
    queue: PendingQueue,
    config: WatchConfig,
    roots: Vec<WatchedRoot>,
    canonical_hub: Option<PathBuf>,
    dev_roots: Vec<WatchedDevSource>,
    mut hub_hashes: BTreeMap<SkillName, String>,
    fs_rx: Receiver<notify::Result<Event>>,
    ev_tx: mpsc::Sender<WatchEvent>,
    stop_flag: Arc<AtomicBool>,
) {
    let mut agent_deadlines: BTreeMap<(AgentId, SkillName), Instant> = BTreeMap::new();
    let mut hub_deadlines: BTreeMap<SkillName, Instant> = BTreeMap::new();
    let mut suppressed_agents: HashSet<(AgentId, SkillName)> = HashSet::new();
    let poll_interval = Duration::from_millis(25);

    while !stop_flag.load(Ordering::SeqCst) {
        match fs_rx.recv_timeout(poll_interval) {
            Ok(Ok(event)) => {
                let due = Instant::now() + config.debounce;
                for raw_path in event.paths {
                    if let Some((agent, skill)) =
                        map_agent_event_path(&roots, &raw_path, engine.registry())
                    {
                        let key = (agent, skill);
                        if !suppressed_agents.contains(&key) {
                            agent_deadlines.insert(key, due);
                        }
                    } else if let Some(skill) =
                        map_hub_event_path(canonical_hub.as_deref(), &dev_roots, &raw_path)
                    {
                        hub_deadlines.insert(skill, due);
                    }
                }
            }
            Ok(Err(err)) => {
                let _ = ev_tx.send(WatchEvent::WatchError {
                    message: err.to_string(),
                });
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }

        let now = Instant::now();

        let ready_agents: Vec<(AgentId, SkillName)> = agent_deadlines
            .iter()
            .filter(|(_, due)| *due <= &now)
            .map(|(k, _)| k.clone())
            .collect();

        let ready_hubs: Vec<SkillName> = hub_deadlines
            .iter()
            .filter(|(_, due)| *due <= &now)
            .map(|(k, _)| k.clone())
            .collect();

        if ready_agents.is_empty() && ready_hubs.is_empty() {
            continue;
        }

        suppressed_agents.clear();

        for (agent, skill) in ready_agents {
            agent_deadlines.remove(&(agent.clone(), skill.clone()));
            process_ready_agent_candidate(
                &engine,
                &queue,
                config.policy,
                &agent,
                &skill,
                &ev_tx,
                &mut suppressed_agents,
                &mut hub_hashes,
            );
        }

        for skill in ready_hubs {
            hub_deadlines.remove(&skill);
            process_ready_hub_change(
                &engine,
                &skill,
                &mut hub_hashes,
                &ev_tx,
                &mut suppressed_agents,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn process_ready_agent_candidate(
    engine: &SsotEngine,
    queue: &PendingQueue,
    policy: AbsorbPolicy,
    agent: &AgentId,
    skill: &SkillName,
    ev_tx: &mpsc::Sender<WatchEvent>,
    suppressed: &mut HashSet<(AgentId, SkillName)>,
    hub_hashes: &mut BTreeMap<SkillName, String>,
) {
    let Some(spec) = engine.registry().get(agent.as_str()) else {
        return;
    };
    let manifest = match engine.load_manifest() {
        Ok(m) => m,
        Err(e) => {
            let _ = ev_tx.send(WatchEvent::WatchError {
                message: e.to_string(),
            });
            return;
        }
    };

    let cand_id = IntakeCandidate::make_id(agent, skill);

    match classify_candidate(engine, &manifest, spec, skill) {
        Ok(None) => {
            if let Ok(true) = queue.remove(&cand_id) {
                let _ = ev_tx.send(WatchEvent::CandidateCleared { id: cand_id });
            }
        }
        Ok(Some(candidate)) => match (policy, &candidate.classification) {
            (AbsorbPolicy::AutoSafe, IntakeClassification::NewSkill) => {
                suppressed.insert((agent.clone(), skill.clone()));
                match resolve_candidate(
                    engine,
                    queue,
                    &candidate,
                    AbsorbDecision::AbsorbNew {
                        also_link_agents: Vec::new(),
                    },
                ) {
                    Ok(res) => {
                        hub_hashes.insert(skill.clone(), candidate.incoming_hash.clone());
                        let _ = ev_tx.send(WatchEvent::AutoAbsorbed {
                            candidate,
                            tx_id: res.tx_id,
                        });
                    }
                    Err(e) => {
                        let _ = ev_tx.send(WatchEvent::WatchError {
                            message: e.to_string(),
                        });
                    }
                }
            }
            (AbsorbPolicy::AutoSafe, IntakeClassification::IdenticalDuplicate) => {
                suppressed.insert((agent.clone(), skill.clone()));
                match resolve_candidate(engine, queue, &candidate, AbsorbDecision::Deduplicate) {
                    Ok(res) => {
                        let _ = ev_tx.send(WatchEvent::AutoAbsorbed {
                            candidate,
                            tx_id: res.tx_id,
                        });
                    }
                    Err(e) => {
                        let _ = ev_tx.send(WatchEvent::WatchError {
                            message: e.to_string(),
                        });
                    }
                }
            }
            // SafeNotify OR AutoSafe + DriftConflict -> ALWAYS enqueue for human decision!
            _ => {
                if let Err(e) = queue.upsert(candidate.clone()) {
                    let _ = ev_tx.send(WatchEvent::WatchError {
                        message: e.to_string(),
                    });
                    return;
                }
                let _ = ev_tx.send(WatchEvent::CandidateDetected { candidate });
            }
        },
        Err(e) => {
            let _ = ev_tx.send(WatchEvent::WatchError {
                message: e.to_string(),
            });
        }
    }
}

/// Handle Scenario B: an existing Hub (or mounted `dev_source`) skill was edited in place
/// (e.g., an agent updated files transparently through a symlink).
///
/// Recomputes SHA-256; if content changed, automatically propagates the update to any
/// `SyncMode::Copy` agents via a reversible transaction and emits `WatchEvent::HubUpdated`.
fn process_ready_hub_change(
    engine: &SsotEngine,
    skill: &SkillName,
    hub_hashes: &mut BTreeMap<SkillName, String>,
    ev_tx: &mpsc::Sender<WatchEvent>,
    suppressed: &mut HashSet<(AgentId, SkillName)>,
) {
    let hub_skill = engine.registry().hub_dir().join(skill.as_str());
    if !hub_skill.exists() || !hub_skill.is_dir() {
        hub_hashes.remove(skill);
        return;
    }

    let Ok(new_hash) = SsotEngine::hash_dir(&hub_skill) else {
        return;
    };

    if hub_hashes.get(skill).is_some_and(|old| old == &new_hash) {
        return; // No actual content change (metadata/access noise or already handled)
    }
    hub_hashes.insert(skill.clone(), new_hash.clone());

    let manifest = match engine.load_manifest() {
        Ok(m) => m,
        Err(e) => {
            let _ = ev_tx.send(WatchEvent::WatchError {
                message: e.to_string(),
            });
            return;
        }
    };

    // Find all DedicatedDir agents using SyncMode::Copy that have this skill enabled and out of sync.
    let mut targets_to_sync: Vec<(AgentId, PathBuf)> = Vec::new();
    for (agent_id, policy) in &manifest.targets {
        if !policy.skills.contains(skill) || policy.allow_local_override.contains(skill) {
            continue;
        }
        let Some(spec) = engine.registry().get(agent_id.as_str()) else {
            continue;
        };
        if spec.discovery != DiscoveryMode::DedicatedDir {
            continue;
        }
        let effective_sync = policy.sync_mode_override.unwrap_or(spec.sync_mode);
        if effective_sync != SyncMode::Copy {
            continue;
        }
        let Some(sdir) = &spec.skills_dir else {
            continue;
        };
        let dest = sdir.join(skill.as_str());
        let already_synced = dest.is_dir()
            && !dest.is_symlink()
            && SsotEngine::hash_dir(&dest).is_ok_and(|h| h == new_hash);
        if !already_synced {
            targets_to_sync.push((agent_id.clone(), dest));
        }
    }

    let mut synced_copy_agents = Vec::new();
    let mut tx_id = None;

    if !targets_to_sync.is_empty() {
        let mut tx = engine
            .journal()
            .begin(format!("hub-sync copy agents for {skill}"));
        let mut ok = true;
        for (agent_id, dest) in &targets_to_sync {
            suppressed.insert((agent_id.clone(), skill.clone()));
            if let Ok(meta) = std::fs::symlink_metadata(dest) {
                let res = if meta.file_type().is_symlink() {
                    tx.remove_symlink(dest)
                } else if meta.is_dir() {
                    tx.backup_dir(dest, agent_id.as_str()).map(|_| ())
                } else {
                    Ok(())
                };
                if let Err(e) = res {
                    let _ = ev_tx.send(WatchEvent::WatchError {
                        message: e.to_string(),
                    });
                    ok = false;
                    break;
                }
            }
            if let Err(e) = tx.copy_dir(&hub_skill, dest) {
                let _ = ev_tx.send(WatchEvent::WatchError {
                    message: e.to_string(),
                });
                ok = false;
                break;
            }
            synced_copy_agents.push(agent_id.clone());
        }

        if ok && !tx.is_empty() {
            match tx.commit() {
                Ok(rec) => tx_id = Some(rec.id),
                Err(e) => {
                    let _ = ev_tx.send(WatchEvent::WatchError {
                        message: e.to_string(),
                    });
                }
            }
        }
    }

    let _ = ev_tx.send(WatchEvent::HubUpdated {
        skill: skill.clone(),
        new_hash,
        synced_copy_agents,
        tx_id,
    });
}

fn map_agent_event_path(
    roots: &[WatchedRoot],
    raw_path: &Path,
    registry: &AgentRegistry,
) -> Option<(AgentId, SkillName)> {
    let candidate_path = std::fs::canonicalize(raw_path).unwrap_or_else(|_| raw_path.to_path_buf());

    for root in roots {
        let Ok(rel) = candidate_path
            .strip_prefix(&root.canonical_dir)
            .or_else(|_| raw_path.strip_prefix(&root.canonical_dir))
        else {
            continue;
        };
        let first = rel.components().next()?;
        let seg = first.as_os_str().to_string_lossy().to_string();
        let spec = registry.get(root.agent.as_str())?;
        if AgentRegistry::is_ignored(spec, &seg) {
            return None;
        }
        let skill = SkillName::new(seg).ok()?;
        return Some((root.agent.clone(), skill));
    }
    None
}

fn map_hub_event_path(
    canonical_hub: Option<&Path>,
    dev_roots: &[WatchedDevSource],
    raw_path: &Path,
) -> Option<SkillName> {
    let candidate_path = std::fs::canonicalize(raw_path).unwrap_or_else(|_| raw_path.to_path_buf());

    if let Some(hub_root) = canonical_hub
        && let Ok(rel) = candidate_path
            .strip_prefix(hub_root)
            .or_else(|_| raw_path.strip_prefix(hub_root))
        && let Some(first) = rel.components().next()
    {
        let seg = first.as_os_str().to_string_lossy().to_string();
        if let Ok(skill) = SkillName::new(seg) {
            return Some(skill);
        }
    }

    for dev in dev_roots {
        if candidate_path.starts_with(&dev.canonical_dir)
            || raw_path.starts_with(&dev.canonical_dir)
        {
            return Some(dev.skill.clone());
        }
    }

    None
}
