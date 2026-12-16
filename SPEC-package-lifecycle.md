# Spec: package-lifecycle

> Module id: `package-lifecycle` (see [CAPABILITY-MAP.md](./CAPABILITY-MAP.md))
> Depends on: `ssot-engine` ([SPEC-ssot-engine.md](./SPEC-ssot-engine.md)), `agent-registry` ([SPEC-agent-registry.md](./SPEC-agent-registry.md))

## Assumptions

1. **System `git` binary for Git & `skills.sh` installs**: Cloning arbitrary public/private repos (GitHub, internal GitLab, SSH/HTTPS) delegates to the system `git` binary so existing SSH keys, credential helpers, and corporate proxies work out of the box with zero custom auth plumbing.
2. **Provenance lockfile location**: Stored at `<config_dir>/lock.toml` (default `~/.config/skillloom/lock.toml`), tracking origin URL/path, subdir, ref, commit SHA, content hash, and timestamps for every Hub-managed skill.
3. **Never delete `dev_sources` source code**: Uninstalling a skill mounted from `~/dev/skills/<name>` ONLY detaches agent links and unmounts the symlink from `~/.agents/skills/<name>` (and removes the `dev_sources` entry); the developer's source directory in `~/dev/skills/` is NEVER deleted.
4. **Reversible uninstalls**: Uninstalling a Hub-owned skill moves it into `JournalStore` backup (never bare `rm -rf`) so `SsotEngine::undo` can fully restore an accidental uninstall.
5. **Read-only side-effect audit in v1**: Scanning `AGENTS.md`, `CLAUDE.md`, `settings.json`, etc. reports exact file/line hits (`MarkerBlock`, `HookCommand`, `PathReference`) as structured warnings without silently mutating user config files.
6. **Zero network calls in unit/integration tests**: All Git tests use local `git init` bare/file repositories inside `tempfile::TempDir` so the entire test suite runs offline, fast, and deterministically.

---

## Objective

Implement the complete skill package lifecycle (`crates/package-lifecycle`) on top of `ssot-engine`:

1. **Multi-Source Installer (`install`)**:
   - Install from:
     - **Local directory** (`/path/to/skill`, with option to copy into Hub OR register as a `dev_source` symlink mount)
     - **Local archive** (`.skill` / `.zip` with Zip Slip traversal defense)
     - **Arbitrary Git repository** (HTTPS / SSH / `file://`, optional `--ref <branch|tag|sha>` and `--subdir <path>`, supporting multi-skill monorepos)
     - **`skills.sh` shorthand** (`owner/repo` or `owner/repo@skill-name`, resolved via GitHub repository)
   - Staging-first installation: extract/clone into temp dir, validate `SKILL.md`, check conflict against existing Hub skill (require `force` to overwrite, with automatic backup of previous version), update `lock.toml`, and optionally attach to specified target agents in `manifest.toml` + `sync`.
2. **Update Checker & Updater (`check_updates`, `update`)**:
   - Lightweight remote SHA inspection (`git ls-remote`) for Git / `skills.sh` skills in `lock.toml`.
   - Transactional `update` that backs up the previous Hub copy before swapping in the new version (reversible via `undo`).
3. **Ref-Counted Safe Detach & Uninstall (`inspect_references`, `detach`, `uninstall`)**:
   - `inspect_references`: computes all `DedicatedDir` symlinks (declared + unmanaged), installed `NativeHub`/`HubOnly` consumers, `dev_source` status, and config side-effect hits.
   - `detach`: unbinds a skill from selected `DedicatedDir` agents without touching the Hub copy or other agents.
   - `uninstall`: refuses if other `DedicatedDir` agents still reference the skill unless `detach_all = true` (or `force = true`); detaches links + backs up/removes Hub copy + removes `lock.toml` entry inside a single reversible transaction.
4. **Config Side-Effect Auditor (`audit_side_effects`)**:
   - Scans `AgentSpec.config_refs` (e.g., `~/.claude/settings.json`, `~/.codex/AGENTS.md`, `~/.qoder/AGENTS.md`) for residual `<!-- BEGIN <skill> -->` blocks, hook commands, or hardcoded skill paths referencing a given skill (or any missing/uninstalled skill).

---

## Tech Stack

- **Language**: Rust (Edition 2024, MSRV `1.85+`)
- **Crate**: `crates/package-lifecycle` (`skillloom-package-lifecycle`)
- **Workspace Dependencies**:
  - `skillloom-agent-registry` (path dep)
  - `skillloom-ssot-engine` (path dep)
  - `chrono`, `serde`, `serde_json`, `thiserror`, `toml`, `walkdir` (existing workspace deps)
  - **New crate to add (see Boundaries — Ask First)**:
    - `zip` (with `default-features = false`, `features = ["deflate"]`) — pure-Rust `.skill` / `.zip` extraction with safe path validation

---

## Commands

