# Tasks: context-hygiene

> Plan: [tasks/plan.md](./plan.md) | Spec: [SPEC-context-hygiene.md](../SPEC-context-hygiene.md)

- [x] Task 1: Scaffold `crates/context-hygiene`, implement `error.rs`, `tokens.rs`, `usage.rs`
  - Acceptance: Mixed English/CJK token estimation and Qoder/Codex usage parsers pass unit tests
  - Verify: `cargo test -p skillloom-context-hygiene`
- [x] Task 2: Implement `audit.rs`, `archive.rs`, and `HygieneService` facade (`lib.rs`)
  - Acceptance: Per-agent token budgets, stale/heavy flags, transactional cold archive & restore (protecting `dev_sources`) compile cleanly
  - Verify: `cargo check -p skillloom-context-hygiene`
- [x] Task 3: Add `crates/context-hygiene/tests/hygiene_integration.rs`
  - Acceptance: Hub & `dev_source` archive/restore + undo, usage log parsing, and token budget reclamation verified
  - Verify: `cargo test -p skillloom-context-hygiene -- --nocapture`
- [x] Task 4: Wire `audit`, `archive`, and `restore` into `crates/cli`, verify workspace gate, reinstall `~/.local/bin/skillloom`, and run local read-only `skillloom audit`
  - Acceptance: `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check` exit 0; `skillloom audit` renders accurate local token budget
  - Verify: `cargo test --workspace && skillloom audit`
