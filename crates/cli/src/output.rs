use serde::Serialize;
use skillloom_agent_registry::{DetectedAgent, DiscoveryMode, SyncMode};
use skillloom_auto_absorb::{IntakeCandidate, IntakeClassification, ResolveResult, WatchEvent};
use skillloom_context_hygiene::{
    ArchiveResult, ArchivedSkillMeta, HygieneAuditReport, RestoreResult,
};
use skillloom_package_lifecycle::{
    ConfigRefHit, ConfigRefKind, DetachResult, InstallResult, RegistrySkillHit, SkillReferences,
    SkillUpdateCheck, UninstallResult, UpdateStatus,
};
use skillloom_ssot_engine::{
    CellState, DevSkillEntry, Diagnostic, DiagnosticKind, DirDiff, DoctorReport, FileDiffContent,
    FileDiffStatus, Severity, SkillMatrix, SkillSource, SyncAction, SyncPlan, SyncResult,
    TransactionSummary, UndoResult,
};

pub fn print_json<T: Serialize>(value: &T) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    println!("{text}");
    Ok(())
}

pub fn print_ndjson<T: Serialize>(value: &T) -> Result<(), String> {
    let text = serde_json::to_string(value).map_err(|e| e.to_string())?;
    println!("{text}");
    Ok(())
}

pub fn print_agents(agents: &[DetectedAgent]) {
    println!(
        "{:<18} {:<16} {:<13} {:<8} {:<10} SKILLS DIR",
        "AGENT", "NAME", "DISCOVERY", "SYNC", "DETECTED"
    );
    println!("{}", "-".repeat(96));
    for item in agents {
        let spec = &item.spec;
        let disc = match spec.discovery {
            DiscoveryMode::NativeHub => "native_hub",
            DiscoveryMode::DedicatedDir => "dedicated",
            DiscoveryMode::HubOnly => "hub_only",
        };
        let sync = match spec.sync_mode {
            SyncMode::Symlink => "symlink",
            SyncMode::Copy => "copy",
        };
        let detected = if item.skills_dir_exists {
            "yes(dir)"
        } else if item.home_exists {
            "yes(home)"
        } else {
            "no"
        };
        let dir_str = spec
            .skills_dir
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "(hub only)".to_string());
        println!(
            "{:<18} {:<16} {:<13} {:<8} {:<10} {}",
            spec.id.as_str(),
            spec.display_name,
            disc,
            sync,
            detected,
            dir_str
        );
    }
}

pub fn print_doctor(report: &DoctorReport) {
    println!(
        "Hub: {} ({} valid skills)",
        report.hub_dir.display(),
        report.hub_skill_count
    );
    if report.diagnostics.is_empty() {
        println!("All checks passed! Single source of truth is clean.");
        return;
    }

    for diag in &report.diagnostics {
        let tag = match diag.severity {
            Severity::Error => "[ERROR]",
            Severity::Warning => "[WARN ]",
            Severity::Info => "[INFO ]",
        };
        println!("  {tag} {}", format_diagnostic(diag));
    }

    println!(
        "\nSummary: {} error(s), {} warning(s), {} info",
        report.error_count, report.warning_count, report.info_count
    );
}

