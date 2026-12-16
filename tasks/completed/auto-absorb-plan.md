# Implementation Plan: auto-absorb

> Module: `auto-absorb` ([SPEC-auto-absorb.md](../SPEC-auto-absorb.md))
> Task list target: [tasks/todo.md](./todo.md)

## Overview

Implement `crates/auto-absorb` (`skillloom-auto-absorb`), the real-time and on-demand reverse-absorption guardian built on `skillloom-ssot-engine` and `skillloom-agent-registry`. It scans active agent `skills/` directories for newly dropped real skill folders, classifies each into `NewSkill`, `IdenticalDuplicate`, or `DriftConflict { diff }`, persists a shared pending confirmation queue (`~/.config/skillloom/pending-absorb.json`), executes all 6 user resolution decisions inside reversible `JournalStore` transactions, and runs a cross-platform `notify` filesystem watcher with per-candidate write-stability debounce.

## Architecture Decisions

- **Deterministic candidate ID (`<agent_id>/<skill_name>`)**: Upserts cleanly in the persistent queue without duplicates even if multiple filesystem events fire for the same skill folder.
- **Self-echo & half-write immunity**:
  - Watcher maps any nested file event inside `<skills_dir>/<skill>/...` up to `(agent_id, skill_name)` and resets that candidate's debounce deadline (`now + debounce`).
  - Only after `debounce` elapses with zero new events AND the directory is a real dir containing `SKILL.md` (and not ignored / symlink / `allow_local_only` / `allow_local_override` / valid `Copy`-mode target) does classification fire.
  - An in-flight suppression set prevents watcher echo while `AutoSafe` resolves a candidate.
- **Strict safety invariant on `DriftConflict`**: Even under `AbsorbPolicy::AutoSafe`, a `DriftConflict` is NEVER auto-applied — it is always persisted to `PendingQueue` and emitted as `WatchEvent::CandidateDetected`.
- **Clean shutdown**: `WatchHandle` holds a stop signal (`Arc<AtomicBool>`) + join handle and stops the debounce worker cleanly on `stop()` or `Drop` (no leaked background threads).

## Dependency Graph

```text
Task 1: Workspace `notify` dep + error.rs + model.rs
        │
        ├── Task 2: scanner.rs (3-way classification) + queue.rs (atomic JSON queue)
        │       │
        │       ├── Task 3: resolver.rs (all 6 AbsorbDecision transactional resolutions)
        │       │       │
        │       │       └── Task 4: watcher.rs (notify + debounce loop) + lib.rs facade
        │       │               │
        │       │               └── Task 5: Live watcher & undo integration tests + workspace gate
```

## Task List

### Phase 1: Models, Scanner & Queue
- [x] Task 1: Add `notify = "8"` to workspace, scaffold `crates/auto-absorb`, implement `error.rs` & `model.rs`
- [x] Task 2: Implement 3-way `scanner.rs` (`NewSkill` / `IdenticalDuplicate` / `DriftConflict`) and atomic `PendingQueue` (`queue.rs`)

### Checkpoint: Classification & Queue
- [x] Scanner and persistent queue unit tests pass; `clippy` clean

### Phase 2: Resolver & Watcher
- [x] Task 3: Implement transactional `resolver.rs` covering all 6 `AbsorbDecision` variants
- [x] Task 4: Implement `notify`-backed `watcher.rs` with per-candidate debounce, `SafeNotify` / `AutoSafe`, clean `WatchHandle` shutdown, and `AbsorbService` facade (`lib.rs`)

### Checkpoint: Watcher & Resolution
- [x] All resolution & watcher unit tests pass; `clippy` clean

### Phase 3: End-to-End Verification
- [x] Task 5: Write live FSEvents watcher + rollback integration suite (`tests/absorb_integration.rs`) and pass full workspace gate

### Checkpoint: Complete
- [x] All 4 Success Criteria in `SPEC-auto-absorb.md` verified
- [x] Ready for human review before moving to `SPEC-cli.md`

## Risks and Mitigations

| Risk | Impact | Mitigation |
|---|---|---|
| Flaky OS file-watcher tests on macOS FSEvents latency | Med | Use real `TempDir` with generous receive timeout (e.g., 3s) and short test debounce (120ms), plus `canonicalize` path normalization for `/var` vs `/private/var` on macOS! |
| macOS `/var` vs `/private/var` symlink mismatch in `notify` event paths | High | Canonicalize watched `skills_dir` roots when registering watchers and match incoming event paths against canonicalized roots |
| `AutoSafe` accidentally overwriting drifted Hub skill | High | Explicit match arm enforces `DriftConflict` ALWAYS takes the `SafeNotify` queue branch |

## Open Questions

- None (all decisions approved and recorded in `SPEC-auto-absorb.md`).
