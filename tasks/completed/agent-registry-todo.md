# Tasks: agent-registry

> Plan: [tasks/plan.md](./plan.md) | Spec: [SPEC-agent-registry.md](../SPEC-agent-registry.md)

## Task 1: Scaffold Cargo workspace and core domain models

**Description:** Initialize the root Cargo workspace (`Cargo.toml`, `.gitignore`) and `crates/agent-registry`, defining validated `AgentId`, `DiscoveryMode`, `SyncMode`, `AgentSpec`, `DetectedAgent`, and typed `RegistryError`.

**Acceptance criteria:**
- [x] `AgentId::new` accepts valid lowercase kebab-case IDs (`claude`, `deepseek-harness`) and rejects empty, uppercase, whitespace, or path-traversal strings (`../foo`)
- [x] All public model structs/enums derive `Debug, Clone, PartialEq, Eq, Serialize, Deserialize` and round-trip cleanly through `serde_json`
- [x] Workspace compiles with zero warnings under `#![deny(clippy::all)]`

**Verification:**
- [x] Tests pass: `cargo test -p skillloom-agent-registry model`
- [x] Build succeeds: `cargo check -p skillloom-agent-registry`
- [x] Manual check: Verify `Cargo.toml` uses workspace dependencies and Rust edition 2024

**Dependencies:** None

**Files likely touched:**
- `Cargo.toml`
- `.gitignore`
- `crates/agent-registry/Cargo.toml`
- `crates/agent-registry/src/error.rs`
- `crates/agent-registry/src/model.rs`

**Estimated scope:** Medium (5 files)

---

## Task 2: Implement `EnvProvider` abstraction and path expansion

**Description:** Create the `EnvProvider` trait with `SystemEnv` and test-ready `MockEnv`, plus helpers for `~` expansion, agent home env-var override resolution (e.g., `CODEX_HOME`, `CLAUDE_CONFIG_DIR`, `PI_CODING_AGENT_DIR`), default hub dir (`$SKILLLOOM_HUB_DIR` / `~/.agents/skills`), and config dir (`$SKILLLOOM_CONFIG_DIR` / `~/.config/skillloom`).

**Acceptance criteria:**
- [x] `expand_tilde` handles `~`, `~/sub/path`, absolute paths, and returns `RegistryError::MissingHomeDir` when home is unavailable
- [x] `resolve_hub_dir` and `resolve_config_dir` honor `SKILLLOOM_HUB_DIR` and `SKILLLOOM_CONFIG_DIR` env overrides
- [x] Zero direct `std::env::var` calls outside `SystemEnv`

**Verification:**
- [x] Tests pass: `cargo test -p skillloom-agent-registry env`
- [x] Build succeeds: `cargo check -p skillloom-agent-registry`
- [x] Manual check: Confirm tests run cleanly in parallel with `MockEnv`

**Dependencies:** Task 1

**Files likely touched:**
- `crates/agent-registry/src/env.rs`

**Estimated scope:** Small (1 file)

---

## Checkpoint: Foundation (After Tasks 1-2)
- [x] `cargo test -p skillloom-agent-registry` passes all model and env tests
- [x] `cargo clippy -p skillloom-agent-registry --all-targets -- -D warnings` passes cleanly

---

## Task 3: Define and resolve all 14 built-in agent adapters

**Description:** Encode the 14 built-in agents (`claude`, `codex`, `qoder`, `codebuddy`, `workbuddy`, `cursor`, `windsurf`, `gemini`, `antigravity`, `opencode`, `trae`, `pi`, `kiro`, `deepseek-harness`) with their default homes, env-var overrides, `probe_dirs`, `skills_dir`, `DiscoveryMode`, `SyncMode`, `ignore_patterns`, and `config_refs`.

**Acceptance criteria:**
- [x] All 14 built-in agents resolve cleanly against a `MockEnv` home directory with unique valid `AgentId`s
- [x] `codex`, `qoder`, `pi`, `deepseek-harness` resolve as `DiscoveryMode::NativeHub`; `antigravity` resolves as `DiscoveryMode::HubOnly` with `probe_dirs` covering `~/.gemini/antigravity` and `~/.gemini/antigravity-cli`
- [x] Env-var overrides (`CODEX_HOME`, `CLAUDE_CONFIG_DIR`, `PI_CODING_AGENT_DIR`) dynamically redirect both `home_dir` and `skills_dir`

