use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::error::EngineError;
use crate::manifest::atomic_write;

static TX_SEQ: AtomicU64 = AtomicU64::new(0);

/// Single reversible filesystem or manifest mutation recorded inside a transaction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TxAction {
    CreatedSymlink {
        link: PathBuf,
        target: PathBuf,
    },
    ReplacedSymlink {
        link: PathBuf,
        old_target: PathBuf,
        new_target: PathBuf,
    },
    RemovedSymlink {
        link: PathBuf,
        old_target: PathBuf,
    },
    BackedUpDir {
        original: PathBuf,
        backup: PathBuf,
    },
    CopiedDir {
        source: PathBuf,
        dest: PathBuf,
    },
    MovedDir {
        from: PathBuf,
        to: PathBuf,
    },
    UpdatedManifest {
        path: PathBuf,
        previous_content: Option<String>,
    },
}

/// Complete durable transaction journal record persisted as JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransactionRecord {
    pub id: String,
    pub created_at: DateTime<Utc>,
    pub summary: String,
    pub undone: bool,
    pub actions: Vec<TxAction>,
}

/// Lightweight metadata entry for listing transaction history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransactionSummary {
    pub id: String,
    pub created_at: DateTime<Utc>,
    pub summary: String,
    pub action_count: usize,
    pub undone: bool,
}

/// Outcome of rolling back a transaction via `undo`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UndoResult {
    pub tx_id: String,
    pub reverted_actions: usize,
}

/// Manages transaction journal storage, backups, undo, and backup pruning.
#[derive(Debug, Clone)]
pub struct JournalStore {
    journal_dir: PathBuf,
    backup_dir: PathBuf,
}

impl JournalStore {
    pub fn new(config_dir: &Path) -> Self {
        Self {
            journal_dir: config_dir.join("journal"),
            backup_dir: config_dir.join("backups"),
        }
    }

    pub fn journal_dir(&self) -> &Path {
        &self.journal_dir
    }

    pub fn backup_dir(&self) -> &Path {
        &self.backup_dir
    }

    pub fn begin(&self, summary: impl Into<String>) -> TransactionBuilder {
        let now = Utc::now();
        let seq = TX_SEQ.fetch_add(1, Ordering::Relaxed);
        let id = format!(
            "tx-{}-{:03}-{:04}",
            now.format("%Y%m%d-%H%M%S"),
            now.timestamp_subsec_millis(),
            seq % 10_000
        );
        TransactionBuilder {
            store: self.clone(),
            record: TransactionRecord {
                id,
                created_at: now,
                summary: summary.into(),
                undone: false,
                actions: Vec::new(),
            },
            backup_counter: 0,
        }
    }

    pub fn list_transactions(&self) -> Result<Vec<TransactionSummary>, EngineError> {
        let records = self.load_all_records()?;
        Ok(records
            .into_iter()
            .map(|r| TransactionSummary {
                id: r.id,
                created_at: r.created_at,
                summary: r.summary,
                action_count: r.actions.len(),
                undone: r.undone,
            })
            .collect())
    }

    pub fn load_record(&self, tx_id: &str) -> Result<TransactionRecord, EngineError> {
        let path = self.journal_dir.join(format!("{tx_id}.json"));
        if !path.exists() {
            return Err(EngineError::TransactionNotFound(tx_id.to_string()));
        }
        let raw =
            std::fs::read_to_string(&path).map_err(|source| EngineError::io(&path, source))?;
        serde_json::from_str(&raw).map_err(|source| EngineError::JournalJson { path, source })
    }

    pub fn save_record(&self, record: &TransactionRecord) -> Result<(), EngineError> {
        let path = self.journal_dir.join(format!("{}.json", record.id));
        let json =
            serde_json::to_string_pretty(record).map_err(|source| EngineError::JournalJson {
                path: path.clone(),
                source,
            })?;
        atomic_write(&path, json.as_bytes())
    }

