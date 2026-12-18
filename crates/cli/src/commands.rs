use std::process::ExitCode;
use std::time::Duration;

use skillloom_agent_registry::env::expand_tilde;
use skillloom_agent_registry::{AgentId, AgentRegistry, EnvProvider, SystemEnv};
use skillloom_auto_absorb::{AbsorbDecision, AbsorbPolicy, AbsorbService, WatchConfig};
use skillloom_context_hygiene::{AuditOptions, HygieneService};
use skillloom_package_lifecycle::{InstallOptions, PackageManager, UninstallOptions};
use skillloom_ssot_engine::{PromoteDestination, SkillName, SsotEngine, SyncOptions};

use crate::args::{AbsorbActionArg, AbsorbSubcommand, Cli, Command, DevSubcommand, PromoteTarget};
use crate::output;

pub fn run(cli: Cli) -> Result<ExitCode, String> {
    let env = SystemEnv;
    let registry = AgentRegistry::load(&env, None).map_err(|e| e.to_string())?;
    let engine = SsotEngine::new(registry).map_err(|e| e.to_string())?;
    let json = cli.json;

    match cli.command {
        Command::Agents { all } => {
            let list = if all {
                engine.registry().probe_all()
            } else {
                engine.registry().detect_installed()
            };
            if json {
                output::print_json(&list)?;
            } else {
                output::print_agents(&list);
            }
            Ok(ExitCode::SUCCESS)
        }

        Command::Doctor => {
            let report = engine.doctor().map_err(|e| e.to_string())?;
            if json {
                output::print_json(&report)?;
            } else {
                output::print_doctor(&report);
            }
            Ok(if report.is_healthy() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }

        Command::Status => {
            let matrix = engine.status().map_err(|e| e.to_string())?;
            if json {
                output::print_json(&matrix)?;
            } else {
                output::print_status(&matrix);
            }
            Ok(ExitCode::SUCCESS)
        }

        Command::Sync {
            dry_run,
            replace_copies,
            clean_shadows,
        } => {
            let opts = SyncOptions {
                replace_copies,
                clean_shadows,
            };
            if dry_run {
                let plan = engine.plan_sync(opts).map_err(|e| e.to_string())?;
                if json {
                    output::print_json(&plan)?;
                } else {
                    output::print_sync_plan(&plan);
                }
            } else {
                let res = engine.apply_sync(opts).map_err(|e| e.to_string())?;
                if json {
                    output::print_json(&res)?;
                } else {
                    output::print_sync_result(&res);
                }
            }
            Ok(ExitCode::SUCCESS)
        }

        Command::Diff {
            skill,
            agent,
            paths,
        } => {
            let (left, right) = if let Some(pair) = paths {
                let mut it = pair.into_iter();
                let l = it.next().ok_or_else(|| "missing LEFT path".to_string())?;
                let r = it.next().ok_or_else(|| "missing RIGHT path".to_string())?;
                (l, r)
            } else {
                let skill_name = skill.ok_or_else(|| {
                    "provide <SKILL> --agent <AGENT> or --paths <LEFT> <RIGHT>".to_string()
                })?;
                let agent_raw = agent.ok_or_else(|| {
                    "--agent <AGENT> is required when comparing a skill against Hub".to_string()
                })?;
                let sname = SkillName::new(skill_name).map_err(|e| e.to_string())?;
                let spec = engine
                    .registry()
                    .get(&agent_raw)
                    .ok_or_else(|| format!("unknown agent '{agent_raw}'"))?;
                let sdir = spec
                    .skills_dir
                    .as_ref()
                    .ok_or_else(|| format!("agent '{agent_raw}' has no separate skills_dir"))?;
                (
                    engine.registry().hub_dir().join(sname.as_str()),
                    sdir.join(sname.as_str()),
                )
            };

            let diff = SsotEngine::diff_dirs(&left, &right).map_err(|e| e.to_string())?;
            if json {
                output::print_json(&diff)?;
            } else {
                output::print_diff(&diff);
            }
            Ok(ExitCode::SUCCESS)
        }

        Command::Search { query, limit } => {
            let hits = PackageManager::search_registry(&query, limit).map_err(|e| e.to_string())?;
            if json {
                output::print_json(&hits)?;
            } else {
                output::print_search_results(&query, &hits);
            }
            Ok(ExitCode::SUCCESS)
        }

        Command::Install {
            source,
            skills,
            agents,
            link_dev,
            force,
        } => {
            let pm = PackageManager::new(engine);
            let parsed = PackageManager::parse_source(&source).map_err(|e| e.to_string())?;
            let select_skills = parse_skill_names(&skills)?;
            let target_agents = parse_agent_ids(&agents)?;
            let res = pm
                .install(
                    &parsed,
                    InstallOptions {
                        select_skills,
                        target_agents,
                        link_as_dev: link_dev,
                        force,
                    },
                )
                .map_err(|e| e.to_string())?;
            if json {
                output::print_json(&res)?;
            } else {
                output::print_install(&res);
            }
            Ok(ExitCode::SUCCESS)
        }

        Command::Detach { skill, agents } => {
            let pm = PackageManager::new(engine);
            let sname = SkillName::new(skill).map_err(|e| e.to_string())?;
            let agent_ids = parse_agent_ids(&agents)?;
            let res = pm.detach(&sname, &agent_ids).map_err(|e| e.to_string())?;
            if json {
                output::print_json(&res)?;
            } else {
                output::print_detach(&res);
            }
            Ok(ExitCode::SUCCESS)
        }

        Command::Uninstall {
            skill,
            detach_all,
            force,
        } => {
            let pm = PackageManager::new(engine);
            let sname = SkillName::new(skill).map_err(|e| e.to_string())?;
            let res = pm
                .uninstall(&sname, UninstallOptions { detach_all, force })
                .map_err(|e| e.to_string())?;
            if json {
                output::print_json(&res)?;
            } else {
                output::print_uninstall(&res);
            }
            Ok(ExitCode::SUCCESS)
        }

        Command::Refs { skill } => {
            let pm = PackageManager::new(engine);
            let sname = SkillName::new(skill).map_err(|e| e.to_string())?;
            let refs = pm.inspect_references(&sname).map_err(|e| e.to_string())?;
            if json {
                output::print_json(&refs)?;
            } else {
                output::print_references(&refs);
            }
            Ok(ExitCode::SUCCESS)
        }

        Command::Update { skill, check } => {
            let pm = PackageManager::new(engine);
            if check || skill.is_none() {
                let filter = match skill {
                    Some(s) => Some(vec![SkillName::new(s).map_err(|e| e.to_string())?]),
                    None => None,
                };
                let checks = pm
                    .check_updates(filter.as_deref())
                    .map_err(|e| e.to_string())?;
                if json {
                    output::print_json(&checks)?;
                } else {
                    output::print_update_checks(&checks);
                }
            } else if let Some(s) = skill {
                let sname = SkillName::new(s).map_err(|e| e.to_string())?;
                let res = pm.update(&sname).map_err(|e| e.to_string())?;
                if json {
                    output::print_json(&res)?;
                } else {
                    output::print_install(&res);
                }
            }
            Ok(ExitCode::SUCCESS)
        }

        Command::Promote {
            agent,
            skill,
            to,
            dev_root,
        } => {
            let agent_id = AgentId::new(agent).map_err(|e| e.to_string())?;
            let sname = SkillName::new(skill).map_err(|e| e.to_string())?;
            let dest = match to {
                PromoteTarget::Hub => PromoteDestination::Hub,
                PromoteTarget::Dev => {
                    let root = match dev_root {
                        Some(p) => p,
                        None => env
                            .home_dir()
                            .ok_or_else(|| "unable to determine home directory".to_string())?
                            .join("dev/skills"),
                    };
                    PromoteDestination::Dev { dev_root: root }
                }
            };
            let tx = engine
                .promote(&agent_id, &sname, dest)
                .map_err(|e| e.to_string())?;
            if json {
                output::print_json(&tx)?;
            } else {
                println!(
                    "Promoted '{agent_id}/{sname}' successfully (tx: {}).",
                    tx.id
                );
            }
            Ok(ExitCode::SUCCESS)
        }

        Command::Absorb { action } => {
            let svc = AbsorbService::new(engine);
            match action {
                AbsorbSubcommand::Scan => {
                    let candidates = svc.scan_and_refresh().map_err(|e| e.to_string())?;
                    if json {
                        output::print_json(&candidates)?;
                    } else {
                        output::print_candidates(&candidates);
                    }
                }
                AbsorbSubcommand::List => {
                    let candidates = svc.list_pending().map_err(|e| e.to_string())?;
                    if json {
                        output::print_json(&candidates)?;
                    } else {
                        output::print_candidates(&candidates);
                    }
                }
                AbsorbSubcommand::Apply {
                    id,
                    action,
                    also_link,
                } => {
                    let decision = match action {
                        AbsorbActionArg::Absorb => AbsorbDecision::AbsorbNew {
                            also_link_agents: parse_agent_ids(&also_link)?,
                        },
                        AbsorbActionArg::Dedup => AbsorbDecision::Deduplicate,
                        AbsorbActionArg::OverwriteHub => AbsorbDecision::OverwriteHub,
                        AbsorbActionArg::KeepHub => AbsorbDecision::KeepHub,
                        AbsorbActionArg::LocalOnly => AbsorbDecision::KeepLocalOnly,
                        AbsorbActionArg::Override => AbsorbDecision::MarkLocalOverride,
                    };
                    let res = svc.resolve(&id, decision).map_err(|e| e.to_string())?;
                    if json {
                        output::print_json(&res)?;
                    } else {
                        output::print_resolve(&res);
                    }
                }
            }
            Ok(ExitCode::SUCCESS)
        }

        Command::Watch { auto, debounce_ms } => {
            let pm = PackageManager::new(engine.clone());
            let svc = AbsorbService::new(engine);
            let policy = if auto {
                AbsorbPolicy::AutoSafe
            } else {
                AbsorbPolicy::SafeNotify
            };
            let (_handle, rx) = svc
                .start_watcher(WatchConfig {
                    policy,
                    debounce: Duration::from_millis(debounce_ms),
                })
                .map_err(|e| e.to_string())?;

            if !json {
                println!(
                    "Watching installed agent skill directories & Hub (policy={:?}, debounce={}ms). Press Ctrl+C to stop.",
                    policy, debounce_ms
                );
            }
            for ev in rx {
                if let skillloom_auto_absorb::WatchEvent::HubUpdated {
                    ref skill,
                    ref new_hash,
                    ..
                } = ev
                {
                    let _ = pm.refresh_lock_hash(skill, new_hash);
                }
                if json {
                    output::print_ndjson(&ev)?;
                } else {
                    output::print_watch_event(&ev);
                }
            }
            Ok(ExitCode::SUCCESS)
        }

        Command::History => {
            let txs = engine.list_transactions().map_err(|e| e.to_string())?;
            if json {
                output::print_json(&txs)?;
            } else {
                output::print_history(&txs);
            }
            Ok(ExitCode::SUCCESS)
        }

        Command::Undo { tx_id } => {
            let res = engine.undo(tx_id.as_deref()).map_err(|e| e.to_string())?;
            if json {
                output::print_json(&res)?;
            } else {
                output::print_undo(&res);
            }
            Ok(ExitCode::SUCCESS)
        }

        Command::PruneBackups { keep } => {
            let pruned = engine.prune_backups(keep).map_err(|e| e.to_string())?;
            if json {
                output::print_json(&serde_json::json!({ "pruned": pruned, "kept": keep }))?;
            } else {
                println!("Pruned {pruned} old transaction backup(s) (kept latest {keep}).");
            }
            Ok(ExitCode::SUCCESS)
        }

        Command::Audit {
            stale_days,
            heavy_tokens,
        } => {
            let svc = HygieneService::new(PackageManager::new(engine));
            let report = svc
                .audit(AuditOptions {
                    stale_days,
                    heavy_token_threshold: heavy_tokens,
                })
                .map_err(|e| e.to_string())?;
            if json {
                output::print_json(&report)?;
            } else {
                output::print_audit(&report);
            }
            Ok(ExitCode::SUCCESS)
        }

        Command::Archive { skill, list } => {
            let svc = HygieneService::new(PackageManager::new(engine));
            if list || skill.is_none() {
                let items = svc.list_archived().map_err(|e| e.to_string())?;
                if json {
                    output::print_json(&items)?;
                } else {
                    output::print_archived_list(&items);
                }
            } else if let Some(s) = skill {
                let sname = SkillName::new(s).map_err(|e| e.to_string())?;
                let res = svc.archive(&sname).map_err(|e| e.to_string())?;
                if json {
                    output::print_json(&res)?;
                } else {
                    output::print_archive_result(&res);
                }
            }
            Ok(ExitCode::SUCCESS)
        }

        Command::Restore { skill } => {
            let svc = HygieneService::new(PackageManager::new(engine));
            let sname = SkillName::new(skill).map_err(|e| e.to_string())?;
            let res = svc.restore(&sname).map_err(|e| e.to_string())?;
            if json {
                output::print_json(&res)?;
            } else {
                output::print_restore_result(&res);
            }
            Ok(ExitCode::SUCCESS)
        }

        Command::Dev { action } => match action {
            DevSubcommand::Roots => {
                let roots = engine.list_dev_roots().map_err(|e| e.to_string())?;
                if json {
                    output::print_json(&roots)?;
                } else {
                    output::print_dev_roots(&roots);
                }
                Ok(ExitCode::SUCCESS)
            }
            DevSubcommand::AddRoot { path } => {
                let cleaned = path.trim().trim_matches('"').trim_matches('\'').trim();
                let expanded = expand_tilde(cleaned, &env).map_err(|e| e.to_string())?;
                let resolved =
                    strip_windows_verbatim(std::fs::canonicalize(&expanded).unwrap_or(expanded));
                let roots = engine.add_dev_root(resolved).map_err(|e| e.to_string())?;
                if json {
                    output::print_json(&roots)?;
                } else {
                    output::print_dev_roots(&roots);
                }
                Ok(ExitCode::SUCCESS)
            }
            DevSubcommand::RemoveRoot { path } => {
                let cleaned = path.trim().trim_matches('"').trim_matches('\'').trim();
                let expanded = expand_tilde(cleaned, &env).map_err(|e| e.to_string())?;
                let resolved =
                    strip_windows_verbatim(std::fs::canonicalize(&expanded).unwrap_or(expanded));
                let roots = engine
                    .remove_dev_root(&resolved)
                    .map_err(|e| e.to_string())?;
                if json {
                    output::print_json(&roots)?;
                } else {
                    output::print_dev_roots(&roots);
                }
                Ok(ExitCode::SUCCESS)
            }
            DevSubcommand::List => {
                let items = engine.list_dev_skills().map_err(|e| e.to_string())?;
                if json {
                    output::print_json(&items)?;
                } else {
                    output::print_dev_skills(&items);
                }
                Ok(ExitCode::SUCCESS)
            }
            DevSubcommand::Link { skill, agents } => {
                let sname = SkillName::new(skill).map_err(|e| e.to_string())?;
                let agent_ids = parse_agent_ids(&agents)?;
                let tx = engine
                    .link_dev_skill(&sname, &agent_ids)
                    .map_err(|e| e.to_string())?;
                if json {
                    output::print_json(&tx)?;
                } else {
                    println!(
                        "Linked dev skill '{sname}' directly to {} (tx: {}, not mounted in ~/.agents/skills/)",
                        agent_ids
                            .iter()
                            .map(|a| a.as_str())
                            .collect::<Vec<_>>()
                            .join(", "),
                        tx.id
                    );
                }
                Ok(ExitCode::SUCCESS)
            }
            DevSubcommand::Unlink { skill, agents } => {
                let sname = SkillName::new(skill).map_err(|e| e.to_string())?;
                let agent_ids = parse_agent_ids(&agents)?;
                let tx = engine
                    .unlink_dev_skill(&sname, &agent_ids)
                    .map_err(|e| e.to_string())?;
                if json {
                    output::print_json(&tx)?;
                } else if let Some(rec) = tx {
                    println!(
                        "Unlinked dev skill '{sname}' from {} (tx: {})",
                        agent_ids
                            .iter()
                            .map(|a| a.as_str())
                            .collect::<Vec<_>>()
                            .join(", "),
                        rec.id
                    );
                } else {
                    println!("No links removed for '{sname}'.");
                }
                Ok(ExitCode::SUCCESS)
            }
            DevSubcommand::Mount { skill } => {
                let sname = SkillName::new(skill).map_err(|e| e.to_string())?;
                let tx = engine
                    .mount_dev_skill_to_hub(&sname)
                    .map_err(|e| e.to_string())?;
                if json {
                    output::print_json(&tx)?;
                } else {
                    println!(
                        "Mounted dev skill '{sname}' into ~/.agents/skills/ (tx: {})",
                        tx.id
                    );
                }
                Ok(ExitCode::SUCCESS)
            }
            DevSubcommand::Unmount { skill } => {
                let sname = SkillName::new(skill).map_err(|e| e.to_string())?;
                let tx = engine
                    .unmount_dev_skill_from_hub(&sname)
                    .map_err(|e| e.to_string())?;
                if json {
                    output::print_json(&tx)?;
                } else if let Some(rec) = tx {
                    println!(
                        "Unmounted dev skill '{sname}' from ~/.agents/skills/ back to direct-link mode (tx: {})",
                        rec.id
                    );
                } else {
                    println!("'{sname}' was not mounted in ~/.agents/skills/.");
                }
                Ok(ExitCode::SUCCESS)
            }
        },
    }
}

fn parse_agent_ids(raw: &[String]) -> Result<Vec<AgentId>, String> {
    raw.iter()
        .filter(|s| !s.trim().is_empty())
        .map(|s| AgentId::new(s.trim()).map_err(|e| e.to_string()))
        .collect()
}

fn parse_skill_names(raw: &[String]) -> Result<Vec<SkillName>, String> {
    raw.iter()
        .filter(|s| !s.trim().is_empty())
        .map(|s| SkillName::new(s.trim()).map_err(|e| e.to_string()))
        .collect()
}

fn strip_windows_verbatim(path: std::path::PathBuf) -> std::path::PathBuf {
    let s = path.to_string_lossy();
    if let Some(unc) = s.strip_prefix(r"\\?\UNC\") {
        return std::path::PathBuf::from(format!(r"\\{unc}"));
    }
    if let Some(stripped) = s.strip_prefix(r"\\?\") {
        return std::path::PathBuf::from(stripped);
    }
    path
}
