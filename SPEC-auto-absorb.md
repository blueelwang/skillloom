# Spec: auto-absorb

> Module id: `auto-absorb` (see [CAPABILITY-MAP.md](./CAPABILITY-MAP.md))
> Depends on: `ssot-engine` ([SPEC-ssot-engine.md](./SPEC-ssot-engine.md)), `agent-registry` ([SPEC-agent-registry.md](./SPEC-agent-registry.md))

## Assumptions

1. **Default mode is Safe Mode (Notify & Confirm)**: Per approved product decision, when an agent installs a new skill directly into its own `skills/` directory, `auto-absorb` enqueues a pending intake item and emits an event for CLI/Desktop OS notification — it does NOT silently move files unless the user explicitly enables `AbsorbPolicy::Auto` (and even in `Auto` mode, `DriftConflict` ALWAYS pauses for user resolution and NEVER silently overwrites Hub).
2. **Write-stability debounce**: Agent installers/extractors often write files incrementally over hundreds of milliseconds. The watcher waits until filesystem activity inside a candidate skill directory has been quiet for `debounce_ms` (default `1500ms`) AND `SKILL.md` is present before classifying it.
3. **Self-echo suppression**: When `skillloom` itself writes symlinks or copies during `sync` / `absorb` / `undo`, those filesystem events must NOT re-trigger intake; the engine ignores symlinks, ignores entries matching `AgentRegistry::is_ignored`, ignores `allow_local_only` / `allow_local_override`, and suppresses active paths during in-flight resolutions.
4. **Persistent pending queue**: Pending intake proposals are persisted atomically to `<config_dir>/pending-absorb.json` so CLI (`skillloom absorb list/apply`), background `skillloom watch`, and the Tauri Desktop App share the exact same queue across restarts.
5. **100% reversible**: Every absorb resolution (`AbsorbToHub`, `DeduplicateToLink`, `OverwriteHubWithIncoming`, `KeepHubAndLink`) runs inside `JournalStore` so `SsotEngine::undo` can cleanly restore the original state.

---

## Objective

Implement the **Auto-Absorb Guardian** (`crates/auto-absorb`) — `skillloom`'s signature capability that prevents multi-copy sprawl when users install skills directly inside any agent (Claude Code, Codex, Qoder, CodeBuddy, WorkBuddy, Cursor, Kiro, Pi, etc.):

1. **On-Demand Scanner (`scan_candidates`)**:
   - Scans all active agents' `skills/` directories for unmanaged real directories containing `SKILL.md` (excluding `is_ignored`, `allow_local_only`, `allow_local_override`, and valid `SyncMode::Copy` targets).
   - Classifies every candidate into one of **3 states** (`IntakeClassification`):
     - `NewSkill`: skill does not exist in Hub yet.
     - `IdenticalDuplicate`: skill already exists in Hub and `hash_dir(incoming) == hash_dir(hub)`.
     - `DriftConflict { diff: DirDiff }`: skill already exists in Hub and content differs — attaches full file-level `DirDiff` for CLI / Desktop App UI!
2. **Persistent Pending Queue (`PendingQueue`)**:
   - Upserts discovered candidates into `<config_dir>/pending-absorb.json`, automatically pruning stale entries whose directory no longer exists or has already been converted into a symlink.
3. **Resolution Engine (`resolve_candidate`)**:
   - Supports 5 explicit user decisions (`AbsorbDecision`):
     - `AbsorbNew { also_link_agents: Vec<AgentId> }` — moves incoming dir into Hub, restores symlink in source `DedicatedDir` agent (or leaves clean in `NativeHub` agent), optionally links additional agents, updates `manifest.toml`.
     - `Deduplicate` — backs up identical copy and replaces with Hub symlink (or removes shadow in `NativeHub` agent).
     - `OverwriteHub` — backs up existing Hub copy, moves incoming into Hub, replaces source with symlink (or removes shadow in `NativeHub`).
     - `KeepHub` — backs up incoming drifted copy and links/cleans source back to Hub.
     - `KeepLocalOnly` / `MarkLocalOverride` — records skill in `manifest.toml`'s `allow_local_only` or `allow_local_override` and dismisses from queue permanently.
   - All mutating resolutions execute inside `JournalStore` transactions (reversible via `undo`).
