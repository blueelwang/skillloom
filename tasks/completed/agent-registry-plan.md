# Implementation Plan: agent-registry

> Module: `agent-registry` ([SPEC-agent-registry.md](../SPEC-agent-registry.md))
> Task list target: [tasks/todo.md](./todo.md)

## Overview

Bootstrap the `skillloom` Rust Cargo workspace and implement the `skillloom-agent-registry` crate as a strictly read-only, zero-network-dependency foundation for all downstream crates (`ssot-engine`, `package-lifecycle`, `auto-absorb`, `cli`, `desktop-app`). The crate provides 14 built-in AI agent adapters, environment-isolated path expansion, TOML user override/extension merging (`~/.config/skillloom/agents.toml`), installed-agent filesystem probing, and ignore-pattern filtering.

## Architecture Decisions

- **Workspace-first layout**: Create root `Cargo.toml` with `[workspace.dependencies]` and shared strict Clippy/Rust lints so every subsequent module crate inherits consistent versions and quality gates.
- **Deterministic `EnvProvider` trait**: Business logic never calls `std::env::var` directly; `SystemEnv` is used in production while `MockEnv` enables parallel, hermetic unit tests without env race conditions.
- **Data-driven built-in adapters**: Store the 14 built-in agent definitions in a clean, declarative Rust/TOML structure parsed through the exact same validation pipeline as user overrides — guaranteeing built-ins and custom adapters obey identical invariants.
- **Partial override semantics**: User `agents.toml` entries with an existing built-in `id` merge field-by-field (`Option<T>` patch fields) rather than requiring users to re-specify every field.

## Dependency Graph

```text
Task 1: Workspace scaffold + error & domain models
        │
        ├── Task 2: EnvProvider & path expansion
        │       │
        │       ├── Task 3: Built-in 14 agent definitions
        │       │       │
        │       │       └── Task 4: Custom TOML loader & partial override merger
        │       │               │
        │       │               └── Task 5: Filesystem detector, ignore matcher & public facade
        │       │                       │
        │       │                       └── Task 6: Integration tests & final verification
```

## Task List

### Phase 1: Foundation
- [x] Task 1: Scaffold Cargo workspace and define core domain models & errors (`model.rs`, `error.rs`)
- [x] Task 2: Implement `EnvProvider` abstraction and tilde/env path expansion (`env.rs`)

### Checkpoint: Foundation
- [x] `cargo test -p skillloom-agent-registry` passes model & env tests; builds clean

### Phase 2: Registry Core
- [x] Task 3: Define and validate all 14 built-in agent adapters (`builtin.rs`)
- [x] Task 4: Implement user TOML override/extension loader (`loader.rs`)

### Checkpoint: Registry Core
- [x] Built-ins load cleanly, partial overrides and custom agents pass tests

### Phase 3: Detection & Public API
- [x] Task 5: Implement installed-agent detector, ignore pattern matcher, and `AgentRegistry` facade (`detector.rs`, `lib.rs`)
- [x] Task 6: Add end-to-end integration test suite and run full quality gate (`clippy`, `fmt`, `test`)

### Checkpoint: Complete
- [x] All acceptance criteria in `SPEC-agent-registry.md` verified
- [x] Ready for human review before moving to `SPEC-ssot-engine.md`

## Risks and Mitigations

| Risk | Impact | Mitigation |
|---|---|---|
| Agent config paths change across agent versions (e.g., Pi / DeepSeek Harness) | Med | All built-in fields are overridable via `~/.config/skillloom/agents.toml`; document override examples |
| Platform path separator differences (macOS/Linux vs Windows) | Low | Use `PathBuf::join` exclusively; avoid hardcoded `/` string concatenation after parsing |
| Accidental mutation of real `$HOME` during tests | High | `agent-registry` has zero write operations; all tests inject `MockEnv` + `tempfile::TempDir` |

## Open Questions

- None (all open questions resolved and recorded in `SPEC-agent-registry.md`).
