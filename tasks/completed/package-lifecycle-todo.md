# Tasks: package-lifecycle

> Plan: [tasks/plan.md](./plan.md) | Spec: [SPEC-package-lifecycle.md](../SPEC-package-lifecycle.md)

## Task 1: Workspace `zip` dep, crate scaffold, `error.rs` & `lockfile.rs`

**Description:** Add approved `zip` dependency (`default-features = false, features = ["deflate"]`) and `crates/package-lifecycle` to workspace `Cargo.toml`; implement `LifecycleError` and `Lockfile` (`~/.config/skillloom/lock.toml`) with atomic persistence.

**Acceptance criteria:**
- [x] Missing `lock.toml` loads cleanly as default `Lockfile { version: 1, skills: BTreeMap::new() }`
- [x] `save_lockfile` writes atomically and round-trips `LockedSkill` metadata (`source`, `commit_sha`, `content_hash`, timestamps) cleanly
- [x] Crate compiles cleanly under workspace strict Clippy lints

**Verification:**
- [x] Tests pass: `cargo test -p skillloom-package-lifecycle lockfile`
- [x] Build succeeds: `cargo check -p skillloom-package-lifecycle`

**Dependencies:** None

**Files likely touched:**
- `Cargo.toml`
- `crates/package-lifecycle/Cargo.toml`
- `crates/package-lifecycle/src/error.rs`
- `crates/package-lifecycle/src/lockfile.rs`
- `crates/package-lifecycle/src/lib.rs`

**Estimated scope:** Medium (5 files)

---

## Task 2: Source parser (`source.rs`) & safe archive extractor (`archive.rs`)

**Description:** Implement `parse_source` supporting local directories, `.skill`/`.zip` files, Git URLs (`https://`, `http://`, `ssh://`, `git@`, `file://`), and `skills.sh` shorthand (`owner/repo`, `owner/repo@skill`), plus multi-skill directory discovery (`discover_skills`) and Zip Slip-safe extraction.

**Acceptance criteria:**
- [x] `parse_source` accurately classifies local dirs, archives, Git URLs, and `owner/repo[@skill]` shorthands
- [x] `extract_archive` unpacks valid `.zip`/`.skill` archives and rejects `../escape` entries with `LifecycleError::UnsafeArchivePath`
- [x] `discover_skills` finds both single root `SKILL.md` skills and nested multi-skill monorepo layouts (e.g. `skills/<name>/SKILL.md`)

**Verification:**
- [x] Tests pass: `cargo test -p skillloom-package-lifecycle source && cargo test -p skillloom-package-lifecycle archive`
- [x] Build succeeds: `cargo check -p skillloom-package-lifecycle`

**Dependencies:** Task 1

**Files likely touched:**
- `crates/package-lifecycle/src/source.rs`
- `crates/package-lifecycle/src/archive.rs`

**Estimated scope:** Small (2 files)

---

## Checkpoint: Foundation (After Tasks 1-2)
- [x] `lockfile`, `source`, and `archive` unit tests pass
- [x] `cargo clippy --workspace --all-targets -- -D warnings` passes cleanly

---

## Task 3: Config side-effect auditor (`side_effects.rs`)

**Description:** Implement read-only scanning of every active agent's `config_refs` (e.g., `AGENTS.md`, `CLAUDE.md`, `settings.json`) to detect `MarkerBlock` (`<!-- BEGIN <skill> -->`), `HookCommand` (JSON hook command referencing `<skill>`), and `PathReference` hits with exact line numbers.

**Acceptance criteria:**
- [x] Detects `<!-- BEGIN git-workflow -->` as `ConfigRefKind::MarkerBlock`
- [x] Detects hook command entries inside `settings.json` referencing `<skill>` as `ConfigRefKind::HookCommand`
- [x] Detects hardcoded `/skills/<skill>/` references as `ConfigRefKind::PathReference` without mutating any file

**Verification:**
- [x] Tests pass: `cargo test -p skillloom-package-lifecycle side_effects`
- [x] Build succeeds: `cargo check -p skillloom-package-lifecycle`

**Dependencies:** Task 1

