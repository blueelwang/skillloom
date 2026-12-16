# Spec: agent-registry

> Module id: `agent-registry` (see [CAPABILITY-MAP.md](./CAPABILITY-MAP.md))

## Assumptions

1. **Primary OS targets**: macOS (first-class, FSEvents + POSIX symlinks), Linux (POSIX symlinks), and Windows (directory junctions / Developer Mode symlinks, with fallback copy mode).
2. **Unified Hub default path**: `~/.agents/skills` (overridable via config/env `SKILLLOOM_HUB_DIR`).
3. **Read-only module**: `agent-registry` ONLY describes, probes, and resolves agent metadata and filesystem paths. It never mutates any agent directory, symlink, or config file.
4. **Zero runtime network calls**: Built-in adapter definitions are compiled into the crate (embedded TOML or static structs), and users can extend/override them via local config (`~/.config/skillloom/agents.toml`, overridable via `$SKILLLOOM_CONFIG_DIR`).
5. **Dual-consumer design**: All public types derive `Serialize` / `Deserialize` (`serde`) so both `cli` (`--json`) and `desktop-app` (Tauri IPC) consume the exact same contract cleanly.

---

## Objective

Provide a single, deterministic, extensible registry of AI coding/assistant agents so every downstream module (`ssot-engine`, `package-lifecycle`, `auto-absorb`, `cli`, `desktop-app`) knows:

- **Where** each agent stores global skills (and optional env-var overrides like `CODEX_HOME`, `CLAUDE_CONFIG_DIR`).
- **How** each agent discovers skills:
  - `NativeHub`: natively scans `~/.agents/skills` (e.g., Codex, Qoder, Antigravity) — creating symlinks in its own folder would create redundant shadows.
  - `DedicatedDir`: only scans its own `skills/` folder and requires per-skill symlinks (e.g., Claude Code, CodeBuddy, WorkBuddy, Cursor, Gemini CLI).
- **What** sync mechanism is safe (`Symlink` vs `FallbackCopy` / Windows junction).
- **What** private/system entries inside each agent's `skills/` directory must NEVER be touched or absorbed (e.g., Codex `.system`, WorkBuddy `.backup` & `*.json` migration markers).
- **Which** related config files (`AGENTS.md`, `CLAUDE.md`, `settings.json`, etc.) may contain hardcoded skill/hook path references for downstream side-effect auditing.

### Built-in Agent Coverage (v1 — 14 Agents)

| Agent ID | Display Name | Default Skills Dir | Native Hub Reader? | Default Ignore Entries | Related Config Refs |
|---|---|---|---|---|---|
| `claude` | Claude Code | `~/.claude/skills` (or `$CLAUDE_CONFIG_DIR/skills`) | No | `[]` | `~/.claude/CLAUDE.md`, `~/.claude/settings.json` |
| `codex` | OpenAI Codex | `~/.codex/skills` (or `$CODEX_HOME/skills`) | **Yes** | `[".system"]` | `~/.codex/AGENTS.md`, `~/.codex/config.toml` |
| `qoder` | Qoder | `~/.qoder/skills` | **Yes** | `[]` | `~/.qoder/AGENTS.md` |
| `codebuddy` | CodeBuddy | `~/.codebuddy/skills` | No | `[]` | `~/.codebuddy/AGENTS.md` |
| `workbuddy` | WorkBuddy | `~/.workbuddy/skills` | No | `[".backup", "*.json"]` | — |
| `cursor` | Cursor | `~/.cursor/skills` | No | `[]` | `~/.cursor/rules` |
| `windsurf` | Windsurf | `~/.codeium/windsurf/skills` | No | `[]` | `~/.codeium/windsurf/memories/global_rules.md` |
| `gemini` | Gemini CLI | `~/.gemini/config/skills` | No | `[]` | `~/.gemini/GEMINI.md` |
| `antigravity` | Antigravity | `~/.agents/skills` *(hub-only; probes `~/.gemini/antigravity` & `~/.gemini/antigravity-cli`)* | **Yes** | `[]` | — |
| `opencode` | OpenCode | `~/.config/opencode/skills` | No | `[]` | `~/.config/opencode/AGENTS.md` |
| `trae` | Trae | `~/.trae/skills` | No | `[]` | — |
| `pi` | Pi Coding Agent | `~/.pi/agent/skills` (or `$PI_CODING_AGENT_DIR/skills`) | **Yes** | `[]` | `~/.pi/agent/AGENTS.md` |
| `kiro` | Kiro | `~/.kiro/skills` | No | `[]` | `~/.kiro/steering` |
| `deepseek-harness` | DeepSeek Harness (`dsh`) | `~/.dsh/skills` | **Yes** | `[]` | `~/.dsh/AGENTS.md` |

