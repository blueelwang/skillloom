# SkillLoom

**Weave scattered AI agent skills into one source of truth — auto-absorb new installs, eliminate duplicate copies, and prune stale skills to keep your agents sharp and your context lean.**

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](./LICENSE)
[![Rust](https://img.shields.io/badge/Rust-2024%20Edition-orange.svg)](https://www.rust-lang.org/)

If you use multiple AI coding agents on the same machine — Claude Code, OpenAI Codex, Qoder, Cursor, CodeBuddy, WorkBuddy, Windsurf, Gemini CLI, Antigravity, Pi, Kiro, DeepSeek Harness — your `SKILL.md` folders quickly turn into a mess:

- **Silent version drift**: The same skill exists as 3–4 independent copies across `.claude/skills`, `.codex/skills`, `.qoder/skills`, and `.codebuddy/skills` — you edit one, the others go stale.
- **Rogue installs break your setup**: Installing a skill inside Agent A drops it straight into Agent A's private directory instead of `~/.agents/skills`, recreating duplicates all over again.
- **Hidden context token tax & routing noise**: Every loaded skill injects its description into every session's system prompt. Dozens of forgotten skills quietly burn thousands of tokens per turn and cause false skill triggers / hallucinations.
- **Unsafe uninstalls**: Deleting a shared skill leaves broken symlinks in other agents — or orphaned hooks in `settings.json` and `AGENTS.md` that fail on every turn.

**SkillLoom** solves all of these with a single **~4 MB zero-dependency Rust binary** (and a lightweight Tauri 2 menubar app in Stage 2 sharing the exact same Rust core).

---

## Key Capabilities

1. **Auto-Absorb Guardian (`watch` & `absorb`)**
   - Watches all installed agent `skills/` folders using native OS file events (macOS FSEvents / Linux inotify / Windows) with write-stability debouncing (`1500ms` default).
   - Automatically classifies any newly dropped skill into **3 states**: `NewSkill`, `IdenticalDuplicate`, or `DriftConflict` (with full file-level unified diff).
   - Supports **SafeNotify** (default: queue & notify for confirmation) and **AutoSafe** (auto-absorb new skills & dedup identical copies, while **always pausing on drift conflicts**).
2. **Native-Hub Awareness (No Duplicate Context)**
   - Understands which agents natively scan `~/.agents/skills` (`NativeHub` / `HubOnly`: Codex, Qoder, Antigravity, Pi, DeepSeek Harness) vs. which require per-skill symlinks (`DedicatedDir`: Claude Code, CodeBuddy, WorkBuddy, Cursor, Windsurf, Gemini CLI, OpenCode, Trae, Kiro).
   - Never creates redundant shadowing links inside `NativeHub` agents — and detects existing shadows for cleanup.
   - Supports `Copy` fallback mode with SHA-256 drift detection for environments where symlinks aren't supported.
3. **Context Hygiene: Prompt Token Budget & Cold Archive (`audit`, `archive`, `restore`)**
   - Estimates per-skill & per-agent startup prompt token costs (English + CJK aware).
   - Fuses real agent usage logs (e.g., `~/.qoder/skill-usage.json`, `~/.codex/mention_usage.json`) with file activity to surface **stale** and **heavy** skills.
   - **Cold-archive** unused skills (`skillloom archive <skill>`) to reclaim 100% of their prompt tokens immediately — restore anytime in one second (`skillloom restore <skill>`) with all previous agent symlinks intact.
4. **Ref-Counted Safe Uninstall & Config Side-Effect Audit (`refs`, `detach`, `uninstall`)**
   - Distinguishes `detach` (unbind one agent) from `uninstall` (refuses by default while other agents still reference the skill, preventing broken links).
   - **Never deletes** self-developed source repos mounted from `~/dev/skills/`.
   - Scans `AGENTS.md`, `CLAUDE.md`, `settings.json`, etc. to pinpoint residual `<!-- BEGIN skill -->` markers, hook commands, and hardcoded paths.
5. **Dual-Source Workflow & Transactional Rollback (`sync`, `promote`, `undo`)**
   - Keep self-developed skills in `~/dev/skills/` (Git-managed) mounted into `~/.agents/skills/` alongside third-party skills installed from Git / private repos / `owner/repo[@skill]` / `.skill` zip archives (with Zip Slip defense).
   - Every mutating operation runs inside a durable JSON transaction journal with automatic backups — roll back any mistake cleanly with `skillloom undo`.

---

## Architecture

```text
  Self-Developed Sources          Third-Party / Git / Zip / skills.sh
   ~/dev/skills/<name> ──(link)──┐                 │
                                 ▼                 ▼
                        ┌─────────────────────────────────┐
                        │  Unified Hub: ~/.agents/skills  │
                        └───────────────┬─────────────────┘
                                        │
        ┌───────────────────────────────┴───────────────────────────────┐
        ▼                                                               ▼
  NativeHub / HubOnly (auto-discovered, zero shadows)       DedicatedDir (per-skill symlinks / copy)
  • Codex   • Qoder   • Antigravity                         • Claude Code  • CodeBuddy  • WorkBuddy
  • Pi      • DeepSeek Harness                              • Cursor       • Windsurf   • Gemini CLI
                                                            • OpenCode     • Trae       • Kiro

  ▲ Background Watcher (FSEvents / inotify / Win32) watches agent dirs ──▶ Auto-Absorb back to Hub
```

---

## Supported Agents (14 Built-in + Custom TOML)

| Agent ID | Tool | Default Skills Dir | Discovery Mode |
|---|---|---|---|
| `claude` | Claude Code | `~/.claude/skills` (`$CLAUDE_CONFIG_DIR`) | `dedicated_dir` |
| `codex` | OpenAI Codex | `~/.codex/skills` (`$CODEX_HOME`) | `native_hub` |
| `qoder` | Qoder | `~/.qoder/skills` | `native_hub` |
| `codebuddy` | CodeBuddy | `~/.codebuddy/skills` | `dedicated_dir` |
| `workbuddy` | WorkBuddy | `~/.workbuddy/skills` | `dedicated_dir` |
| `cursor` | Cursor | `~/.cursor/skills` | `dedicated_dir` |
| `windsurf` | Windsurf | `~/.codeium/windsurf/skills` | `dedicated_dir` |
| `gemini` | Gemini CLI | `~/.gemini/config/skills` | `dedicated_dir` |
| `antigravity` | Antigravity | `~/.agents/skills` | `hub_only` |
| `opencode` | OpenCode | `~/.config/opencode/skills` | `dedicated_dir` |
| `trae` | Trae | `~/.trae/skills` | `dedicated_dir` |
| `pi` | Pi Coding Agent | `~/.pi/agent/skills` (`$PI_CODING_AGENT_DIR`) | `native_hub` |
| `kiro` | Kiro | `~/.kiro/skills` | `dedicated_dir` |
| `deepseek-harness` | DeepSeek Harness (`dsh`) | `~/.dsh/skills` | `native_hub` |

Add custom agents or override any built-in field in `~/.config/skillloom/agents.toml`:

```toml
[[agents]]
id = "my-internal-agent"
display_name = "Internal Agent"
home_dir = "~/.my-agent"
discovery = "dedicated_dir"
sync_mode = "symlink" # or "copy"
```

---

## Quick Start

### Build from Source (Rust 1.85+)

```bash
git clone git@github.com:blueelwang/skillloom.git
cd skillloom
cargo install --path crates/cli
```

### Desktop Menubar App (Tauri 2)

```bash
pnpm --dir apps/desktop install
pnpm --dir apps/desktop run tauri dev      # Run locally with live menubar tray
pnpm --dir apps/desktop run tauri build    # Package native .app / .dmg / installer
```

### Everyday Commands

```bash
# 1. Discover installed agents & inspect your current skill health
skillloom agents
skillloom doctor
skillloom status

# 2. Audit prompt token budgets & stale skills across all agents
skillloom audit
skillloom archive <stale-skill>      # Reclaim 100% startup tokens immediately
skillloom restore <stale-skill>      # Bring it back anytime with original links

# 3. Install from Git, private repo, skills.sh shorthand, local dir, or .skill archive
skillloom install vercel-labs/agent-skills@find-skills --agents claude,codebuddy
skillloom install ~/dev/skills/git-workflow --link-dev --agents claude,codebuddy
skillloom install ./dist/my-skill.skill --agents claude

# 4. Safe ref-counted detach / uninstall + config side-effect audit
skillloom refs git-workflow          # Shows agent links + AGENTS.md / settings.json hooks
skillloom detach git-workflow --agents claude
skillloom uninstall my-skill --detach-all

# 5. Catch skills installed inside individual agents
skillloom absorb scan
skillloom absorb apply claude/new-skill --action absorb --also-link codebuddy
skillloom watch                      # SafeNotify real-time watcher
skillloom watch --auto               # AutoSafe (auto-absorbs new/dup, pauses on drift)

# 6. Preview/run SSOT sync, inspect diffs, or roll back any operation
skillloom sync --dry-run
skillloom sync --replace-copies --clean-shadows
skillloom diff my-skill --agent codebuddy
skillloom history
skillloom undo
```

> Every command supports `--json` for scripting, CI pipelines, and agent automation (`watch --json` streams NDJSON events).

### Example Output: `skillloom audit`

```text
=== Per-Agent Startup Token Budget ===
AGENT             SKILLS   STARTUP TOKENS   STALE    RECLAIMABLE
------------------------------------------------------------------
codex                 28            ~3634      12          ~1356
antigravity           27            ~3486      12          ~1356
qoder                 27            ~3486      12          ~1356
codebuddy             23            ~2963      10          ~1121
claude                14            ~2097       2           ~346
```

---

## Workspace Layout

SkillLoom is built as a modular Rust Cargo workspace so the CLI and the upcoming Tauri desktop app share 100% of the core logic:

```text
crates/
├── agent-registry/      # 14 built-in agent adapters + TOML overrides + filesystem detection
├── ssot-engine/         # Declarative manifest, SHA-256 tree hash, unified diff, journal/undo, doctor/status/sync
├── package-lifecycle/   # Multi-source installer, Zip Slip defense, git ls-remote updates, ref-counted uninstall, side-effect audit
├── auto-absorb/         # Native OS file watcher (notify), write debounce, 3-way intake & resolution
├── context-hygiene/     # Prompt token budget estimator, agent usage parsers, cold archive & restore
└── cli/                 # Standalone `skillloom` single binary
```

---

## Roadmap

- [x] **Stage 1 (MVP Core + CLI)**
  - [x] `agent-registry` (14 built-in agents + extensible TOML)
  - [x] `ssot-engine` (SSOT manifest, symlink/copy sync, diff, doctor, status, transactional undo)
  - [x] `package-lifecycle` (Git / `skills.sh` / local / `.skill` zip install, updates, safe ref-counted uninstall, config side-effect audit)
  - [x] `auto-absorb` (real-time OS watcher, debounce, 3-way intake classification, SafeNotify & AutoSafe)
  - [x] `context-hygiene` (prompt token budget audit, stale detection, cold archive & restore)
  - [x] `cli` (single zero-dependency binary + `--json`)
- [x] **Stage 2 (Desktop Menubar / Tray App — Tauri 2 + React/TS)**
  - [x] Background resident tray watcher with native OS notifications for one-click absorb
  - [x] Visual Skill × Agent toggle matrix
  - [x] Inline drift conflict Diff viewer
  - [x] Token budget dashboard & one-click stale skill archiver
  - [x] Transaction history & one-click rollback UI
  - [x] Built-in one-click EN / 中文 interface switcher

---

## Development

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --check
```

## License

[MIT](./LICENSE) © 2026 blueelwang