4. **Cross-Platform Filesystem Watcher (`AbsorbWatcher`)**:
   - Uses `notify` (macOS FSEvents, Linux inotify, Windows ReadDirectoryChanges) watching all installed agents' `skills_dir`s.
   - Applies per-`(agent, skill)` write-stability debounce timer (`debounce_ms`, default `1500ms`).
   - Emits structured `WatchEvent` (`CandidateDetected`, `AutoAbsorbed`, `CandidateCleared`, `WatchError`) over a channel (`std::sync::mpsc::Receiver<WatchEvent>`) consumable directly by both `cli` (`skillloom watch`) and `desktop-app` (Tauri background task + OS notifications).
   - Supports two policies (`AbsorbPolicy`):
     - `SafeNotify` (default): enqueues all 3 classes into `PendingQueue` and emits `CandidateDetected`.
     - `AutoSafe`: automatically resolves `NewSkill` (absorb to Hub + relink source) and `IdenticalDuplicate` (deduplicate), emitting `AutoAbsorbed`; ALWAYS holds `DriftConflict` in `PendingQueue` and emits `CandidateDetected` for human diff review.

---

## Tech Stack

- **Language**: Rust (Edition 2024, MSRV `1.85+`)
- **Crate**: `crates/auto-absorb` (`skillloom-auto-absorb`)
- **Workspace Dependencies**:
  - `skillloom-agent-registry`, `skillloom-ssot-engine` (path deps)
  - `chrono`, `serde`, `serde_json`, `thiserror`, `toml` (existing workspace deps)
  - **New crate to add (see Boundaries — Ask First)**:
    - `notify = "8"` — standard cross-platform OS filesystem event watcher (FSEvents on macOS, inotify on Linux, ReadDirectoryChanges on Windows)

---

## Commands

```bash
# Build & type-check
cargo check -p skillloom-auto-absorb

# Run all unit & integration tests (including real OS file-watcher debounce test)
cargo test -p skillloom-auto-absorb -- --nocapture

# Lint (zero warnings, no unwrap/expect)
cargo clippy --workspace --all-targets -- -D warnings

# Format check
cargo fmt --check
```

---

## Project Structure

```text
/Users/wym/dev/skillloom/
├── SPEC-auto-absorb.md
└── crates/
    └── auto-absorb/
        ├── Cargo.toml
        ├── src/
        │   ├── lib.rs         # AbsorbService facade & public exports
        │   ├── error.rs       # AbsorbError (thiserror)
        │   ├── model.rs       # IntakeCandidate, IntakeClassification, AbsorbDecision, AbsorbPolicy, WatchEvent
        │   ├── scanner.rs     # scan_candidates & 3-way classification (New / Identical / DriftConflict)
        │   ├── queue.rs       # PendingQueue atomic JSON persistence & stale pruning
        │   ├── resolver.rs    # Transactional resolution engine for all 5 AbsorbDecision variants
        │   └── watcher.rs     # notify-based OS watcher + per-candidate write-stability debounce loop
        └── tests/
            └── absorb_integration.rs
```

---

## Public Interface Contract (Boundary)

```rust
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AbsorbPolicy {
    /// Default: detect & enqueue all candidates for user confirmation.
    #[default]
    SafeNotify,
    /// Auto-absorb NewSkill & IdenticalDuplicate; ALWAYS pause on DriftConflict.
    AutoSafe,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum IntakeClassification {
    NewSkill,
    IdenticalDuplicate,
    DriftConflict { diff: DirDiff },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntakeCandidate {
    pub id: String, // deterministic key: "<agent_id>/<skill_name>"
    pub agent: AgentId,
    pub skill: SkillName,
    pub incoming_path: PathBuf,
    pub incoming_hash: String,
    pub metadata: SkillMetadata,
    pub classification: IntakeClassification,
    pub detected_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum AbsorbDecision {
    AbsorbNew { also_link_agents: Vec<AgentId> },
    Deduplicate,
    OverwriteHub,
    KeepHub,
    KeepLocalOnly,
    MarkLocalOverride,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum WatchEvent {
    CandidateDetected { candidate: IntakeCandidate },
    AutoAbsorbed { candidate: IntakeCandidate, tx_id: Option<String> },
    CandidateCleared { id: String },
    WatchError { message: String },
}
```

### Core `AbsorbService` Methods

```rust
impl AbsorbService {
    pub fn new(engine: SsotEngine) -> Self;

    /// Scan all active agents on demand, refresh pending queue, and return all current candidates.
    pub fn scan_and_refresh(&self) -> Result<Vec<IntakeCandidate>, AbsorbError>;

    /// Load current persisted pending queue (pruning entries that disappeared on disk).
    pub fn list_pending(&self) -> Result<Vec<IntakeCandidate>, AbsorbError>;

    /// Apply a user decision to a pending candidate transactionally (reversible via `engine.undo`).
    pub fn resolve(
        &self,
        candidate_id: &str,
        decision: AbsorbDecision,
    ) -> Result<ResolveResult, AbsorbError>;

    /// Start background OS filesystem watcher with debounce; returns handle + event receiver.
    pub fn start_watcher(&self, config: WatchConfig) -> Result<(WatchHandle, Receiver<WatchEvent>), AbsorbError>;
}
```