    /// Roll back either the specified `tx_id` or the most recent non-undone transaction.
    pub fn undo(&self, tx_id: Option<&str>) -> Result<UndoResult, EngineError> {
        let mut record = match tx_id {
            Some(id) => self.load_record(id)?,
            None => self
                .load_all_records()?
                .into_iter()
                .find(|r| !r.undone)
                .ok_or(EngineError::NoTransactionsToUndo)?,
        };

        if record.undone {
            return Err(EngineError::TransactionAlreadyUndone(record.id));
        }

        let mut reverted = 0usize;
        for action in record.actions.iter().rev() {
            revert_action(action)?;
            reverted += 1;
        }

        record.undone = true;
        self.save_record(&record)?;

        // Clean up empty tx backup directory if everything was moved back out.
        let tx_backup = self.backup_dir.join(&record.id);
        let _ = remove_empty_dirs_upward(&tx_backup);

        Ok(UndoResult {
            tx_id: record.id,
            reverted_actions: reverted,
        })
    }

    /// Keep the `keep_last` most recent transactions and delete older journals + backup folders.
    pub fn prune_backups(&self, keep_last: usize) -> Result<usize, EngineError> {
        let records = self.load_all_records()?;
        if records.len() <= keep_last {
            return Ok(0);
        }

        let mut pruned = 0usize;
        for rec in records.into_iter().skip(keep_last) {
            let tx_backup = self.backup_dir.join(&rec.id);
            if tx_backup.exists() {
                std::fs::remove_dir_all(&tx_backup)
                    .map_err(|source| EngineError::io(&tx_backup, source))?;
            }
            let jpath = self.journal_dir.join(format!("{}.json", rec.id));
            if jpath.exists() {
                std::fs::remove_file(&jpath).map_err(|source| EngineError::io(&jpath, source))?;
            }
            pruned += 1;
        }
        Ok(pruned)
    }

    fn load_all_records(&self) -> Result<Vec<TransactionRecord>, EngineError> {
        if !self.journal_dir.exists() {
            return Ok(Vec::new());
        }
        let mut records = Vec::new();
        for entry_res in std::fs::read_dir(&self.journal_dir)
            .map_err(|source| EngineError::io(&self.journal_dir, source))?
        {
            let entry = entry_res.map_err(|source| EngineError::io(&self.journal_dir, source))?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let raw =
                std::fs::read_to_string(&path).map_err(|source| EngineError::io(&path, source))?;
            let rec: TransactionRecord = serde_json::from_str(&raw)
                .map_err(|source| EngineError::JournalJson { path, source })?;
            records.push(rec);
        }
        // Newest first (by created_at, then id descending for deterministic tie-breaking).
        records.sort_by(|a, b| {
            b.created_at
                .cmp(&a.created_at)
                .then_with(|| b.id.cmp(&a.id))
        });
        Ok(records)
    }
}

/// Active transaction builder that applies and journals reversible mutations.
pub struct TransactionBuilder {
    store: JournalStore,
    record: TransactionRecord,
    backup_counter: usize,
}

impl TransactionBuilder {
    pub fn id(&self) -> &str {
        &self.record.id
    }

    pub fn is_empty(&self) -> bool {
        self.record.actions.is_empty()
    }

    pub fn create_symlink(&mut self, link: &Path, target: &Path) -> Result<(), EngineError> {
        if let Some(parent) = link.parent() {
            std::fs::create_dir_all(parent).map_err(|source| EngineError::io(parent, source))?;
        }
        create_dir_symlink(target, link)?;
        self.record.actions.push(TxAction::CreatedSymlink {
            link: link.to_path_buf(),
            target: target.to_path_buf(),
        });
        Ok(())
    }

    pub fn replace_symlink(&mut self, link: &Path, new_target: &Path) -> Result<(), EngineError> {
        let old_target =
            std::fs::read_link(link).map_err(|source| EngineError::io(link, source))?;
        remove_symlink_path(link)?;
        create_dir_symlink(new_target, link)?;
        self.record.actions.push(TxAction::ReplacedSymlink {
            link: link.to_path_buf(),
            old_target,
            new_target: new_target.to_path_buf(),
        });
        Ok(())
    }

    pub fn remove_symlink(&mut self, link: &Path) -> Result<(), EngineError> {
        let old_target =
            std::fs::read_link(link).map_err(|source| EngineError::io(link, source))?;
        remove_symlink_path(link)?;
        self.record.actions.push(TxAction::RemovedSymlink {
            link: link.to_path_buf(),
            old_target,
        });
        Ok(())
    }