*(Users can add custom agents or override any field of a built-in agent via `~/.config/skillloom/agents.toml`.)*

---

## Tech Stack

- **Language**: Rust (Edition 2024, MSRV `1.85+`, verified locally on `rustc 1.100.1`)
- **Workspace Layout**: Cargo Workspace at `/Users/wym/dev/skillloom`
- **Crate**: `crates/agent-registry` (`skillloom-agent-registry`)
- **Key Dependencies**:
  - `serde` (`derive`) + `toml` — adapter schema & user overrides
  - `thiserror` — typed domain errors
  - `directories` (or thin `EnvProvider` trait for 100% deterministic unit tests without mutating global env vars)

---

## Commands

```bash
# Check & build the crate
cargo check -p skillloom-agent-registry

# Run all unit and integration tests
cargo test -p skillloom-agent-registry -- --nocapture

# Lint (zero warnings allowed)
cargo clippy -p skillloom-agent-registry --all-targets -- -D warnings

# Format check
cargo fmt --check
```

---

## Project Structure

```text
/Users/wym/dev/skillloom/
├── Cargo.toml                         # Workspace root (shared deps, lints)
├── CAPABILITY-MAP.md                  # Approved module map
├── SPEC-agent-registry.md             # This spec
└── crates/
    └── agent-registry/
        ├── Cargo.toml
        └── src/
            ├── lib.rs                 # Public API exports & AgentRegistry facade
            ├── model.rs               # AgentId, AgentSpec, DiscoveryMode, SyncMode, ConfigRef, DetectedAgent
            ├── builtin.rs             # Embedded built-in adapters list
            ├── env.rs                 # EnvProvider trait (SystemEnv + MockEnv for tests)
            ├── loader.rs              # Merge built-in + user custom TOML overrides
            ├── detector.rs            # Probe installed agents on filesystem
            └── error.rs               # RegistryError (thiserror)
```

---

## Public Interface Contract (Boundary)

Downstream crates (`ssot-engine`, `package-lifecycle`, `auto-absorb`, `cli`, `desktop-app`) depend on these stable types:

```rust
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AgentId(String); // lowercase kebab-case: [a-z0-9][a-z0-9-]*

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiscoveryMode {
    /// Agent natively scans the unified hub (~/.agents/skills).
    /// Entries inside its own skills_dir shadow the hub.
    NativeHub,
    /// Agent only scans its own skills_dir; receives per-skill symlinks from hub.
    DedicatedDir,
    /// Agent reads ONLY the unified hub and has no separate skills_dir (e.g., Antigravity).
    HubOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncMode {
    Symlink,
    Copy,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSpec {
    pub id: AgentId,
    pub display_name: String,
    pub home_dir: PathBuf,              // Primary agent root (e.g., ~/.codex)
    pub probe_dirs: Vec<PathBuf>,       // Optional extra dirs indicating agent is installed (e.g., ~/.gemini/antigravity-cli)
    pub skills_dir: Option<PathBuf>,    // None for HubOnly agents
    pub discovery: DiscoveryMode,
    pub sync_mode: SyncMode,
    pub ignore_patterns: Vec<String>,   // Exact names or simple glob like "*.json"
    pub config_refs: Vec<PathBuf>,      // Files to audit for hardcoded skill/hook paths
    pub is_builtin: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedAgent {
    pub spec: AgentSpec,
    pub home_exists: bool,
    pub skills_dir_exists: bool,
}
```

### Core `AgentRegistry` Methods

```rust
impl AgentRegistry {
    /// Load built-in adapters, optionally merged with a user override TOML file.
    pub fn load(env: &dyn EnvProvider, user_config: Option<&Path>) -> Result<Self, RegistryError>;

    /// Return all registered agent specs sorted by AgentId.
    pub fn list(&self) -> Vec<&AgentSpec>;

    /// Look up a single adapter by id.
    pub fn get(&self, id: &str) -> Option<&AgentSpec>;

    /// Probe the filesystem to detect which agents are installed (home_dir or skills_dir exists).
    pub fn detect_installed(&self) -> Vec<DetectedAgent>;

    /// Check whether a filename inside an agent's skills_dir should be ignored (dotfiles, .system, *.json, etc.).
    pub fn is_ignored(spec: &AgentSpec, entry_name: &str) -> bool;

    /// Resolve the effective unified hub path ($SKILLLOOM_HUB_DIR or ~/.agents/skills).
    pub fn hub_dir(&self) -> &Path;

    /// Resolve skillloom's global config directory ($SKILLLOOM_CONFIG_DIR or ~/.config/skillloom).
    pub fn config_dir(&self) -> &Path;
}
```