fn format_diagnostic(diag: &Diagnostic) -> String {
    match &diag.detail {
        DiagnosticKind::MissingDevRoot { path } => {
            format!("configured dev_root missing on disk: {}", path.display())
        }
        DiagnosticKind::MissingDevSource { skill, expected } => {
            format!(
                "dev_source '{skill}' missing on disk: {}",
                expected.display()
            )
        }
        DiagnosticKind::UnmountedDevSource { skill, source } => {
            format!(
                "dev_source '{skill}' not mounted in hub (source: {})",
                source.display()
            )
        }
        DiagnosticKind::WrongHubMount {
            skill,
            actual,
            expected,
        } => format!(
            "hub mount '{skill}' points to {}, expected {}",
            actual.display(),
            expected.display()
        ),
        DiagnosticKind::BrokenSymlink {
            agent,
            skill,
            path,
            target,
        } => {
            let scope = agent
                .as_ref()
                .map(|a| format!("[{a}] "))
                .unwrap_or_else(|| "[hub] ".to_string());
            format!(
                "{scope}broken symlink '{skill}': {} -> {}",
                path.display(),
                target.display()
            )
        }
        DiagnosticKind::MissingDeclaredLink { agent, skill, path } => {
            format!(
                "[{agent}] missing declared skill '{skill}' at {}",
                path.display()
            )
        }
        DiagnosticKind::WrongSymlinkTarget {
            agent,
            skill,
            actual,
            expected,
            ..
        } => format!(
            "[{agent}] symlink '{skill}' points to {}, expected {}",
            actual.display(),
            expected.display()
        ),
        DiagnosticKind::DuplicateCopy {
            agent,
            skill,
            path,
            same_content,
        } => {
            let state = if *same_content {
                "identical"
            } else {
                "DRIFTED"
            };
            format!(
                "[{agent}] duplicate copy '{skill}' ({state}) at {}",
                path.display()
            )
        }
        DiagnosticKind::NativeHubShadow {
            agent,
            skill,
            path,
            is_symlink,
            same_content,
        } => {
            let kind = if *is_symlink { "symlink" } else { "real dir" };
            let state = if *same_content {
                "identical"
            } else {
                "DRIFTED"
            };
            format!(
                "[{agent}] native-hub shadow '{skill}' ({kind}, {state}) at {}",
                path.display()
            )
        }
        DiagnosticKind::CopyOutOfSync { agent, skill, path } => {
            format!(
                "[{agent}] copy-mode skill '{skill}' out of sync at {}",
                path.display()
            )
        }
        DiagnosticKind::UntrackedLocalSkill { agent, skill, path } => {
            format!(
                "[{agent}] untracked local skill '{skill}' at {} (run `skillloom absorb scan` or `promote`)",
                path.display()
            )
        }
        DiagnosticKind::MissingSkillMd { skill, path } => {
            format!("skill '{skill}' missing SKILL.md at {}", path.display())
        }
    }
}

pub fn print_status(matrix: &SkillMatrix) {
    let mut header = format!("{:<32} {:<10}", "SKILL", "SRC");
    for agent in &matrix.agents {
        header.push_str(&format!(" {:<11}", agent.as_str()));
    }
    println!("{header}");
    println!("{}", "-".repeat(header.len()));

    for row in &matrix.rows {
        let src = if row.direct_dev {
            "dev:direct"
        } else {
            match row.source {
                SkillSource::Dev => "dev:hub",
                SkillSource::Hub => "hub",
            }
        };
        let mut line = format!("{:<32} {:<10}", row.skill.as_str(), src);
        for agent in &matrix.agents {
            let cell = row.cells.get(agent).copied().unwrap_or(CellState::Absent);
            let label = match cell {
                CellState::Native => "native",
                CellState::Linked => "link",
                CellState::Copied => "copied",
                CellState::OutOfSync => "OUT_OF_SYNC",
                CellState::Shadow => "SHADOW!",
                CellState::DuplicateCopy => "COPY!",
                CellState::LocalOverride => "override",
                CellState::Broken => "BROKEN!",
                CellState::Absent => "-",
            };
            line.push_str(&format!(" {:<11}", label));
        }
        println!("{line}");
    }
}

pub fn print_sync_plan(plan: &SyncPlan) {
    if plan.actions.is_empty() {
        println!("Nothing to do — already in sync.");
    } else {
        println!("Planned sync actions ({}):", plan.actions.len());
        for a in &plan.actions {
            println!("  - {}", format_sync_action(a));
        }
    }
    for w in &plan.warnings {
        println!("  [WARN] {w}");
    }
}

pub fn print_sync_result(res: &SyncResult) {
    if res.applied_actions.is_empty() {
        println!("Nothing to do — already in sync.");
    } else {
        println!(
            "Applied {} sync action(s) (tx: {}):",
            res.applied_actions.len(),
            res.tx_id.as_deref().unwrap_or("none")
        );
        for a in &res.applied_actions {
            println!("  + {}", format_sync_action(a));
        }
    }
    for w in &res.warnings {
        println!("  [WARN] {w}");
    }
}