```bash
# Build & type-check
cargo check -p skillloom-package-lifecycle

# Run all unit & offline integration tests
cargo test -p skillloom-package-lifecycle -- --nocapture

# Lint (zero warnings, no unwrap/expect)
cargo clippy --workspace --all-targets -- -D warnings

# Format check
cargo fmt --check
```

---

## Project Structure

```text
/Users/wym/dev/skillloom/
├── SPEC-package-lifecycle.md
└── crates/
    └── package-lifecycle/
        ├── Cargo.toml
        ├── src/
        │   ├── lib.rs            # PackageManager facade & public exports
        │   ├── error.rs          # LifecycleError (thiserror)
        │   ├── source.rs         # InstallSource parser (local, zip, git, skills.sh) & staging/discovery
        │   ├── lockfile.rs       # Lockfile (~/.config/skillloom/lock.toml) schema & atomic I/O
        │   ├── archive.rs        # Safe .zip/.skill extraction (Zip Slip protection)
        │   ├── side_effects.rs   # Config file scanner (AGENTS.md markers, hooks, hardcoded paths)
        │   ├── installer.rs      # install(), check_updates(), update()
        │   └── uninstall.rs      # inspect_references(), detach(), uninstall()
        └── tests/
            └── lifecycle_integration.rs
```

---