    /// Move an existing real directory into the transaction's backup folder.
    pub fn backup_dir(&mut self, original: &Path, label: &str) -> Result<PathBuf, EngineError> {
        let name = original
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "dir".to_string());
        self.backup_counter += 1;
        let backup = self
            .store
            .backup_dir
            .join(&self.record.id)
            .join(format!("{:02}-{label}", self.backup_counter))
            .join(name);

        move_dir_with_fallback(original, &backup)?;
        self.record.actions.push(TxAction::BackedUpDir {
            original: original.to_path_buf(),
            backup: backup.clone(),
        });
        Ok(backup)
    }

    /// Copy `source` recursively to `dest` (dest must not exist; back it up first if replacing).
    pub fn copy_dir(&mut self, source: &Path, dest: &Path) -> Result<(), EngineError> {
        copy_dir_recursive(source, dest)?;
        self.record.actions.push(TxAction::CopiedDir {
            source: source.to_path_buf(),
            dest: dest.to_path_buf(),
        });
        Ok(())
    }

    /// Move a directory from `from` to `to` (with cross-device fallback).
    pub fn move_dir(&mut self, from: &Path, to: &Path) -> Result<(), EngineError> {
        move_dir_with_fallback(from, to)?;
        self.record.actions.push(TxAction::MovedDir {
            from: from.to_path_buf(),
            to: to.to_path_buf(),
        });
        Ok(())
    }

    /// Write updated manifest content while recording the prior content for rollback.
    pub fn write_manifest(&mut self, path: &Path, new_content: &str) -> Result<(), EngineError> {
        let previous_content = if path.exists() {
            Some(std::fs::read_to_string(path).map_err(|source| EngineError::io(path, source))?)
        } else {
            None
        };
        atomic_write(path, new_content.as_bytes())?;
        self.record.actions.push(TxAction::UpdatedManifest {
            path: path.to_path_buf(),
            previous_content,
        });
        Ok(())
    }

    /// Persist the transaction journal (if any actions occurred) and return the record.
    pub fn commit(self) -> Result<TransactionRecord, EngineError> {
        if !self.record.actions.is_empty() {
            self.store.save_record(&self.record)?;
        }
        Ok(self.record)
    }
}

fn revert_action(action: &TxAction) -> Result<(), EngineError> {
    match action {
        TxAction::CreatedSymlink { link, .. } => {
            if link.symlink_metadata().is_ok() {
                remove_symlink_path(link)?;
            }
        }
        TxAction::ReplacedSymlink {
            link, old_target, ..
        } => {
            if link.symlink_metadata().is_ok() {
                remove_symlink_path(link)?;
            }
            create_dir_symlink(old_target, link)?;
        }
        TxAction::RemovedSymlink { link, old_target } => {
            if let Some(parent) = link.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|source| EngineError::io(parent, source))?;
            }
            create_dir_symlink(old_target, link)?;
        }
        TxAction::BackedUpDir { original, backup } => {
            if original.symlink_metadata().is_ok() {
                remove_any(original)?;
            }
            move_dir_with_fallback(backup, original)?;
        }
        TxAction::CopiedDir { dest, .. } => {
            if dest.exists() {
                std::fs::remove_dir_all(dest).map_err(|source| EngineError::io(dest, source))?;
            }
        }
        TxAction::MovedDir { from, to } => {
            if from.symlink_metadata().is_ok() {
                remove_any(from)?;
            }
            move_dir_with_fallback(to, from)?;
        }
        TxAction::UpdatedManifest {
            path,
            previous_content,
        } => match previous_content {
            Some(prev) => atomic_write(path, prev.as_bytes())?,
            None => {
                if path.exists() {
                    std::fs::remove_file(path).map_err(|source| EngineError::io(path, source))?;
                }
            }
        },
    }
    Ok(())
}

/// Move directory `from` -> `to`, falling back to recursive copy + remove on cross-device rename (`EXDEV`).
pub fn move_dir_with_fallback(from: &Path, to: &Path) -> Result<(), EngineError> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(|source| EngineError::io(parent, source))?;
    }
    match std::fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(err) if is_cross_device_error(&err) => move_dir_via_copy_remove(from, to),
        Err(err) => Err(EngineError::io(from, err)),
    }
}

