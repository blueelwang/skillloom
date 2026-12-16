# Implementation Plan: cli

> Module: `cli` ([SPEC-cli.md](../SPEC-cli.md))
> Task list target: [tasks/todo.md](./todo.md)

## Overview

Implement `crates/cli` (`skillloom-cli`, binary `skillloom`) as a thin, ergonomic presentation shell over all 4 core crates (`agent-registry`, `ssot-engine`, `package-lifecycle`, `auto-absorb`), completing **Stage 1 (MVP Core + CLI)**. Every command supports clean human-readable terminal formatting and a global `--json` mode, deterministic exit codes, and end-to-end binary integration tests against isolated `TempDir` homes, followed by installing the release binary to `~/.local/bin/skillloom`.

## Architecture Decisions

- **Zero business logic in `cli`**: `commands.rs` strictly converts `clap` args into domain types (`AgentId`, `SkillName`, `SyncOptions`, `InstallOptions`, `AbsorbDecision`, etc.) and delegates to the 4 core facades.
- **Unified output rendering (`output.rs`)**: Every command returns structured data; `--json` serializes via `serde_json::to_string_pretty` (and NDJSON lines for streaming `watch`), while human mode prints aligned tables, unified diff hunks, and actionable hints.
- **Deterministic exit codes**: `main.rs` returns `ExitCode::SUCCESS` (0) or `ExitCode::FAILURE` (1); `doctor` returns exit code 1 when `report.error_count > 0`, and `uninstall` returns exit code 1 when blocked by active references.

## Dependency Graph

```text
Task 1: Workspace `clap` dep + crates/cli scaffold + args.rs
        │
        ├── Task 2: output.rs (human tables/diffs + JSON/NDJSON renderers)
        │       │
        │       └── Task 3: commands.rs + main.rs (wire all 16 subcommands)
        │               │
        │               └── Task 4: Binary integration tests + workspace gate + install ~/.local/bin/skillloom
```

## Task List

### Phase 1: CLI Parsing & Output
- [x] Task 1: Add `clap` to workspace, scaffold `crates/cli`, define `args.rs`
- [x] Task 2: Implement `output.rs` for aligned human tables, unified diffs, and `--json` / NDJSON output

### Checkpoint: Parsing & Formatting
- [x] `cargo check -p skillloom-cli` compiles cleanly

### Phase 2: Command Dispatch, Tests & Local Install
- [x] Task 3: Implement `commands.rs` & `main.rs` wiring all 16 subcommands cleanly
- [x] Task 4: Add real-binary integration tests (`tests/cli_integration.rs`), pass full workspace gate, install release binary to `~/.local/bin/skillloom`, and verify read-only `skillloom agents/doctor/status` on local machine

### Checkpoint: Stage 1 MVP Complete
- [x] All 3 Success Criteria in `SPEC-cli.md` verified
- [x] Ready for Stage 2 (`SPEC-desktop-app.md` — Tauri 2 Menubar/Tray App)
