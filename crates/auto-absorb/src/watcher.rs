use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use skillloom_agent_registry::{AgentId, AgentRegistry};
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

/// Start a native OS filesystem watcher over all existing agent `skills/` directories.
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

    let stop_flag = Arc::new(AtomicBool::new(false));
    let worker_stop = Arc::clone(&stop_flag);

    let join_handle = thread::spawn(move || {
        debounce_worker_loop(engine, queue, config, roots, fs_rx, ev_tx, worker_stop);
    });

    let handle = WatchHandle {
        stop_flag,
        join_handle: Some(join_handle),
        _watcher: watcher,
    };

    Ok((handle, ev_rx))
}

fn debounce_worker_loop(
    engine: SsotEngine,
    queue: PendingQueue,
    config: WatchConfig,
    roots: Vec<WatchedRoot>,
    fs_rx: Receiver<notify::Result<Event>>,
    ev_tx: mpsc::Sender<WatchEvent>,
    stop_flag: Arc<AtomicBool>,
) {
    let mut deadlines: BTreeMap<(AgentId, SkillName), Instant> = BTreeMap::new();
    let mut suppressed: HashSet<(AgentId, SkillName)> = HashSet::new();
    let poll_interval = Duration::from_millis(25);

    while !stop_flag.load(Ordering::SeqCst) {
        match fs_rx.recv_timeout(poll_interval) {
            Ok(Ok(event)) => {
                for raw_path in event.paths {
                    if let Some((agent, skill)) =
                        map_event_path(&roots, &raw_path, engine.registry())
                    {
                        let key = (agent, skill);
                        if suppressed.contains(&key) {
                            continue;
                        }
                        deadlines.insert(key, Instant::now() + config.debounce);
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
        let ready: Vec<(AgentId, SkillName)> = deadlines
            .iter()
            .filter(|(_, due)| *due <= &now)
            .map(|(k, _)| k.clone())
            .collect();

        if ready.is_empty() {
            continue;
        }

        suppressed.clear();

        for (agent, skill) in ready {
            deadlines.remove(&(agent.clone(), skill.clone()));
            process_ready_candidate(
                &engine,
                &queue,
                config.policy,
                &agent,
                &skill,
                &ev_tx,
                &mut suppressed,
            );
        }
    }
}

fn process_ready_candidate(
    engine: &SsotEngine,
    queue: &PendingQueue,
    policy: AbsorbPolicy,
    agent: &AgentId,
    skill: &SkillName,
    ev_tx: &mpsc::Sender<WatchEvent>,
    suppressed: &mut HashSet<(AgentId, SkillName)>,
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

fn map_event_path(
    roots: &[WatchedRoot],
    raw_path: &Path,
    registry: &AgentRegistry,
) -> Option<(AgentId, SkillName)> {
    // Normalize event path against canonical root (handles macOS /var -> /private/var).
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
