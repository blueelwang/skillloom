# Implementation Plan: context-hygiene

> Module: `context-hygiene` ([SPEC-context-hygiene.md](../SPEC-context-hygiene.md))
> Task list target: [tasks/todo.md](./todo.md)

## Overview

Implement `crates/context-hygiene` (`skillloom-context-hygiene`) with zero new external dependencies and wire `skillloom audit`, `skillloom archive`, and `skillloom restore` into `crates/cli`. Provides mixed English/CJK prompt token estimation, native agent usage log parsing (Qoder `skill-usage.json`, Codex `mention_usage.json`), per-agent context budget & stale-skill reporting, and reversible transactional cold-archive / restore.

## Task List

- [x] Task 1: Scaffold `crates/context-hygiene`, implement `error.rs`, `tokens.rs`, and `usage.rs`
- [x] Task 2: Implement `audit.rs`, `archive.rs`, and `HygieneService` facade (`lib.rs`)
- [x] Task 3: Add `hygiene_integration.rs` tests covering token budgets, usage staleness, and archive/restore (Hub & `dev_source`)
- [x] Task 4: Wire `audit`, `archive`, and `restore` into `crates/cli`, add CLI binary tests, pass full workspace gate, reinstall `~/.local/bin/skillloom`, and verify read-only `skillloom audit` locally
