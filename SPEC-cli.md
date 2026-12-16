# Spec: cli

> Module id: `cli` (see [CAPABILITY-MAP.md](./CAPABILITY-MAP.md))
> Depends on: `package-lifecycle`, `auto-absorb`, `ssot-engine`, `agent-registry`

## Assumptions

1. **Thin presentation shell**: `crates/cli` contains ZERO duplicated business logic — every subcommand delegates directly to `AgentRegistry`, `SsotEngine`, `PackageManager`, and `AbsorbService`.
2. **Single binary name**: `skillloom` (installable locally via `cargo install --path crates/cli` or symlinked to `~/.local/bin/skillloom`).
3. **Machine-readable output everywhere**: A global `--json` flag switches any command's stdout to clean, deterministic JSON (powered by the `serde::Serialize` contracts already exposed by all 4 core crates), while errors go to stderr with non-zero exit codes.
4. **No interactive blocking prompts in CLI commands**: Every destructive or ambiguous choice is controlled via explicit flags (`--dry-run`, `--replace-copies`, `--clean-shadows`, `--detach-all`, `--force`, `--action`) so scripts, CI pipelines, and agents can invoke `skillloom` safely without hanging on stdin.
5. **Deterministic exit codes**:
   - `0`: Success (and `doctor` has 0 errors)
   - `1`: Operational/validation error, OR `doctor` detected ≥ 1 `Error`-severity diagnostic
   - `2`: Invalid CLI arguments (standard `clap` usage error)

---

## Objective

Ship the standalone **`skillloom` CLI binary** completing **Stage 1 (MVP Core + CLI)** of the Capability Map, exposing every core capability cleanly for human terminal workflows and automation:

| Command | Summary |
|---|---|
| `skillloom agents [--all]` | List detected installed agents (or `--all` registered agents) with discovery mode, sync mode, and paths |
| `skillloom doctor` | Run full SSOT health audit (errors, warnings, info); exits 1 if any error found |
| `skillloom status` | Print `Skill × Agent` distribution matrix (`native`, `link`, `copied`, `out_of_sync`, `shadow`, `copy!`, `override`, `broken`, `-`) |
| `skillloom sync [--dry-run] [--replace-copies] [--clean-shadows]` | Preview or execute transactional SSOT sync |
| `skillloom diff <skill> --agent <agent>` / `skillloom diff --paths <left> <right>` | Render file-level + unified text diff between an agent's copy and Hub (or any two dirs) |
| `skillloom install <source> [--skill <name>...] [--agents <id,...>] [--link-dev] [--force]` | Install skill(s) from local dir, `.skill`/`.zip`, Git/private repo, or `owner/repo[@skill]` |
| `skillloom detach <skill> --agents <id,...>` | Unbind skill from specific `DedicatedDir` agents without touching Hub |
| `skillloom uninstall <skill> [--detach-all] [--force]` | Ref-counted safe uninstall (prints any `AGENTS.md` / `settings.json` side-effect hits) |
| `skillloom refs <skill>` | Inspect all agent references and config side-effect hits for a skill |
| `skillloom update [skill] [--check]` | Check remote Git updates (`--check`) or transactionally update a locked skill |
| `skillloom promote <agent> <skill> [--to hub\|dev] [--dev-root <path>]` | Promote a local-only agent skill into Hub or Dev + Hub mount |
| `skillloom absorb scan` | Scan all agents for newly dropped skills, refresh pending queue, and print 3-way classification |
| `skillloom absorb list` | Display persisted pending intake queue |
| `skillloom absorb apply <id> --action <action> [--also-link <id,...>]` | Resolve a pending candidate (`absorb`, `dedup`, `overwrite-hub`, `keep-hub`, `local-only`, `override`) |
| `skillloom watch [--auto] [--debounce-ms 1500]` | Run foreground filesystem watcher streaming live `WatchEvent`s (NDJSON when `--json`) |
| `skillloom history` | List recent reversible transactions |
| `skillloom undo [tx_id]` | Roll back the latest (or specified) transaction |
| `skillloom prune-backups [--keep 20]` | Prune older backup folders and journal records |

---

## Tech Stack

