# Spec: ssot-engine

> Module id: `ssot-engine` (see [CAPABILITY-MAP.md](./CAPABILITY-MAP.md))
> Depends on: `agent-registry` ([SPEC-agent-registry.md](./SPEC-agent-registry.md))

## Assumptions

1. **Manifest location**: Declarative SSOT manifest lives at `<config_dir>/manifest.toml` (default `~/.config/skillloom/manifest.toml`), matching the approved XDG convention from `agent-registry`.
2. **Backups & transaction journal location**: Stored under `<config_dir>/backups/` and `<config_dir>/journal/` by default so all skillloom state stays self-contained and easy to inspect/prune.
3. **Non-destructive by default**: `ssot-engine` NEVER permanently deletes a real directory during `sync`, `promote`, or conflict cleanup — every displaced directory is moved into a transaction backup directory and recorded in the journal so `undo` can restore it verbatim.
4. **Respect unmanaged hub symlinks**: Symlinks created by external tools (such as Orca or `npx skills`) inside `DedicatedDir` agents that already resolve to a valid skill in `~/.agents/skills/` are preserved and recognized as healthy `Linked` cells — `sync` is additive unless an explicit detach/uninstall operation is invoked by `package-lifecycle`.
5. **Cross-platform symlink safety**: On Unix (macOS/Linux), uses `std::os::unix::fs::symlink`. On Windows, prefers directory junctions/symlinks and falls back cleanly when `SyncMode::Copy` is configured on an agent.
6. **Zero network I/O**: `ssot-engine` operates purely on local filesystems; downloading/updating remote sources belongs strictly to `package-lifecycle`.

---

## Objective

Implement the core **Single Source of Truth (SSOT) engine** (`crates/ssot-engine`) that manages:

1. **Declarative Manifest** (`manifest.toml`): tracks self-developed skills (`dev_sources`), per-agent enabled skills, intentional local-only skills (`allow_local_only`), and intentional local overrides (`allow_local_override`).
2. **Dual-Source Unified Hub**: mounts `dev_sources` (`~/dev/skills/<name>`) into the unified hub (`~/.agents/skills/<name>`) via symlinks alongside third-party hub skills, making `~/.agents/skills` the single export surface.
3. **Deterministic Tree Hashing & File-Level Diff**: computes reproducible SHA-256 content hashes of skill directories (ignoring `.git`, `.DS_Store`, `__pycache__`) and produces structured file-level + unified text diffs between any two skill copies.
4. **Transactional Sync & Rollback (`undo`)**: supports `plan_sync` (pure dry-run) and `apply_sync` (executes inside a recorded `Transaction` with automatic backup before replacing any real directory), plus LIFO `undo` rollback.
5. **Health Diagnostics (`doctor`) & Distribution Matrix (`status`)**: detects broken symlinks, missing declared links, duplicate real directories (with `same_content` hash check), native-hub shadowing copies/links, copy-mode drift, and untracked local skills.
6. **Skill Promotion (`promote`)**: moves a local-only skill from an agent directory into the unified hub (or into a `dev_root` + hub mount), updating symlinks and manifest transactionally.

---

## Tech Stack

- **Language**: Rust (Edition 2024, MSRV `1.85+`)
- **Crate**: `crates/ssot-engine` (`skillloom-ssot-engine`)
- **Workspace Dependencies**:
  - `skillloom-agent-registry` (path dep)
  - `serde` (`derive`), `serde_json`, `toml`, `thiserror` (existing workspace deps)
  - **New crates to add (see Boundaries — Ask First)**:
    - `sha2` — deterministic SHA-256 content hashing
    - `walkdir` — clean recursive directory traversal for hashing/copying/diffing
    - `similar` — pure-Rust unified text diff generation for `DirDiff`
    - `chrono` (with `clock`, `std`, `serde`, default-features = false) — ISO-8601 timestamps for transaction IDs & journal entries

---

## Commands

```bash
# Build & type-check
cargo check -p skillloom-ssot-engine

# Run all unit & integration tests
cargo test -p skillloom-ssot-engine -- --nocapture

# Lint (zero warnings, no unwrap/expect in library code)
cargo clippy -p skillloom-ssot-engine --all-targets -- -D warnings

# Format check
cargo fmt --check
```

---

## Project Structure