---

## Code Style

- Follow standard `rustfmt` defaults and `#![deny(clippy::all)]` (plus `-D warnings` in CI).
- **No `unwrap()` / `expect()` in library code** (`crates/*/src/*.rs`); return `Result<_, RegistryError>` with clear context.
- **No direct `std::env::var` or `dirs::home_dir` inside business logic** — always accept `&dyn EnvProvider` so all path resolution is 100% testable in parallel without env race conditions.
- Example pattern:

```rust
pub fn expand_tilde(raw: &str, env: &dyn EnvProvider) -> Result<PathBuf, RegistryError> {
    if let Some(rest) = raw.strip_prefix("~/") {
        let home = env.home_dir().ok_or(RegistryError::MissingHomeDir)?;
        return Ok(home.join(rest));
    }
    if raw == "~" {
        return env.home_dir().ok_or(RegistryError::MissingHomeDir);
    }
    Ok(PathBuf::from(raw))
}
```

---

## Testing Strategy

- **Framework**: Rust built-in `#[cfg(test)]` unit tests + `tests/` integration tests using `tempfile::TempDir` and `MockEnv`.
- **Test Levels & Cases**:
  1. **Built-in integrity**: All built-in agents parse cleanly, have unique valid `AgentId`s, valid `DiscoveryMode`, and no duplicate IDs.
  2. **Path & env resolution**: `~` expansion, `CODEX_HOME`, `CLAUDE_CONFIG_DIR`, `SKILLLOOM_HUB_DIR` overrides via `MockEnv`.
  3. **Custom TOML merging**:
     - Adding a brand-new custom agent (`my-agent`).
     - Overriding a single field of a built-in agent (e.g., setting `qoder.sync_mode = "copy"` or appending `ignore_patterns`).
     - Rejecting invalid `AgentId` (uppercase/spaces/path traversal like `../foo`) or malformed TOML with structured `RegistryError`.
  4. **Detection (`detect_installed`)**: Using `TempDir` fake home, verify `home_exists` vs `skills_dir_exists` detection, and verify `HubOnly` agents don't false-positive.
  5. **Ignore matching (`is_ignored`)**: Dotfiles (`.DS_Store`, `.system`, `.backup`), suffix glob (`*.json`), normal skill dirs (`git-workflow`) return expected booleans.
- **Coverage target**: Every public function and every `RegistryError` variant covered by automated tests.

---

## Boundaries

- **Always**:
  - Keep `agent-registry` strictly read-only (never create, modify, or delete user files).
  - Run `cargo test`, `cargo clippy -- -D warnings`, and `cargo fmt --check` before declaring any task done.
  - Validate every `AgentId` and expanded path against traversal/empty inputs.
- **Ask first**:
  - Adding new third-party crate dependencies beyond `serde`, `toml`, `thiserror`, and dev-dep `tempfile`.
  - Changing the default hub path (`~/.agents/skills`) or breaking serialized JSON/TOML field names.
- **Never**:
  - Mutate `~/.claude`, `~/.codex`, `~/.agents`, or any real home directory inside tests.
  - Hardcode `/Users/<username>` anywhere in source code or tests.

---

## Success Criteria

1. `cargo test -p skillloom-agent-registry` passes all unit and integration tests with 0 failures.
2. `cargo clippy -p skillloom-agent-registry --all-targets -- -D warnings` passes with 0 warnings.
3. All 14 built-in agents (Claude, Codex, Qoder, CodeBuddy, WorkBuddy, Cursor, Windsurf, Gemini, Antigravity, OpenCode, Trae, Pi, Kiro, DeepSeek Harness) resolve accurately against a mock home and detect installed agents accurately against a temporary directory.
4. Custom user TOML (`~/.config/skillloom/agents.toml`) can both register a new agent and partially override a built-in agent without losing unspecified fields.
5. `AgentSpec` and `DetectedAgent` round-trip cleanly through `serde_json` and `toml`.

---

## Resolved Decisions (Approved)

1. **Global config directory**: `~/.config/skillloom/` (XDG convention, overridable via `$SKILLLOOM_CONFIG_DIR`).
2. **Additional built-in agents**: Added `pi` (`~/.pi/agent/skills`, NativeHub), `kiro` (`~/.kiro/skills`, DedicatedDir), and `deepseek-harness` (`~/.dsh/skills`, NativeHub).
3. **Antigravity detection**: Probes `~/.gemini/antigravity` and `~/.gemini/antigravity-cli` via `probe_dirs`.