---

## Code Style

- Inherit workspace lints (`clippy::all = "deny"`, `unwrap_used = "deny"`, `expect_used = "deny"`).
- `WatchHandle` cleanly shuts down the background debounce thread on `Drop` or explicit `.stop()` — zero leaked threads in tests or Tauri shutdown.
- Keep `debounce_ms` configurable (`WatchConfig { policy, debounce: Duration }`) so production defaults to `1500ms` while automated watcher tests can use `100ms` for fast, non-flaky execution.

---

## Testing Strategy

- **Framework**: Unit tests + integration tests in `crates/auto-absorb/tests/absorb_integration.rs` using `tempfile::TempDir` and `MockEnv`.
- **Key Test Scenarios**:
  1. **3-way classification**:
     - Brand-new skill dropped into `~/.claude/skills/foo` -> `NewSkill`.
     - Exact same skill dropped into `~/.codex/skills/bar` -> `IdenticalDuplicate`.
     - Modified skill dropped into `~/.codebuddy/skills/baz` -> `DriftConflict` with non-empty `DirDiff` unified hunks!
     - Ignored entries (`.system`, `.DS_Store`, `*.json`), symlinks, `allow_local_only`, `allow_local_override`, and directories without `SKILL.md` are skipped cleanly.
  2. **All 6 `AbsorbDecision` resolutions + `undo`**:
     - `AbsorbNew { also_link_agents }` moves to Hub, links source + extra agents, updates `manifest.toml`, and `undo` restores original state!
     - `Deduplicate`, `OverwriteHub`, `KeepHub` each back up replaced directories and revert cleanly on `undo`.
     - `KeepLocalOnly` and `MarkLocalOverride` update `manifest.toml` so subsequent `scan_and_refresh` returns empty!
  3. **Live OS File Watcher + Debounce**:
     - `SafeNotify` mode: create new skill dir inside temp `~/.claude/skills/`, write `SKILL.md`, receive `WatchEvent::CandidateDetected` after debounce, verify `list_pending()` contains it.
     - `AutoSafe` mode:
       - Dropping a `NewSkill` emits `WatchEvent::AutoAbsorbed` and automatically moves it into Hub + symlinks back!
       - Dropping a `DriftConflict` does NOT auto-overwrite Hub; emits `WatchEvent::CandidateDetected` and preserves Hub untouched!
     - Clean shutdown via `WatchHandle::stop()`.

---

## Boundaries

- **Always**:
  - Wait for write stability (`debounce`) and `SKILL.md` presence before classifying a watched directory.
  - Run all mutating resolutions inside `JournalStore` transactions so `undo` always works.
  - Pause for human decision on `DriftConflict` even when `AbsorbPolicy::AutoSafe` is enabled.
- **Ask first**:
  - Adding `notify = "8"` to workspace dependencies.
- **Never**:
  - Silently overwrite an existing Hub skill whose content differs from the incoming copy.
  - Absorb dotfiles, `is_ignored` entries, or directories missing `SKILL.md`.

---

## Success Criteria

1. `cargo test --workspace` passes all tests across all 4 crates (`agent-registry`, `ssot-engine`, `package-lifecycle`, `auto-absorb`) with 0 failures.
2. `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --check` pass with 0 warnings.
3. Live macOS FSEvents watcher integration test verifies both `SafeNotify` and `AutoSafe` (auto-absorb on new skill, pause on drift conflict) without flakiness.
4. Every mutating `AbsorbDecision` is verified reversible via `SsotEngine::undo`.

---

## Resolved Decisions (Approved)

1. **Workspace dependency**: Approved adding `notify = "8"` for native cross-platform filesystem watching (FSEvents on macOS, inotify on Linux, ReadDirectoryChanges on Windows).
2. **Default debounce duration**: `1500ms` of write quietness inside a newly created skill folder before classifying and emitting intake notifications / auto-absorbing.
3. **`NativeHub` absorption behavior**: When absorbing a skill from a `NativeHub` agent (`codex`, `qoder`, `pi`, `deepseek-harness`) into `~/.agents/skills/<name>`, no redundant symlink is created back in the agent's own folder since it natively scans Hub.