fn format_sync_action(action: &SyncAction) -> String {
    match action {
        SyncAction::MountDevSource {
            skill,
            source,
            hub_link,
        } => format!(
            "mount dev '{skill}': {} -> {}",
            hub_link.display(),
            source.display()
        ),
        SyncAction::RelinkHubMount {
            skill,
            hub_link,
            new_target,
            ..
        } => format!(
            "relink hub '{skill}': {} -> {}",
            hub_link.display(),
            new_target.display()
        ),
        SyncAction::ReplaceHubDirWithMount {
            skill,
            hub_link,
            source,
        } => format!(
            "backup & mount hub '{skill}': {} -> {}",
            hub_link.display(),
            source.display()
        ),
        SyncAction::CreateLink {
            agent,
            skill,
            link,
            target,
        } => format!(
            "[{agent}] link '{skill}': {} -> {}",
            link.display(),
            target.display()
        ),
        SyncAction::RelinkAgent {
            agent,
            skill,
            link,
            new_target,
            ..
        } => format!(
            "[{agent}] relink '{skill}': {} -> {}",
            link.display(),
            new_target.display()
        ),
        SyncAction::ReplaceCopyWithLink {
            agent,
            skill,
            path,
            target,
        } => format!(
            "[{agent}] backup copy & link '{skill}': {} -> {}",
            path.display(),
            target.display()
        ),
        SyncAction::SyncCopy {
            agent,
            skill,
            dest,
            replace_existing,
            ..
        } => {
            let verb = if *replace_existing {
                "update copy"
            } else {
                "copy"
            };
            format!("[{agent}] {verb} '{skill}' -> {}", dest.display())
        }
        SyncAction::CleanShadowDir { agent, skill, path } => {
            format!(
                "[{agent}] backup & clean shadow dir '{skill}': {}",
                path.display()
            )
        }
        SyncAction::CleanShadowLink { agent, skill, path } => {
            format!("[{agent}] unlink shadow '{skill}': {}", path.display())
        }
    }
}

pub fn print_diff(diff: &DirDiff) {
    println!("Left  SHA-256: {}", diff.left_hash);
    println!("Right SHA-256: {}", diff.right_hash);
    if diff.identical {
        println!("Directories are identical.");
        return;
    }
    println!("Changed files ({}):", diff.files.len());
    for f in &diff.files {
        let status = match f.status {
            FileDiffStatus::Added => "ADDED",
            FileDiffStatus::Removed => "REMOVED",
            FileDiffStatus::Modified => "MODIFIED",
        };
        println!("\n=== [{status}] {} ===", f.rel_path);
        match &f.content {
            FileDiffContent::Text { unified_diff } => print!("{unified_diff}"),
            FileDiffContent::Binary {
                left_size,
                right_size,
            } => println!("(binary file: left={left_size:?}B, right={right_size:?}B)"),
        }
    }
}

pub fn print_install(res: &InstallResult) {
    println!(
        "Installed {} skill(s) (tx: {}):",
        res.installed.len(),
        res.tx_id.as_deref().unwrap_or("none")
    );
    for info in &res.installed {
        let mode = if info.linked_as_dev {
            "dev-mount"
        } else {
            "hub"
        };
        println!(
            "  + {} [{}] -> {}",
            info.skill,
            mode,
            info.hub_path.display()
        );
    }
    if !res.linked_agents.is_empty() {
        let list: Vec<&str> = res.linked_agents.iter().map(|a| a.as_str()).collect();
        println!("  Linked agents: {}", list.join(", "));
    }
}

pub fn print_detach(res: &DetachResult) {
    if res.detached_agents.is_empty() {
        println!("No DedicatedDir agents detached for '{}'.", res.skill);
    } else {
        let list: Vec<&str> = res.detached_agents.iter().map(|a| a.as_str()).collect();
        println!(
            "Detached '{}' from: {} (tx: {})",
            res.skill,
            list.join(", "),
            res.tx_id.as_deref().unwrap_or("none")
        );
    }
    if !res.skipped_native_agents.is_empty() {
        let list: Vec<&str> = res
            .skipped_native_agents
            .iter()
            .map(|a| a.as_str())
            .collect();
        println!(
            "  Note: NativeHub agents ({}) always read ~/.agents/skills and cannot be detached individually.",
            list.join(", ")
        );
    }
}