- **Language**: Rust (Edition 2024, MSRV `1.85+`)
- **Crate**: `crates/cli` (package `skillloom-cli`, binary name `skillloom`)
- **Workspace Dependencies**:
  - `skillloom-agent-registry`, `skillloom-ssot-engine`, `skillloom-package-lifecycle`, `skillloom-auto-absorb` (path deps)
  - `serde`, `serde_json` (existing workspace deps)
  - **New crate to add (see Boundaries — Ask First)**:
    - `clap = { version = "4", features = ["derive"] }` — industry-standard derive CLI parser with auto-generated `--help` and shell completions

---

## Commands

```bash
# Build CLI binary
cargo build -p skillloom-cli

# Run CLI unit & end-to-end binary integration tests
cargo test -p skillloom-cli -- --nocapture

# Full workspace quality gate
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --check

# Run binary directly against an isolated temp home or real home (read-only)
cargo run -p skillloom-cli -- agents
cargo run -p skillloom-cli -- doctor
cargo run -p skillloom-cli -- status
```

---

## Project Structure

```text
/Users/wym/dev/skillloom/
├── SPEC-cli.md
└── crates/
    └── cli/
        ├── Cargo.toml
        ├── src/
        │   ├── main.rs        # Entrypoint, exit code mapping, SystemEnv wiring
        │   ├── args.rs        # Clap derive CLI definitions & value enums
        │   ├── commands.rs    # Command dispatcher invoking the 4 core crates
        │   └── output.rs      # Clean human-readable tables/diffs + `--json` formatter
        └── tests/
            └── cli_integration.rs  # Spawns real `skillloom` binary against TempDir HOME!
```

---

## Code Style

- Inherit workspace lints (`clippy::all = "deny"`, `unwrap_used = "deny"`, `expect_used = "deny"`).
- `main.rs` returns `std::process::ExitCode` cleanly (no `std::process::exit` scattered across submodules so destructors run cleanly).
- Every subcommand handler returns `Result<ExitCode, CliError>` and supports both human and `--json` output uniformly.

---

## Testing Strategy

- **Framework**: End-to-end binary tests in `crates/cli/tests/cli_integration.rs` invoking `env!("CARGO_BIN_EXE_skillloom")` with `HOME=<TempDir>` so tests exercise real argument parsing, exit codes, stdout/stderr formatting, and `--json` parsing without ever touching the user's real `$HOME`!
- **Key Test Scenarios**:
  1. `skillloom agents --json` detects simulated installed agents accurately.
  2. `skillloom install <local-git-repo> --skill alpha --agents claude --json` → `skillloom status --json` → `skillloom doctor` (exit 0) → `skillloom refs alpha --json` → `skillloom uninstall alpha` (fails exit 1 due to ref!) → `skillloom uninstall alpha --detach-all` (exit 0) → `skillloom undo` (restores!).
  3. `skillloom absorb scan --json` → `skillloom absorb list` → `skillloom absorb apply claude/new-skill --action absorb` → `skillloom doctor` (exit 0).
  4. `skillloom sync --dry-run` performs zero mutations; `skillloom sync --replace-copies --clean-shadows` converges duplicates cleanly.

---

## Boundaries

- **Always**:
  - Keep all business logic inside the 4 core library crates; `crates/cli` only parses args, invokes core facades, and formats output.
  - Test the compiled `skillloom` binary end-to-end against isolated `TempDir` homes (`HOME`, `SKILLLOOM_HUB_DIR`, `SKILLLOOM_CONFIG_DIR`).
- **Ask first**:
  - Adding `clap = { version = "4", features = ["derive"] }` to workspace dependencies.
- **Never**:
  - Run mutating CLI commands against `/Users/wym` during automated tests.

---

## Success Criteria

1. `cargo test --workspace` passes all tests across all 5 crates (4 core crates + `cli` binary integration tests).
2. `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --check` pass with 0 warnings.
3. Running read-only `skillloom agents`, `skillloom doctor`, and `skillloom status` against the user's real machine accurately reflects the governed local skills setup cleanly!

---

## Resolved Decisions (Approved)

1. **Workspace dependency**: Approved adding `clap = { version = "4", features = ["derive"] }` for CLI argument parsing.
2. **Local installation**: After `skillloom` builds and passes all workspace tests/lints, install the release binary to `~/.local/bin/skillloom` for immediate real-world dogfooding.
