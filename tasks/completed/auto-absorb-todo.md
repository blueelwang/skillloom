# Tasks: auto-absorb

> Plan: [tasks/plan.md](./plan.md) | Spec: [SPEC-auto-absorb.md](../SPEC-auto-absorb.md)

## Task 1: Workspace `notify` dep, crate scaffold, `error.rs` & `model.rs`

**Description:** Add approved `notify = "8"` dependency and `crates/auto-absorb` to workspace `Cargo.toml`; implement `AbsorbError` and all public serializable domain types (`AbsorbPolicy`, `IntakeClassification`, `IntakeCandidate`, `AbsorbDecision`, `ResolveResult`, `WatchConfig`, `WatchEvent`).

**Acceptance criteria:**
- [x] All public model types round-trip cleanly through `serde_json`
- [x] `WatchConfig::default()` uses `AbsorbPolicy::SafeNotify` and `Duration::from_millis(1500)`
- [x] Crate compiles cleanly under workspace strict Clippy lints

**Verification:**
- [x] Tests pass: `cargo test -p skillloom-auto-absorb model`
- [x] Build succeeds: `cargo check -p skillloom-auto-absorb`

**Dependencies:** None

**Files likely touched:**
- `Cargo.toml`
- `crates/auto-absorb/Cargo.toml`
- `crates/auto-absorb/src/error.rs`
- `crates/auto-absorb/src/model.rs`
- `crates/auto-absorb/src/lib.rs`

**Estimated scope:** Medium (5 files)

---

## Task 2: 3-way candidate scanner (`scanner.rs`) & persistent queue (`queue.rs`)

**Description:** Implement `scan_candidates` (and single-candidate `classify_candidate`) plus atomic JSON `PendingQueue` at `<config_dir>/pending-absorb.json` with automatic stale-entry pruning.

**Acceptance criteria:**
- [x] Accurately classifies `NewSkill`, `IdenticalDuplicate`, and `DriftConflict { diff }` (including unified text diff hunks)
- [x] Skips symlinks, `AgentRegistry::is_ignored` entries, directories without `SKILL.md`, `allow_local_only`, `allow_local_override`, and managed `SyncMode::Copy` targets
- [x] `PendingQueue` persists atomically and prunes entries whose directory no longer exists or became a symlink

**Verification:**
- [x] Tests pass: `cargo test -p skillloom-auto-absorb scanner && cargo test -p skillloom-auto-absorb queue`
- [x] Build succeeds: `cargo check -p skillloom-auto-absorb`

**Dependencies:** Task 1

**Files likely touched:**
- `crates/auto-absorb/src/scanner.rs`
- `crates/auto-absorb/src/queue.rs`

**Estimated scope:** Small (2 files)

---

## Checkpoint: Classification & Queue (After Tasks 1-2)
- [x] `model`, `scanner`, and `queue` unit tests pass
- [x] `cargo clippy --workspace --all-targets -- -D warnings` passes cleanly

---

## Task 3: Transactional resolution engine (`resolver.rs`)

**Description:** Implement `resolve_candidate` executing all 6 `AbsorbDecision` variants (`AbsorbNew`, `Deduplicate`, `OverwriteHub`, `KeepHub`, `KeepLocalOnly`, `MarkLocalOverride`) inside `JournalStore` transactions and removing resolved entries from `PendingQueue`.

**Acceptance criteria:**
- [x] `AbsorbNew` moves incoming skill to Hub, links back to `DedicatedDir` source (leaves `NativeHub` clean), optionally links `also_link_agents`, and updates `manifest.toml`
- [x] `Deduplicate`, `OverwriteHub`, and `KeepHub` back up displaced real directories and are 100% reversible via `SsotEngine::undo`
- [x] `KeepLocalOnly` and `MarkLocalOverride` update `manifest.toml` so future scans ignore the skill

**Verification:**
- [x] Tests pass: `cargo test -p skillloom-auto-absorb resolver`
- [x] Build succeeds: `cargo check -p skillloom-auto-absorb`

**Dependencies:** Task 2

**Files likely touched:**
- `crates/auto-absorb/src/resolver.rs`

**Estimated scope:** Small (1 file)

---

## Task 4: Cross-platform `notify` watcher with debounce (`watcher.rs`) & `AbsorbService` facade (`lib.rs`)

**Description:** Implement `start_watcher` using `notify` (canonicalizing watched roots for macOS `/var` → `/private/var`), per-`(agent, skill)` write-stability debounce loop, `SafeNotify` vs `AutoSafe` (pausing on `DriftConflict`), clean `WatchHandle` shutdown on `stop()` / `Drop`, and wire the `AbsorbService` facade in `lib.rs`.

**Acceptance criteria:**
- [x] Watcher maps nested file events inside `<skills_dir>/<skill>/...` to `(agent, skill)` and debounces until quiet
- [x] `SafeNotify` enqueues and emits `WatchEvent::CandidateDetected`
- [x] `AutoSafe` auto-absorbs `NewSkill` and `IdenticalDuplicate` (emitting `WatchEvent::AutoAbsorbed`), while ALWAYS pausing on `DriftConflict` (emitting `WatchEvent::CandidateDetected`)
- [x] Dropping or stopping `WatchHandle` terminates the background thread cleanly

**Verification:**
- [x] Tests pass: `cargo test -p skillloom-auto-absorb`
- [x] Build succeeds: `cargo check -p skillloom-auto-absorb`

**Dependencies:** Task 3

**Files likely touched:**
- `crates/auto-absorb/src/watcher.rs`
- `crates/auto-absorb/src/lib.rs`

**Estimated scope:** Small (2 files)

---

## Checkpoint: Watcher & Resolution (After Tasks 3-4)
- [x] All unit tests pass; `cargo clippy --workspace --all-targets -- -D warnings` passes cleanly

---

## Task 5: Live watcher & rollback integration tests + full workspace gate

**Description:** Add end-to-end integration tests in `crates/auto-absorb/tests/absorb_integration.rs` exercising real macOS FSEvents watcher detection (`SafeNotify` + `AutoSafe` new-skill auto-absorb + `AutoSafe` drift-conflict pause), all 6 resolutions + `undo` rollback, and run full workspace `test`, `clippy`, and `fmt`.

**Acceptance criteria:**
- [x] Real OS file watcher test passes reliably in isolated `TempDir` for both `SafeNotify` and `AutoSafe`
- [x] Every mutating `AbsorbDecision` verified reversible via `SsotEngine::undo`
- [x] `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo fmt --check` exit 0

**Verification:**
- [x] Tests pass: `cargo test --workspace -- --nocapture`
- [x] Lint & format pass: `cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --check`

**Dependencies:** Task 4

**Files likely touched:**
- `crates/auto-absorb/tests/absorb_integration.rs`

**Estimated scope:** Small (1 file)

---

## Checkpoint: Complete (After Task 5)
- [x] All 4 Success Criteria in `SPEC-auto-absorb.md` verified
- [x] Ready for human review before moving to `SPEC-cli.md`