pub fn print_uninstall(res: &UninstallResult) {
    println!(
        "Uninstalled '{}' (tx: {})",
        res.skill,
        res.tx_id.as_deref().unwrap_or("none")
    );
    if !res.detached_agents.is_empty() {
        let list: Vec<&str> = res.detached_agents.iter().map(|a| a.as_str()).collect();
        println!("  Detached agents: {}", list.join(", "));
    }
    if let Some(dev_src) = &res.preserved_dev_source {
        println!(
            "  Preserved dev source (not deleted): {}",
            dev_src.display()
        );
    }
    if !res.config_refs.is_empty() {
        println!("  Config side-effect references still present (read-only audit):");
        print_config_hits(&res.config_refs);
    }
}

pub fn print_references(refs: &SkillReferences) {
    println!("Skill: {}", refs.skill);
    println!("  In Hub:        {}", refs.exists_in_hub);
    println!("  Dev Source:    {}", refs.is_dev_source);
    let ded: Vec<&str> = refs.dedicated_agents.iter().map(|a| a.as_str()).collect();
    let nat: Vec<&str> = refs.native_hub_agents.iter().map(|a| a.as_str()).collect();
    println!(
        "  DedicatedDir:  {}",
        if ded.is_empty() {
            "(none)".to_string()
        } else {
            ded.join(", ")
        }
    );
    println!(
        "  NativeHub:     {}",
        if nat.is_empty() {
            "(none)".to_string()
        } else {
            nat.join(", ")
        }
    );
    if refs.config_refs.is_empty() {
        println!("  Config Refs:   (none)");
    } else {
        println!("  Config Refs ({}):", refs.config_refs.len());
        print_config_hits(&refs.config_refs);
    }
}

fn print_config_hits(hits: &[ConfigRefHit]) {
    for hit in hits {
        let kind = match hit.kind {
            ConfigRefKind::MarkerBlock => "marker",
            ConfigRefKind::HookCommand => "hook",
            ConfigRefKind::PathReference => "path",
        };
        println!(
            "    - [{}] [{kind}] {}:{} -> {}",
            hit.agent,
            hit.file.display(),
            hit.line_number,
            hit.excerpt
        );
    }
}

pub fn print_update_checks(checks: &[SkillUpdateCheck]) {
    if checks.is_empty() {
        println!("No locked skills to check.");
        return;
    }
    for item in checks {
        match &item.result {
            UpdateStatus::UpToDate { commit_sha } => {
                println!("  [OK  ] {} (up to date: {:.10})", item.skill, commit_sha);
            }
            UpdateStatus::UpdateAvailable {
                current_sha,
                remote_sha,
            } => {
                println!(
                    "  [UPD ] {} ({:.10} -> {:.10})",
                    item.skill, current_sha, remote_sha
                );
            }
            UpdateStatus::NotTrackable { reason } => {
                println!("  [SKIP] {} ({reason})", item.skill);
            }
            UpdateStatus::CheckFailed { error } => {
                println!("  [ERR ] {} ({error})", item.skill);
            }
        }
    }
}

pub fn print_candidates(candidates: &[IntakeCandidate]) {
    if candidates.is_empty() {
        println!("No pending intake candidates.");
        return;
    }
    println!("{:<34} {:<20} PATH", "CANDIDATE ID", "CLASSIFICATION");
    println!("{}", "-".repeat(90));
    for c in candidates {
        let cls = match &c.classification {
            IntakeClassification::NewSkill => "new_skill".to_string(),
            IntakeClassification::IdenticalDuplicate => "identical_duplicate".to_string(),
            IntakeClassification::DriftConflict { diff } => {
                format!("drift_conflict({} files)", diff.files.len())
            }
        };
        println!("{:<34} {:<20} {}", c.id, cls, c.incoming_path.display());
    }
}

