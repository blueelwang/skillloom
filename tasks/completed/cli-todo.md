# Tasks: cli

> Plan: [tasks/plan.md](./plan.md) | Spec: [SPEC-cli.md](../SPEC-cli.md)

## Task 1: Workspace `clap` dep, `crates/cli` scaffold & `args.rs`

**Description:** Add `clap = { version = "4", features = ["derive"] }` and `crates/cli` to workspace `Cargo.toml`, and define all 16 subcommands, value enums, and global `--json` flag in `crates/cli/src/args.rs`.

**Acceptance criteria:**
- [x] All commands from `SPEC-cli.md` parse cleanly with helpful `--help` descriptions
- [x] Global `--json` works before or after any subcommand

**Verification:**
- [x] Build succeeds: `cargo check -p skillloom-cli`

**Dependencies:** None

**Files likely touched:**
- `Cargo.toml`
- `crates/cli/Cargo.toml`
- `crates/cli/src/args.rs`

**Estimated scope:** Small (3 files)

---

## Task 2: Human & JSON output renderers (`output.rs`)

**Description:** Implement human-readable formatters (aligned `agents`, `status` matrix, `doctor` diagnostics, unified `diff`, `refs` side-effect hits, `absorb` queue, `history`) and uniform `--json` / NDJSON emitters.

**Acceptance criteria:**
- [x] Every output helper prints cleanly without panics or unaligned columns
- [x] `--json` emits valid JSON parseable by `serde_json`

**Verification:**
- [x] Build succeeds: `cargo check -p skillloom-cli`

**Dependencies:** Task 1

**Files likely touched:**
- `crates/cli/src/output.rs`

**Estimated scope:** Small (1 file)

---

## Task 3: Command dispatcher (`commands.rs`) & entrypoint (`main.rs`)

**Description:** Wire all 16 subcommands (`agents`, `doctor`, `status`, `sync`, `diff`, `install`, `detach`, `uninstall`, `refs`, `update`, `promote`, `absorb`, `watch`, `history`, `undo`, `prune-backups`) to the 4 core crates with clean error reporting and `ExitCode` handling.

**Acceptance criteria:**
- [x] Zero business logic duplicated in `crates/cli`
- [x] `doctor` returns exit code 1 when `error_count > 0` and exit code 0 when healthy
- [x] `cargo clippy --workspace --all-targets -- -D warnings` passes cleanly

**Verification:**
- [x] Build succeeds: `cargo build -p skillloom-cli`

**Dependencies:** Tasks 1, 2

**Files likely touched:**
- `crates/cli/src/commands.rs`
- `crates/cli/src/main.rs`

**Estimated scope:** Small (2 files)

---

## Task 4: Binary integration tests, workspace gate & local install

**Description:** Add end-to-end binary tests in `crates/cli/tests/cli_integration.rs` invoking `CARGO_BIN_EXE_skillloom` against isolated `TempDir` homes; run full workspace `test`/`clippy`/`fmt`; install release binary to `~/.local/bin/skillloom`; and run read-only `skillloom agents`, `skillloom status`, and `skillloom doctor` to verify on the real machine.

**Acceptance criteria:**
- [x] Real binary integration tests cover `agents`, `install`, `status`, `doctor`, `refs`, `uninstall` (blocked vs `--detach-all`), `undo`, `absorb scan/list/apply`, and `sync --dry-run`
- [x] `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo fmt --check` exit 0
- [x] `~/.local/bin/skillloom --version` runs cleanly

**Verification:**
- [x] Tests pass: `cargo test --workspace -- --nocapture`
- [x] Local verify: `skillloom --version && skillloom agents`

**Dependencies:** Task 3

**Files likely touched:**
- `crates/cli/tests/cli_integration.rs`

**Estimated scope:** Small (1 file)

---

## Checkpoint: Stage 1 MVP Complete (After Task 4)
- [x] All 3 Success Criteria in `SPEC-cli.md` verified
- [x] Ready for Stage 2 (`desktop-app` Tauri 2 Menubar App)
