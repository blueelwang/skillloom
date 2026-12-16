# Implementation Plan: ssot-engine

> Module: `ssot-engine` ([SPEC-ssot-engine.md](../SPEC-ssot-engine.md))
> Task list target: [tasks/todo.md](./todo.md)

## Overview

Implement `crates/ssot-engine` (`skillloom-ssot-engine`), the local-only Single Source of Truth (SSOT) engine built on top of `skillloom-agent-registry`. It provides declarative manifest management (`~/.config/skillloom/manifest.toml`), deterministic SHA-256 skill directory hashing, file-level + unified text diffing, transactional filesystem mutations with automatic backups and LIFO `undo` rollback, full `doctor` diagnostics, `Skill × Agent` distribution status matrix, dual-mode `sync` (`Symlink` and `Copy`), and `promote`.

## Architecture Decisions

- **Centralized transactional mutation boundary**: Every write/link/move/backup flows through `journal::Transaction` so every operation automatically produces a durable JSON journal under `<config_dir>/journal/<tx_id>.json` and supports deterministic LIFO `undo`.
- **Cross-device safe directory moves**: Moving a directory into `<config_dir>/backups/<tx_id>/` tries `fs::rename` first and transparently falls back to recursive copy + remove if the rename fails across filesystem boundaries (`EXDEV`).
- **One-hop symlink equivalence**: Existing relative symlinks (e.g., `../../.agents/skills/foo` from Orca or `npx skills`) whose normalized one-hop target equals `<hub_dir>/<skill>` are treated as healthy without churning; newly created symlinks always use absolute paths pointing to `<hub_dir>/<skill>`.
- **Copy-mode drift tracking**: When an agent uses `SyncMode::Copy`, `ssot-engine` compares the live SHA-256 tree hash of the agent's copy against the Hub's SHA-256 hash — no hidden sidecar files needed inside skill directories.
- **No `unwrap()` / `expect()` in library code**: All errors map cleanly into `EngineError` with file path and operation context.

## Dependency Graph

```text
Task 1: Workspace deps + error.rs + skill.rs (SkillName, frontmatter)
        │
        ├── Task 2: manifest.rs (Manifest, TargetPolicy, atomic I/O)
        │       │
        │       ├── Task 3: hash.rs + diff.rs (SHA-256 tree hash & DirDiff)
        │       │
        │       └── Task 4: journal.rs (Transaction, backups, cross-dev move, LIFO undo)
        │               │
        │               ├── Task 5: doctor.rs + status.rs (Diagnostics & SkillMatrix)
        │               │
        │               └── Task 6: sync.rs + lib.rs (plan_sync, apply_sync, promote, SsotEngine)
        │                       │
        │                       └── Task 7: Integration tests & full workspace quality gate
```

## Task List

### Phase 1: Foundation
- [x] Task 1: Add approved workspace deps, scaffold `crates/ssot-engine`, implement `error.rs` and `skill.rs`
- [x] Task 2: Implement declarative `Manifest`, `TargetPolicy`, and atomic load/save (`manifest.rs`)

### Checkpoint: Foundation
- [x] `cargo test -p skillloom-ssot-engine` passes skill & manifest tests; `clippy` clean

### Phase 2: Content Inspection & Transactions
- [x] Task 3: Implement deterministic directory SHA-256 hashing (`hash.rs`) and file-level + unified diff (`diff.rs`)
- [x] Task 4: Implement transactional backup journal, cross-device move fallback, LIFO `undo`, and `prune_backups` (`journal.rs`)

### Checkpoint: Content & Transactions
- [x] Hash, diff, and real filesystem rollback tests pass; `clippy` clean

### Phase 3: Diagnostics, Sync & Promotion
- [x] Task 5: Implement read-only `doctor` diagnostics (`doctor.rs`) and `Skill × Agent` status matrix (`status.rs`)
- [x] Task 6: Implement `plan_sync`, `apply_sync` (Symlink + Copy), `promote`, and `SsotEngine` facade (`sync.rs`, `lib.rs`)
- [x] Task 7: Write end-to-end integration test suite (`tests/engine_integration.rs`) and run full workspace gate

### Checkpoint: Complete
- [x] All 5 Success Criteria in `SPEC-ssot-engine.md` verified
- [x] Ready for human review before moving to `SPEC-package-lifecycle.md` / `SPEC-auto-absorb.md`

## Risks and Mitigations

| Risk | Impact | Mitigation |
|---|---|---|
| Partial failure mid-sync leaves inconsistent links or missing dirs | High | Record every action in journal as it executes; if a later step fails, callers/tests can rollback via `undo` and backups are never deleted before commit |
| Recursive copy following symlink loops | Med | Copy/hash walkers do not follow internal symlinks blindly (skip or preserve safely) and ignore `.git`, `.DS_Store`, `__pycache__` |
| Non-UTF-8 files crashing diff generator | Med | Detect invalid UTF-8 cleanly and emit `FileDiffContent::Binary { left_size, right_size }` instead of failing |

## Open Questions

- None (all decisions approved and recorded in `SPEC-ssot-engine.md`).