/// Explicit copy + remove move helper (used for cross-device fallback and direct testing).
pub fn move_dir_via_copy_remove(from: &Path, to: &Path) -> Result<(), EngineError> {
    copy_dir_recursive(from, to)?;
    std::fs::remove_dir_all(from).map_err(|source| EngineError::io(from, source))?;
    Ok(())
}

fn is_cross_device_error(err: &std::io::Error) -> bool {
    if err.kind() == std::io::ErrorKind::CrossesDevices {
        return true;
    }
    // Unix EXDEV = 18 on macOS & Linux; Windows ERROR_NOT_SAME_DEVICE = 17.
    matches!(err.raw_os_error(), Some(18) | Some(17))
}

/// Recursively copy `source` directory into `dest`, preserving file permissions.
pub fn copy_dir_recursive(source: &Path, dest: &Path) -> Result<(), EngineError> {
    let resolved_src = std::fs::canonicalize(source).map_err(|err| EngineError::io(source, err))?;
    std::fs::create_dir_all(dest).map_err(|err| EngineError::io(dest, err))?;

    for entry_res in WalkDir::new(&resolved_src).follow_links(false) {
        let entry = entry_res.map_err(|e| EngineError::Walk {
            path: source.to_path_buf(),
            message: e.to_string(),
        })?;
        let rel = entry
            .path()
            .strip_prefix(&resolved_src)
            .map_err(|e| EngineError::Walk {
                path: entry.path().to_path_buf(),
                message: e.to_string(),
            })?;
        if rel.as_os_str().is_empty() {
            continue;
        }
        let target_path = dest.join(rel);
        let ftype = entry.file_type();
        if ftype.is_dir() {
            std::fs::create_dir_all(&target_path)
                .map_err(|err| EngineError::io(&target_path, err))?;
        } else if ftype.is_symlink() {
            let link_target = std::fs::read_link(entry.path())
                .map_err(|err| EngineError::io(entry.path(), err))?;
            create_symlink_preserve(&link_target, &target_path, entry.path())?;
        } else {
            if let Some(parent) = target_path.parent() {
                std::fs::create_dir_all(parent).map_err(|err| EngineError::io(parent, err))?;
            }
            std::fs::copy(entry.path(), &target_path)
                .map_err(|err| EngineError::io(&target_path, err))?;
            if let Ok(meta) = entry.metadata() {
                let _ = std::fs::set_permissions(&target_path, meta.permissions());
            }
        }
    }

    Ok(())
}

pub fn create_dir_symlink(target: &Path, link: &Path) -> Result<(), EngineError> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link).map_err(|source| EngineError::io(link, source))
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_dir(target, link)
            .map_err(|source| EngineError::io(link, source))
    }
}

fn create_symlink_preserve(
    target: &Path,
    link: &Path,
    _original_link: &Path,
) -> Result<(), EngineError> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link).map_err(|source| EngineError::io(link, source))
    }
    #[cfg(windows)]
    {
        if _original_link.is_dir() {
            std::os::windows::fs::symlink_dir(target, link)
                .map_err(|source| EngineError::io(link, source))
        } else {
            std::os::windows::fs::symlink_file(target, link)
                .map_err(|source| EngineError::io(link, source))
        }
    }
}