```text
/Users/wym/dev/skillloom/
├── SPEC-ssot-engine.md
└── crates/
    └── ssot-engine/
        ├── Cargo.toml
        ├── src/
        │   ├── lib.rs          # SsotEngine facade & public re-exports
        │   ├── error.rs        # EngineError (thiserror)
        │   ├── skill.rs        # SkillName validation, SKILL.md frontmatter parser, SkillInfo
        │   ├── manifest.rs     # Manifest schema, atomic load/save, TargetPolicy
        │   ├── hash.rs         # Deterministic directory tree SHA-256 hashing
        │   ├── diff.rs         # DirDiff & FileDiff (unified hunks + binary metadata)
        │   ├── journal.rs      # Transaction journal, backups, LIFO undo, prune
        │   ├── doctor.rs       # Full read-only audit -> DoctorReport
        │   ├── status.rs       # Skill × Agent distribution matrix -> SkillMatrix
        │   └── sync.rs         # plan_sync, apply_sync (symlink + copy modes), promote
        └── tests/
            └── engine_integration.rs
```

---

## Public Interface Contract (Boundary)

Downstream crates (`package-lifecycle`, `auto-absorb`, `cli`, `desktop-app`) consume `SsotEngine` and its serializable data types:

```rust
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct SkillName(String); // non-empty, no path separators, no leading '.', no ".."

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub version: u32, // currently 1
    pub dev_roots: Vec<PathBuf>,
    pub dev_sources: BTreeMap<SkillName, PathBuf>,
    pub targets: BTreeMap<AgentId, TargetPolicy>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetPolicy {
    pub skills: BTreeSet<SkillName>,
    pub allow_local_only: BTreeSet<SkillName>,
    pub allow_local_override: BTreeSet<SkillName>,
    pub sync_mode_override: Option<SyncMode>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DiagnosticKind {
    MissingDevSource { skill: SkillName, expected: PathBuf },
    UnmountedDevSource { skill: SkillName, source: PathBuf },
    WrongHubMount { skill: SkillName, actual: PathBuf, expected: PathBuf },
    BrokenSymlink { agent: Option<AgentId>, skill: SkillName, path: PathBuf, target: PathBuf },
    MissingDeclaredLink { agent: AgentId, skill: SkillName, path: PathBuf },
    WrongSymlinkTarget { agent: AgentId, skill: SkillName, path: PathBuf, actual: PathBuf, expected: PathBuf },
    DuplicateCopy { agent: AgentId, skill: SkillName, path: PathBuf, same_content: bool },
    NativeHubShadow { agent: AgentId, skill: SkillName, path: PathBuf, is_symlink: bool, same_content: bool },
    CopyOutOfSync { agent: AgentId, skill: SkillName, path: PathBuf },
    UntrackedLocalSkill { agent: AgentId, skill: SkillName, path: PathBuf },
    MissingSkillMd { skill: SkillName, path: PathBuf },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirDiff {
    pub left_hash: String,
    pub right_hash: String,
    pub identical: bool,
    pub files: Vec<FileDiff>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CellState {
    Native,
    Linked,
    Copied,
    OutOfSync,
    Shadow,
    DuplicateCopy,
    LocalOverride,
    Broken,
    Absent,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SyncOptions {
    pub replace_copies: bool,
    pub clean_shadows: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromoteDestination {
    Hub,
    Dev { dev_root: PathBuf },
}
```

### Core `SsotEngine` Methods

```rust
impl SsotEngine {
    pub fn new(registry: AgentRegistry) -> Result<Self, EngineError>;
    pub fn load_manifest(&self) -> Result<Manifest, EngineError>;
    pub fn save_manifest(&self, manifest: &Manifest) -> Result<(), EngineError>;

    /// Read-only diagnostics across hub, dev sources, and all detected/configured agents.
    pub fn doctor(&self) -> Result<DoctorReport, EngineError>;

    /// Build the Skill × Agent status matrix for CLI table and Desktop UI.
    pub fn status(&self) -> Result<SkillMatrix, EngineError>;

    /// Compute deterministic SHA-256 content hash of a skill directory.
    pub fn hash_dir(dir: &Path) -> Result<String, EngineError>;

    /// Produce a file-level + unified text diff between two skill directories.
    pub fn diff_dirs(left: &Path, right: &Path) -> Result<DirDiff, EngineError>;

    /// Pure dry-run preview of sync operations.
    pub fn plan_sync(&self, opts: SyncOptions) -> Result<SyncPlan, EngineError>;

    /// Execute sync inside a recorded transaction (returns transaction id for undo).
    pub fn apply_sync(&self, opts: SyncOptions) -> Result<SyncResult, EngineError>;

    /// Promote an agent's local-only real directory to Hub or Dev + Hub mount.
    pub fn promote(
        &self,
        agent: &AgentId,
        skill: &SkillName,
        dest: PromoteDestination,
    ) -> Result<TransactionRecord, EngineError>;

    /// Roll back a recorded transaction (or latest transaction) in reverse order.
    pub fn list_transactions(&self) -> Result<Vec<TransactionSummary>, EngineError>;
    pub fn undo(&self, tx_id: Option<&str>) -> Result<UndoResult, EngineError>;
    pub fn prune_backups(&self, keep_last: usize) -> Result<usize, EngineError>;
}
```