**Files likely touched:**
- `crates/package-lifecycle/src/side_effects.rs`

**Estimated scope:** Small (1 file)

---

## Task 4: Ref-counted `inspect_references`, `detach`, and `uninstall` (`uninstall.rs`)

**Description:** Implement live reference counting (manifest + actual symlinks + native hub agents + side-effect config hits), single-agent `detach`, and transactional ref-counted `uninstall` that backs up Hub copies and never deletes `dev_sources` source directories.

**Acceptance criteria:**
- [x] `detach` removes only the specified `DedicatedDir` agents' symlinks/copies and updates `manifest.toml`, leaving Hub and other agents untouched
- [x] `uninstall` with `detach_all = false` returns `LifecycleError::SkillStillReferenced` when any `DedicatedDir` agent still links the skill
- [x] `uninstall` with `detach_all = true` detaches all links, backs up Hub copy (reversible via `undo`), removes `lock.toml` entry, and returns `config_refs` warnings
- [x] Uninstalling a `dev_source` unmounts Hub symlink and updates `manifest.toml` without touching the developer's source directory

**Verification:**
- [x] Tests pass: `cargo test -p skillloom-package-lifecycle uninstall`
- [x] Build succeeds: `cargo check -p skillloom-package-lifecycle`

**Dependencies:** Tasks 1, 3

**Files likely touched:**
- `crates/package-lifecycle/src/uninstall.rs`

**Estimated scope:** Small (1 file)

---

## Checkpoint: Uninstall & Audit (After Tasks 3-4)
- [x] `side_effects` and `uninstall` unit tests pass
- [x] `cargo clippy --workspace --all-targets -- -D warnings` passes cleanly

---

## Task 5: Multi-source installer, `check_updates`, `update` & `PackageManager` facade (`installer.rs`, `lib.rs`)

**Description:** Implement staging-first `install` (local copy, local `--link-dev`, archive, Git/private repo, `skills.sh`), `git ls-remote` based `check_updates`, transactional `update`, and wire the full `PackageManager` facade in `lib.rs`.

**Acceptance criteria:**
- [x] Installing into Hub writes provenance into `lock.toml` and optionally enables & syncs requested `target_agents`
- [x] Overwriting an existing Hub skill is rejected unless `force = true`; with `force = true`, backs up previous version inside a transaction so `undo` restores it
- [x] `check_updates` detects `UpToDate` vs `UpdateAvailable` via `git ls-remote`, and `update` transactionally upgrades Hub copy and `lock.toml`

**Verification:**
- [x] Tests pass: `cargo test -p skillloom-package-lifecycle`
- [x] Build succeeds: `cargo check -p skillloom-package-lifecycle`

**Dependencies:** Tasks 2, 4

**Files likely touched:**
- `crates/package-lifecycle/src/installer.rs`
- `crates/package-lifecycle/src/lib.rs`

**Estimated scope:** Small (2 files)

---

## Task 6: Offline integration tests & full workspace quality gate

**Description:** Add comprehensive offline end-to-end integration tests in `crates/package-lifecycle/tests/lifecycle_integration.rs` using local `git init` repositories (including monorepo multi-skill & v1→v2 updates) and programmatic `.skill` zip archives, then run full workspace `test`, `clippy`, and `fmt`.

**Acceptance criteria:**
- [x] Offline Git install → commit v2 → `check_updates` → `update` → `undo` passes end-to-end
- [x] Safe ref-counted `uninstall` + `detach` + `dev_sources` protection + side-effect audit pass end-to-end
- [x] `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo fmt --check` exit 0

**Verification:**
- [x] Tests pass: `cargo test --workspace -- --nocapture`
- [x] Lint & format pass: `cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --check`

**Dependencies:** Task 5

**Files likely touched:**
- `crates/package-lifecycle/tests/lifecycle_integration.rs`

**Estimated scope:** Small (1 file)

---

## Checkpoint: Complete (After Task 6)
- [x] All 5 Success Criteria in `SPEC-package-lifecycle.md` verified
- [x] Ready for human review before moving to `SPEC-auto-absorb.md`