**Verification:**
- [x] Tests pass: `cargo test -p skillloom-agent-registry builtin`
- [x] Build succeeds: `cargo check -p skillloom-agent-registry`
- [x] Manual check: Cross-check all 14 rows against `SPEC-agent-registry.md` table

**Dependencies:** Task 2

**Files likely touched:**
- `crates/agent-registry/src/builtin.rs`

**Estimated scope:** Small (1 file)

---

## Task 4: Implement user TOML override & custom agent loader

**Description:** Parse optional user configuration (`~/.config/skillloom/agents.toml`) supporting both brand-new custom agent definitions and partial field overrides of built-in agents without clobbering unspecified fields.

**Acceptance criteria:**
- [x] Missing user config file is treated as a no-op (returns pure built-in set)
- [x] Custom `[[agents]]` entry adds a new adapter with `is_builtin = false`
- [x] Override `[[agents]]` entry matching a built-in `id` merges only specified fields (including optional `extra_ignore_patterns` or overriding `sync_mode`/`skills_dir`)
- [x] Invalid `id`, missing required fields on brand-new agent, or malformed TOML returns structured `RegistryError`

**Verification:**
- [x] Tests pass: `cargo test -p skillloom-agent-registry loader`
- [x] Build succeeds: `cargo check -p skillloom-agent-registry`
- [x] Manual check: Verify error messages include file path and agent id context

**Dependencies:** Task 3

**Files likely touched:**
- `crates/agent-registry/src/loader.rs`

**Estimated scope:** Small (1-2 files)

---

## Checkpoint: Registry Core (After Tasks 3-4)
- [x] Built-ins + custom TOML merge tests pass
- [x] `cargo clippy -p skillloom-agent-registry --all-targets -- -D warnings` passes cleanly

---

## Task 5: Implement filesystem detector, ignore matcher, and `AgentRegistry` facade

**Description:** Implement `detect_installed` (checking `home_dir`, `probe_dirs`, and `skills_dir`), `is_ignored` (dotfiles, exact matches, simple `*` suffix/prefix globs like `*.json`), and wire the public `AgentRegistry` facade in `lib.rs`.

**Acceptance criteria:**
- [x] `detect_installed` accurately sets `home_exists` (true if `home_dir` or any `probe_dir` exists) and `skills_dir_exists`
- [x] `is_ignored` ignores dotfiles (`.DS_Store`, `.system`, `.backup`) and glob patterns (`*.json`), while allowing normal skill names (`git-workflow`)
- [x] `AgentRegistry::load`, `list`, `get`, `detect_installed`, `is_ignored`, `hub_dir`, and `config_dir` match the Spec contract exactly

**Verification:**
- [x] Tests pass: `cargo test -p skillloom-agent-registry`
- [x] Build succeeds: `cargo check -p skillloom-agent-registry`
- [x] Manual check: Confirm zero `unwrap()`/`expect()` in non-test source files

**Dependencies:** Task 4

**Files likely touched:**
- `crates/agent-registry/src/detector.rs`
- `crates/agent-registry/src/lib.rs`

**Estimated scope:** Small (2 files)

---

## Task 6: Integration tests & final quality gate

**Description:** Add integration tests in `crates/agent-registry/tests/registry_integration.rs` exercising end-to-end registry loading, temp-home agent probing (including Antigravity `probe_dirs` and `NativeHub` vs `DedicatedDir`), TOML overrides, and JSON serialization round-trips.

**Acceptance criteria:**
- [x] Integration tests cover happy paths, override merges, invalid config errors, and multi-agent detection in an isolated `TempDir`
- [x] `cargo test -p skillloom-agent-registry -- --nocapture` exits 0
- [x] `cargo clippy -p skillloom-agent-registry --all-targets -- -D warnings` and `cargo fmt --check` exit 0

**Verification:**
- [x] Tests pass: `cargo test -p skillloom-agent-registry -- --nocapture`
- [x] Lint & format pass: `cargo clippy -p skillloom-agent-registry --all-targets -- -D warnings && cargo fmt --check`
- [x] Manual check: Verify `git status` is clean of temp artifacts

**Dependencies:** Task 5

**Files likely touched:**
- `crates/agent-registry/tests/registry_integration.rs`

**Estimated scope:** Small (1 file)

---

## Checkpoint: Complete (After Task 6)
- [x] All 5 Success Criteria in `SPEC-agent-registry.md` verified
- [x] Ready for review before drafting `SPEC-ssot-engine.md`
