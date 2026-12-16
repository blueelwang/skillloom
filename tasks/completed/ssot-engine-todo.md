# Tasks: ssot-engine

> Plan: [tasks/plan.md](./plan.md) | Spec: [SPEC-ssot-engine.md](../SPEC-ssot-engine.md)

## Task 1: Workspace deps, crate scaffold, `error.rs` & `skill.rs`

**Description:** Add approved crates (`sha2`, `walkdir`, `similar`, `chrono`) to workspace `Cargo.toml`, scaffold `crates/ssot-engine`, define typed `EngineError`, validated `SkillName`, and resilient `SKILL.md` YAML frontmatter parser (`SkillMetadata`).

**Acceptance criteria:**
- [x] `SkillName::new` rejects empty strings, path separators (`/`, `\`), leading `.`, and `..`; accepts valid skill names like `git-workflow` and `mysql_ddl`
- [x] `parse_skill_metadata` extracts `name` and `description` from YAML frontmatter and degrades gracefully (returns `None` fields, no error) on missing/malformed frontmatter
- [x] Workspace builds cleanly with zero Clippy warnings

**Verification:**
- [x] Tests pass: `cargo test -p skillloom-ssot-engine skill`
- [x] Build succeeds: `cargo check -p skillloom-ssot-engine`
- [x] Manual check: Verify `Cargo.toml` workspace lints inherited by `crates/ssot-engine`

**Dependencies:** None

**Files likely touched:**
- `Cargo.toml`
- `crates/ssot-engine/Cargo.toml`
- `crates/ssot-engine/src/error.rs`
- `crates/ssot-engine/src/skill.rs`
- `crates/ssot-engine/src/lib.rs`

**Estimated scope:** Medium (5 files)

---

## Task 2: Declarative `Manifest` & atomic persistence (`manifest.rs`)

**Description:** Implement `Manifest` (`version`, `dev_roots`, `dev_sources`, `targets`) and `TargetPolicy`, with default initialization when `manifest.toml` does not yet exist and crash-safe atomic write (`tmp` + `rename`).

**Acceptance criteria:**
- [x] Loading a missing `manifest.toml` returns a clean default `Manifest { version: 1, .. }`
- [x] `save_manifest` writes atomically and round-trips through `load_manifest` without loss
- [x] Rejects unsupported manifest versions (> 1) or malformed TOML with structured `EngineError`

**Verification:**
- [x] Tests pass: `cargo test -p skillloom-ssot-engine manifest`
- [x] Build succeeds: `cargo check -p skillloom-ssot-engine`
- [x] Manual check: Confirm no leftover `.tmp.*` files after save

**Dependencies:** Task 1

**Files likely touched:**
- `crates/ssot-engine/src/manifest.rs`

**Estimated scope:** Small (1 file)

---

## Checkpoint: Foundation (After Tasks 1-2)
- [x] `cargo test -p skillloom-ssot-engine` passes skill and manifest tests
- [x] `cargo clippy --workspace --all-targets -- -D warnings` passes cleanly

---

## Task 3: Deterministic tree hashing (`hash.rs`) & file-level diff (`diff.rs`)

**Description:** Implement reproducible SHA-256 directory tree hashing (ignoring `.git`, `.DS_Store`, `__pycache__`) and `diff_dirs` returning structured `DirDiff` with added/removed/modified files, unified text hunks via `similar`, and safe binary file handling.

**Acceptance criteria:**
- [x] Identical trees produce identical SHA-256 hex digest even when `.DS_Store` or `.git/` differ; modifying a single byte or filename changes the hash
- [x] `diff_dirs` reports `identical = true` for equal trees and lists added, removed, and modified files with unified text diff hunks for UTF-8 files
- [x] Non-UTF-8 binary files produce `Binary` diff entries without errors or panics

**Verification:**
- [x] Tests pass: `cargo test -p skillloom-ssot-engine hash && cargo test -p skillloom-ssot-engine diff`
- [x] Build succeeds: `cargo check -p skillloom-ssot-engine`
- [x] Manual check: Inspect sample unified diff output in test assertions

**Dependencies:** Task 2

**Files likely touched:**
- `crates/ssot-engine/src/hash.rs`
- `crates/ssot-engine/src/diff.rs`

**Estimated scope:** Small (2 files)

---

## Task 4: Transactional journal, backup & LIFO `undo` (`journal.rs`)

**Description:** Implement `Transaction` execution helpers (create/replace symlink, backup directory with cross-device fallback, recursive copy, move directory, manifest snapshot), durable JSON journal storage under `<config_dir>/journal/`, LIFO `undo(tx_id)`, `list_transactions`, and `prune_backups`.

**Acceptance criteria:**
- [x] Every directory replacement moves the displaced directory into `<config_dir>/backups/<tx_id>/...` before modifying the destination
- [x] `undo` reverses actions in strict LIFO order, restoring backed-up directories, previous symlinks, and previous manifest content
- [x] `prune_backups(keep_last)` keeps the N newest backup/journal entries and removes older ones safely

**Verification:**
- [x] Tests pass: `cargo test -p skillloom-ssot-engine journal`
- [x] Build succeeds: `cargo check -p skillloom-ssot-engine`
- [x] Manual check: Confirm cross-device copy+remove fallback helper is tested directly

**Dependencies:** Task 3

**Files likely touched:**
- `crates/ssot-engine/src/journal.rs`

**Estimated scope:** Medium (1-2 files)

---

## Checkpoint: Content & Transactions (After Tasks 3-4)
- [x] `hash`, `diff`, and `journal` unit tests all pass
- [x] `cargo clippy --workspace --all-targets -- -D warnings` passes cleanly

---

## Task 5: Diagnostics (`doctor.rs`) & distribution matrix (`status.rs`)

**Description:** Implement read-only `doctor` auditing across dev sources, unified hub, and all detected/configured agents (detecting all 11 `DiagnosticKind` variants with hash-backed `same_content`), plus `status` producing the `Skill × Agent` `SkillMatrix` (`CellState`).

**Acceptance criteria:**
- [x] `doctor` accurately classifies `MissingDevSource`, `UnmountedDevSource`, `WrongHubMount`, `BrokenSymlink`, `MissingDeclaredLink`, `WrongSymlinkTarget`, `DuplicateCopy` (`same_content` true/false), `NativeHubShadow`, `CopyOutOfSync`, `UntrackedLocalSkill`, and `MissingSkillMd`
- [x] Existing valid relative hub symlinks (Orca/`npx skills` style) and `allow_local_override` / `allow_local_only` entries produce zero false-positive errors
- [x] `status` returns a deterministic sorted `SkillMatrix` serializable to JSON

**Verification:**
- [x] Tests pass: `cargo test -p skillloom-ssot-engine doctor && cargo test -p skillloom-ssot-engine status`
- [x] Build succeeds: `cargo check -p skillloom-ssot-engine`
- [x] Manual check: Confirm `doctor` and `status` perform zero filesystem writes

**Dependencies:** Task 4

**Files likely touched:**
- `crates/ssot-engine/src/doctor.rs`
- `crates/ssot-engine/src/status.rs`

**Estimated scope:** Small (2 files)

---

## Task 6: Sync engine, `promote`, and `SsotEngine` facade (`sync.rs`, `lib.rs`)

**Description:** Implement pure dry-run `plan_sync`, transactional `apply_sync` (supporting both `SyncMode::Symlink` with absolute new links and `SyncMode::Copy` hash-synced mirror), transactional `promote` (`Hub` or `Dev`), and wire the full `SsotEngine` public API in `lib.rs`.

**Acceptance criteria:**
- [x] `plan_sync` computes exact planned operations without touching the filesystem
- [x] `apply_sync` mounts `dev_sources`, creates/updates symlinks or copies for `DedicatedDir` agents, optionally replaces duplicate copies (`replace_copies`) and cleans `NativeHub` shadows (`clean_shadows`) with full backups, and leaves unmanaged valid hub links untouched
- [x] `promote` moves a local-only skill into Hub or Dev + Hub mount, updates `manifest.toml`, and is 100% reversible via `undo`

**Verification:**
- [x] Tests pass: `cargo test -p skillloom-ssot-engine sync`
- [x] Build succeeds: `cargo check -p skillloom-ssot-engine`
- [x] Manual check: Confirm zero `unwrap()`/`expect()` in library source

**Dependencies:** Task 5

**Files likely touched:**
- `crates/ssot-engine/src/sync.rs`
- `crates/ssot-engine/src/lib.rs`

**Estimated scope:** Small (2 files)

---

## Task 7: End-to-end integration tests & full workspace quality gate

**Description:** Add comprehensive integration tests in `crates/ssot-engine/tests/engine_integration.rs` exercising realistic multi-agent scenarios: duplicate convergence → `doctor` 0 errors → `undo` byte-for-byte restore, `SyncMode::Copy` drift repair, `promote` + `undo`, and JSON serialization round-trips.

**Acceptance criteria:**
- [x] `sync` → `doctor` (0 errors) → `undo` restores exact pre-sync directory hashes and manifest in isolated `TempDir`
- [x] `cargo test --workspace -- --nocapture` exits 0
- [x] `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --check` exit 0

**Verification:**
- [x] Tests pass: `cargo test --workspace -- --nocapture`
- [x] Lint & format pass: `cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --check`
- [x] Manual check: Review `git status` to ensure no stray temp artifacts

**Dependencies:** Task 6

**Files likely touched:**
- `crates/ssot-engine/tests/engine_integration.rs`

**Estimated scope:** Small (1 file)

---

## Checkpoint: Complete (After Task 7)
- [x] All 5 Success Criteria in `SPEC-ssot-engine.md` verified
- [x] Ready for human review before moving to `package-lifecycle` & `auto-absorb`