pub fn print_resolve(res: &ResolveResult) {
    println!(
        "Resolved '{}' with {:?} (tx: {})",
        res.candidate_id,
        res.decision,
        res.tx_id.as_deref().unwrap_or("none")
    );
}

pub fn print_watch_event(ev: &WatchEvent) {
    match ev {
        WatchEvent::CandidateDetected { candidate } => {
            println!(
                "[DETECTED] {} ({}) at {}",
                candidate.id,
                candidate.classification.label(),
                candidate.incoming_path.display()
            );
        }
        WatchEvent::AutoAbsorbed { candidate, tx_id } => {
            println!(
                "[ABSORBED] {} ({}) -> Hub (tx: {})",
                candidate.id,
                candidate.classification.label(),
                tx_id.as_deref().unwrap_or("none")
            );
        }
        WatchEvent::CandidateCleared { id } => {
            println!("[CLEARED ] {id}");
        }
        WatchEvent::HubUpdated {
            skill,
            new_hash,
            synced_copy_agents,
            tx_id,
        } => {
            if synced_copy_agents.is_empty() {
                println!(
                    "[HUB UPD ] {skill} updated in-place (sha256: {:.10})",
                    new_hash
                );
            } else {
                let list: Vec<&str> = synced_copy_agents.iter().map(|a| a.as_str()).collect();
                println!(
                    "[HUB UPD ] {skill} updated -> synced Copy agents: {} (tx: {})",
                    list.join(", "),
                    tx_id.as_deref().unwrap_or("none")
                );
            }
        }
        WatchEvent::WatchError { message } => {
            eprintln!("[WATCH ERR] {message}");
        }
    }
}

pub fn print_history(txs: &[TransactionSummary]) {
    if txs.is_empty() {
        println!("No transactions recorded yet.");
        return;
    }
    println!(
        "{:<28} {:<8} {:<7} SUMMARY",
        "TRANSACTION ID", "STATE", "ACTIONS"
    );
    println!("{}", "-".repeat(78));
    for tx in txs {
        let state = if tx.undone { "undone" } else { "active" };
        println!(
            "{:<28} {:<8} {:<7} {}",
            tx.id, state, tx.action_count, tx.summary
        );
    }
}

pub fn print_undo(res: &UndoResult) {
    println!(
        "Undid transaction '{}' ({} action(s) reverted).",
        res.tx_id, res.reverted_actions
    );
}

pub fn print_audit(report: &HygieneAuditReport) {
    println!(
        "Context Hygiene Audit (stale >= {}d, heavy >= {} startup tokens)\n",
        report.options.stale_days, report.options.heavy_token_threshold
    );

    println!("=== Per-Agent Startup Token Budget ===");
    println!(
        "{:<16} {:>7} {:>16} {:>7} {:>14}",
        "AGENT", "SKILLS", "STARTUP TOKENS", "STALE", "RECLAIMABLE"
    );
    println!("{}", "-".repeat(66));
    for b in &report.agent_budgets {
        println!(
            "{:<16} {:>7} {:>16} {:>7} {:>14}",
            b.agent.as_str(),
            b.loaded_skill_count,
            format!("~{}", b.total_startup_tokens),
            b.stale_skill_count,
            format!("~{}", b.reclaimable_tokens),
        );
    }

    println!(
        "\n=== Hub Skills ({} total | {} stale | {} heavy) ===",
        report.total_hub_skills, report.stale_skill_count, report.heavy_skill_count
    );
    println!(
        "{:<34} {:>9} {:>6} {:>8} {:<14} AGENTS",
        "SKILL", "TOKENS", "USES", "IDLE", "FLAGS"
    );
    println!("{}", "-".repeat(92));
    for s in &report.skills {
        let mut flags = Vec::new();
        if s.is_stale {
            flags.push("STALE");
        }
        if s.is_heavy {
            flags.push("HEAVY");
        }
        if s.is_dev_source {
            flags.push("dev");
        }
        let flag_str = if flags.is_empty() {
            "-".to_string()
        } else {
            flags.join(",")
        };
        let agents: Vec<&str> = s.active_agents.iter().map(|a| a.as_str()).collect();
        println!(
            "{:<34} {:>9} {:>6} {:>7}d {:<14} {}",
            s.skill.as_str(),
            format!("~{}", s.startup_tokens),
            s.usage.total_uses,
            s.inactive_days,
            flag_str,
            agents.join(",")
        );
    }
}