---

## Code Style

- Inherit workspace lints (`clippy::all = "deny"`, `unwrap_used = "deny"`, `expect_used = "deny"`).
- All filesystem mutations go through `journal::TransactionBuilder` so rollback semantics are centralized, never scattered across callers.
- Atomic file writes (manifest & journal files) write to `<file>.tmp.<pid>` in the same directory and `fs::rename` into place.
- Example pattern:

```rust
pub fn atomic_write(path: &Path, content: &[u8]) -> Result<(), EngineError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|source| EngineError::io(parent, source))?;
    }
    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    std::fs::write(&tmp, content).map_err(|source| EngineError::io(&tmp, source))?;
    std::fs::rename(&tmp, path).map_err(|source| EngineError::io(path, source))?;
    Ok(())
}
```

---

## Testing Strategy

- **Framework**: Rust `#[cfg(test)]` unit tests + `tests/engine_integration.rs`, all running inside isolated `tempfile::TempDir` with `MockEnv` (zero reads/writes to real `$HOME`).
- **Key Test Scenarios**:
  1. **SkillName & Frontmatter**: rejects `../evil`, `a/b`, `.hidden`; parses valid YAML frontmatter and degrades gracefully on missing/malformed frontmatter.
  2. **Deterministic Hashing**: identical directory trees produce identical SHA-256 regardless of `.DS_Store`/`.git` noise; single-byte change alters hash.
  3. **Diff Engine**: detects added, removed, modified UTF-8 files (with unified hunks) and binary files without panicking on non-UTF-8 bytes.
  4. **Doctor & Status**: accurately reports every `DiagnosticKind` (broken symlink, duplicate copy with `same_content = true/false`, native-hub shadow, copy out of sync, untracked local skill, intentional `allow_local_override`).
  5. **Transactional Sync & Undo (Real Rollback Test)**:
     - Sync mounts `dev_sources` to hub, links `DedicatedDir` agents, backs up and replaces duplicate copies, backs up and cleans `NativeHub` shadows, and syncs `SyncMode::Copy` agents.
     - Calling `undo(None)` restores the exact pre-sync filesystem state (original real directories restored, created symlinks removed, previous manifest restored) verified by directory hash!
  6. **Promote & Undo**: promotes a local-only skill from `codex` (native) and `workbuddy` (dedicated) to `Hub` and `Dev`, updates manifest, and verifies `undo` cleanly reverses the promotion.
  7. **Preserving Unmanaged Links**: verifies Orca-style symlinks pointing to `~/.agents/skills/<name>` survive `sync` untouched.

---

## Boundaries

- **Always**:
  - Back up any displaced real directory into the transaction backup folder before replacing/removing it.
  - Ensure `plan_sync` performs zero filesystem mutations.
  - Run `cargo test`, `cargo clippy --all-targets -- -D warnings`, and `cargo fmt --check` before completing any task.
- **Ask first**:
  - Adding the 4 new workspace crates (`sha2`, `walkdir`, `similar`, `chrono`) listed under Tech Stack.
  - Changing the manifest TOML schema version or journal JSON format once stabilized.
- **Never**:
  - Call `std::fs::remove_dir_all` on an un-backed-up user skill directory.
  - Touch dotfiles or entries matched by `AgentRegistry::is_ignored`.
  - Perform network I/O inside `ssot-engine`.

---

## Success Criteria

1. `cargo test --workspace` passes all unit and integration tests for both `agent-registry` and `ssot-engine` with 0 failures.
2. `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --check` pass with 0 warnings.
3. End-to-end `sync` → `doctor` (0 errors) → `undo` restores exact byte-for-byte pre-sync state in a real temporary directory test.
4. `diff_dirs` produces accurate structured diffs for both text (`SKILL.md`, scripts) and binary files.
5. `SyncMode::Copy` agents detect drift (`CopyOutOfSync`) and converge cleanly on `apply_sync`.

---

## Resolved Decisions (Approved)

1. **Workspace dependencies**: Approved adding `sha2`, `walkdir`, `similar`, and `chrono` (with `clock`, `std`, `serde`, `default-features = false`).
2. **Symlink path style**: Newly created symlinks use absolute paths pointing to `<hub_dir>/<skill>`; existing valid relative symlinks that already resolve to `<hub_dir>/<skill>` are treated as healthy and left untouched.
3. **Cross-device backup fallback**: Moving a directory into backups transparently falls back from `fs::rename` to recursive copy + remove when crossing filesystem boundaries (`EXDEV`).