## Public Interface Contract (Boundary)

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum InstallSource {
    LocalDir { path: PathBuf },
    Archive { path: PathBuf },
    Git {
        url: String,
        git_ref: Option<String>,
        subdir: Option<String>,
    },
    SkillsSh {
        owner: String,
        repo: String,
        skill: Option<String>,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallOptions {
    /// Select specific skill name(s) when source contains multiple skills.
    pub select_skills: Vec<SkillName>,
    /// Target DedicatedDir agents to enable & link immediately after install.
    pub target_agents: Vec<AgentId>,
    /// If installing from LocalDir, mount as a `dev_source` symlink instead of copying into Hub.
    pub link_as_dev: bool,
    /// Overwrite an existing Hub skill (previous version is backed up in Transaction).
    pub force: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfigRefKind {
    MarkerBlock,
    HookCommand,
    PathReference,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigRefHit {
    pub agent: AgentId,
    pub file: PathBuf,
    pub line_number: usize,
    pub kind: ConfigRefKind,
    pub excerpt: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillReferences {
    pub skill: SkillName,
    pub exists_in_hub: bool,
    pub is_dev_source: bool,
    pub dedicated_agents: Vec<AgentId>,
    pub native_hub_agents: Vec<AgentId>,
    pub config_refs: Vec<ConfigRefHit>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UninstallOptions {
    /// Automatically detach all DedicatedDir agents before removing from Hub.
    pub detach_all: bool,
    /// Force removal even if references exist (implies detach_all).
    pub force: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum UpdateStatus {
    UpToDate { commit_sha: String },
    UpdateAvailable { current_sha: String, remote_sha: String },
    NotTrackable { reason: String },
    CheckFailed { error: String },
}
```

### Core `PackageManager` Methods

```rust
impl PackageManager {
    pub fn new(engine: SsotEngine) -> Self;

    /// Parse a user-supplied source specifier (local path, .zip/.skill, git URL, or owner/repo[@skill]).
    pub fn parse_source(raw: &str) -> Result<InstallSource, LifecycleError>;

    /// Install one or more skills from `source` into Hub (or as dev_source) and optionally link target agents.
    pub fn install(
        &self,
        source: &InstallSource,
        opts: InstallOptions,
    ) -> Result<InstallResult, LifecycleError>;

    /// Inspect all active agent references and config side-effect hits for a skill.
    pub fn inspect_references(&self, skill: &SkillName) -> Result<SkillReferences, LifecycleError>;

    /// Detach a skill from specific DedicatedDir agents without deleting it from Hub.
    pub fn detach(
        &self,
        skill: &SkillName,
        agents: &[AgentId],
    ) -> Result<DetachResult, LifecycleError>;

    /// Ref-counted safe uninstall (backs up Hub copy inside transaction; never deletes dev_sources).
    pub fn uninstall(
        &self,
        skill: &SkillName,
        opts: UninstallOptions,
    ) -> Result<UninstallResult, LifecycleError>;

    /// Scan all agent config_refs for references to a specific skill.
    pub fn audit_side_effects(&self, skill: &SkillName) -> Result<Vec<ConfigRefHit>, LifecycleError>;

    /// Check remote updates for all (or selected) locked Git/skills.sh skills via `git ls-remote`.
    pub fn check_updates(
        &self,
        skills: Option<&[SkillName]>,
    ) -> Result<Vec<SkillUpdateCheck>, LifecycleError>;

    /// Update a locked Git/skills.sh skill transactionally (reversible via `engine.undo`).
    pub fn update(&self, skill: &SkillName) -> Result<InstallResult, LifecycleError>;
}
```

---

## Code Style

- Inherit workspace lints (`clippy::all = "deny"`, `unwrap_used = "deny"`, `expect_used = "deny"`).
- Invoke `git` via `std::process::Command::new("git")` with explicit args (never shell string interpolation — zero command injection risk) and `GIT_TERMINAL_PROMPT=0` so non-interactive calls never hang waiting for stdin.
- Validate every zip entry via `enclosed_name()` to strictly block Zip Slip (`../../etc/passwd`).
- Example pattern:

```rust
fn run_git(args: &[&str], cwd: Option<&Path>) -> Result<String, LifecycleError> {
    let mut cmd = std::process::Command::new("git");
    cmd.args(args).env("GIT_TERMINAL_PROMPT", "0");
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    let out = cmd.output().map_err(|source| LifecycleError::GitExec {
        args: args.iter().map(|s| (*s).to_string()).collect(),
        source,
    })?;
    if !out.status.success() {
        return Err(LifecycleError::GitFailed {
            args: args.iter().map(|s| (*s).to_string()).collect(),
            stderr: String::from_utf8_lossy(&out.stderr).trim().to_string(),
        });
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}
```

---

## Testing Strategy

- **Framework**: Unit tests + offline integration tests in `crates/package-lifecycle/tests/lifecycle_integration.rs` using `tempfile::TempDir`, local `git init` repos, and programmatic `.zip` archives.
- **Key Test Scenarios**:
  1. **Source parsing**: local dir, `.skill`/`.zip`, `https://...git`, `git@...`, `file://...`, `owner/repo`, `owner/repo@skill`.
  2. **Archive security**: valid `.skill`/`.zip` extracts cleanly; malicious zip containing `../escape.txt` is rejected with `LifecycleError::UnsafeArchivePath`.
  3. **Install flows**:
     - Install from local dir (copy into Hub + link to `claude`, verify `lock.toml` + `manifest.toml` + symlink).
     - Install from local dir with `link_as_dev = true` (mounts into `dev_sources` + Hub symlink).
     - Install from local Git repo (single skill & multi-skill monorepo selection), record `commit_sha` in `lock.toml`.
     - Refuses overwrite when skill already exists without `force`; overwrites with backup when `force = true` and `undo` restores old version.
  4. **Update flow**: commit a v2 change to the local Git repo -> `check_updates` returns `UpdateAvailable` -> `update` installs v2 and updates `lock.toml` -> `undo` restores v1!
  5. **Ref-counted detach & uninstall**:
     - `detach` removes only the specified agent's symlink while keeping Hub & other agents intact.
     - `uninstall` with `detach_all = false` refuses with `SkillStillReferenced` when Claude still links it.
     - `uninstall` with `detach_all = true` cleanly detaches Claude, backs up & removes Hub copy, updates `lock.toml`, and `undo` restores everything!
     - `uninstall` on a `dev_source` unmounts Hub symlink and leaves `~/dev/skills/<name>` completely untouched!
  6. **Side-effect audit**: detects `<!-- BEGIN git-workflow -->` in `.codex/AGENTS.md` and `guard-hook.sh` inside `.claude/settings.json` with accurate line numbers and `ConfigRefKind`.

---

## Boundaries

- **Always**:
  - Run all filesystem mutations through `JournalStore` transactions (reversible via `undo`).
  - Pass `GIT_TERMINAL_PROMPT=0` and argument arrays (never `sh -c`) when invoking `git`.
  - Validate archive entry paths via `enclosed_name()` before writing a single byte.
- **Ask first**:
  - Adding `zip` (`default-features = false, features = ["deflate"]`) to workspace dependencies.
  - Auto-modifying user config files (`AGENTS.md`, `settings.json`) — kept read-only audit in v1.
- **Never**:
  - Delete a developer's `dev_sources` directory during `uninstall`.
  - Make live internet requests inside automated tests.

---

## Success Criteria

1. `cargo test --workspace` passes all unit and offline integration tests across `agent-registry`, `ssot-engine`, and `package-lifecycle`.
2. `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --check` pass with 0 warnings.
3. Offline Git install → commit v2 → `check_updates` → `update` → `undo` passes end-to-end.
4. Ref-counted `uninstall` blocks broken-symlink creation by default, succeeds with `detach_all = true`, never deletes `dev_sources`, and reports accurate `AGENTS.md` / `settings.json` side-effect hits.
5. Zip Slip malicious archive test is cleanly rejected without writing outside staging dir.

---

## Resolved Decisions (Approved)

1. **Workspace dependency**: Approved adding `zip = { version = "2", default-features = false, features = ["deflate"] }` for `.skill` / `.zip` archive extraction.
2. **`skills.sh` shorthand resolution**: `owner/repo[@skill]` resolves directly to `https://github.com/<owner>/<repo>.git` via shallow `git clone --depth 1`, keeping the Rust CLI/App free of any Node.js/`npx` runtime dependency.
3. **Side-effect audit boundary**: v1 performs strictly read-only scanning of `AGENTS.md`, `CLAUDE.md`, `settings.json`, etc., reporting structured hits without auto-editing user config files.