pub fn print_archive_result(res: &ArchiveResult) {
    println!(
        "Archived '{}' (reclaimed ~{} startup tokens/agent, tx: {})",
        res.skill,
        res.reclaimed_startup_tokens_per_agent,
        res.tx_id.as_deref().unwrap_or("none")
    );
    if !res.detached_agents.is_empty() {
        let list: Vec<&str> = res.detached_agents.iter().map(|a| a.as_str()).collect();
        println!("  Detached agents: {}", list.join(", "));
    }
    if let Some(dev) = &res.preserved_dev_source {
        println!("  Preserved dev source (not touched): {}", dev.display());
    }
    println!("  Restore anytime with: skillloom restore {}", res.skill);
}

pub fn print_archived_list(items: &[ArchivedSkillMeta]) {
    if items.is_empty() {
        println!("No archived skills.");
        return;
    }
    println!(
        "{:<34} {:>10} {:<12} PREVIOUS AGENTS",
        "ARCHIVED SKILL", "TOKENS", "ARCHIVED AT"
    );
    println!("{}", "-".repeat(80));
    for item in items {
        let agents: Vec<&str> = item.previous_agents.iter().map(|a| a.as_str()).collect();
        println!(
            "{:<34} {:>10} {:<12} {}",
            item.skill.as_str(),
            format!("~{}", item.startup_tokens),
            item.archived_at.format("%Y-%m-%d"),
            if agents.is_empty() {
                "-".to_string()
            } else {
                agents.join(",")
            }
        );
    }
}

pub fn print_restore_result(res: &RestoreResult) {
    println!(
        "Restored '{}'{} (tx: {})",
        res.skill,
        if res.restored_as_dev {
            " (dev mount)"
        } else {
            ""
        },
        res.tx_id.as_deref().unwrap_or("none")
    );
    if !res.restored_agents.is_empty() {
        let list: Vec<&str> = res.restored_agents.iter().map(|a| a.as_str()).collect();
        println!("  Re-linked agents: {}", list.join(", "));
    }
}

pub fn print_dev_roots(roots: &[std::path::PathBuf]) {
    if roots.is_empty() {
        println!(
            "No custom dev skills folders configured. Add one with `skillloom dev add-root <PATH>`."
        );
        return;
    }
    println!("Configured dev skills folders ({}):", roots.len());
    for root in roots {
        let status = if root.is_dir() { "ok" } else { "MISSING" };
        println!("  [{}] {}", status, root.display());
    }
}

pub fn print_dev_skills(items: &[DevSkillEntry]) {
    if items.is_empty() {
        println!("No dev skills discovered in configured dev folders.");
        return;
    }
    println!(
        "{:<28} {:<10} {:<24} SOURCE PATH",
        "SKILL", "MODE", "LINKED AGENTS"
    );
    println!("{}", "-".repeat(96));
    for item in items {
        let mode = if item.in_hub { "hub" } else { "direct" };
        let agents = if item.linked_agents.is_empty() {
            "-".to_string()
        } else {
            item.linked_agents
                .iter()
                .map(|a| a.as_str())
                .collect::<Vec<_>>()
                .join(",")
        };
        println!(
            "{:<28} {:<10} {:<24} {}",
            item.skill.as_str(),
            mode,
            agents,
            item.source_path.display()
        );
    }
}

pub fn print_search_results(query: &str, hits: &[RegistrySkillHit]) {
    if hits.is_empty() {
        println!("No skills found on skills.sh matching '{query}'.");
        return;
    }
    println!(
        "{:<28} {:>10}  INSTALL SPEC (skills.sh)",
        "SKILL", "INSTALLS"
    );
    println!("{}", "-".repeat(80));
    for hit in hits {
        println!(
            "{:<28} {:>10}  {}",
            hit.name, hit.installs, hit.install_spec
        );
    }
    println!("\nInstall with: skillloom install <INSTALL SPEC> --agents <agent1,agent2>");
}