fn remove_symlink_path(link: &Path) -> Result<(), EngineError> {
    #[cfg(windows)]
    {
        if let Err(file_err) = std::fs::remove_file(link) {
            std::fs::remove_dir(link).map_err(|_| EngineError::io(link, file_err))?;
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        std::fs::remove_file(link).map_err(|source| EngineError::io(link, source))
    }
}

fn remove_any(path: &Path) -> Result<(), EngineError> {
    let meta = std::fs::symlink_metadata(path).map_err(|source| EngineError::io(path, source))?;
    if meta.file_type().is_symlink() {
        remove_symlink_path(path)
    } else if meta.is_dir() {
        std::fs::remove_dir_all(path).map_err(|source| EngineError::io(path, source))
    } else {
        std::fs::remove_file(path).map_err(|source| EngineError::io(path, source))
    }
}

fn remove_empty_dirs_upward(dir: &Path) -> Result<(), std::io::Error> {
    if !dir.exists() {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir)? {
        let p = entry?.path();
        if p.is_dir() {
            let _ = remove_empty_dirs_upward(&p);
        }
    }
    let _ = std::fs::remove_dir(dir);
    Ok(())
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;
    use crate::hash::hash_dir;

    #[test]
    fn transaction_backup_replace_and_lifo_undo_restores_exact_state() {
        let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
        let cfg = tmp.path().join("cfg");
        let hub_skill = tmp.path().join("hub/demo");
        let agent_skill = tmp.path().join("agent/demo");
        let manifest_path = cfg.join("manifest.toml");

        std::fs::create_dir_all(&hub_skill).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(hub_skill.join("SKILL.md"), "# Hub version\n")
            .unwrap_or_else(|e| panic!("{e}"));

        std::fs::create_dir_all(&agent_skill).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(agent_skill.join("SKILL.md"), "# Old agent copy\n")
            .unwrap_or_else(|e| panic!("{e}"));
        let before_hash = hash_dir(&agent_skill).unwrap_or_else(|e| panic!("{e}"));

        let store = JournalStore::new(&cfg);
        let mut tx = store.begin("replace agent copy with symlink");
        tx.backup_dir(&agent_skill, "claude")
            .unwrap_or_else(|e| panic!("{e}"));
        tx.create_symlink(&agent_skill, &hub_skill)
            .unwrap_or_else(|e| panic!("{e}"));
        tx.write_manifest(&manifest_path, "version = 1\n")
            .unwrap_or_else(|e| panic!("{e}"));
        let record = tx.commit().unwrap_or_else(|e| panic!("{e}"));

        assert!(agent_skill.is_symlink());
        assert!(manifest_path.exists());
        assert_eq!(record.actions.len(), 3);

        // Undo must remove symlink, restore original real dir, and remove newly created manifest.
        let undo_res = store.undo(None).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(undo_res.tx_id, record.id);
        assert_eq!(undo_res.reverted_actions, 3);
        assert!(!agent_skill.is_symlink());
        assert!(agent_skill.is_dir());
        assert_eq!(
            hash_dir(&agent_skill).unwrap_or_else(|e| panic!("{e}")),
            before_hash
        );
        assert!(!manifest_path.exists());

        // Undoing the same transaction twice must fail cleanly.
        assert!(matches!(
            store.undo(Some(&record.id)),
            Err(EngineError::TransactionAlreadyUndone(_))
        ));
    }

    #[test]
    fn move_dir_via_copy_remove_preserves_nested_files() {
        let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
        let src = tmp.path().join("src");
        let dst = tmp.path().join("nested/dst");
        std::fs::create_dir_all(src.join("scripts")).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(src.join("SKILL.md"), "# Skill\n").unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(src.join("scripts/check.sh"), "#!/bin/sh\necho hi\n")
            .unwrap_or_else(|e| panic!("{e}"));
        let expected_hash = hash_dir(&src).unwrap_or_else(|e| panic!("{e}"));

        move_dir_via_copy_remove(&src, &dst).unwrap_or_else(|e| panic!("{e}"));
        assert!(!src.exists());
        assert_eq!(
            hash_dir(&dst).unwrap_or_else(|e| panic!("{e}")),
            expected_hash
        );
    }

    #[test]
    fn prune_backups_retains_latest_n_transactions() {
        let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
        let cfg = tmp.path().join("cfg");
        let store = JournalStore::new(&cfg);

        for i in 0..4 {
            let dir = tmp.path().join(format!("d{i}"));
            std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
            std::fs::write(dir.join("a.txt"), format!("v{i}")).unwrap_or_else(|e| panic!("{e}"));
            let mut tx = store.begin(format!("tx {i}"));
            tx.backup_dir(&dir, "test")
                .unwrap_or_else(|e| panic!("{e}"));
            tx.commit().unwrap_or_else(|e| panic!("{e}"));
        }

        assert_eq!(
            store
                .list_transactions()
                .unwrap_or_else(|e| panic!("{e}"))
                .len(),
            4
        );
        let pruned = store.prune_backups(2).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(pruned, 2);
        assert_eq!(
            store
                .list_transactions()
                .unwrap_or_else(|e| panic!("{e}"))
                .len(),
            2
        );
    }
}
