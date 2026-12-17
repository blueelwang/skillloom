<div align="center">

# SkillLoom

**One Source of Truth for All Your AI Agent Skills.**

Weave scattered `SKILL.md` directories across Claude Code, Codex, Cursor, Qoder, CodeBuddy, Pi, Kiro, and more into a single clean hub — auto-absorb rogue installs, eliminate duplicate drift, and prune stale skills to keep your agents sharp and your prompt context lean.

**English** | [简体中文](./README.zh-CN.md)

[![CI](https://github.com/blueelwang/skillloom/actions/workflows/ci.yml/badge.svg)](https://github.com/blueelwang/skillloom/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/blueelwang/skillloom?color=4f46e5)](https://github.com/blueelwang/skillloom/releases/latest)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](./LICENSE)
[![Rust](https://img.shields.io/badge/Rust-2024%20Edition-orange.svg)](https://www.rust-lang.org/)
[![Desktop: Tauri 2](https://img.shields.io/badge/Desktop-Tauri%202%20%2B%20React-24C8DB.svg)](./apps/desktop)
[![Agents: 14 Built-in](https://img.shields.io/badge/Agents-14%20Built--in%20%2B%20TOML-6366F1.svg)](#supported-agents-14-built-in--custom-toml)

[Download](#download--install) · [Why SkillLoom](#why-skillloom) · [Visual Tour](#visual-tour) · [How It Differs](#how-skillloom-compares) · [Architecture](#architecture) · [Supported Agents](#supported-agents-14-built-in--custom-toml) · [CLI Reference](#everyday-cli-commands)

<br />

<img src="./docs/screenshots/matrix.png" alt="SkillLoom Skill × Agent Matrix" width="100%" />

</div>

---

## What Is SkillLoom?

**SkillLoom** is a lightweight, open-source **multi-agent skill manager & guardian** powered by a single shared Rust core — available both as a **~4 MB zero-dependency CLI** (`skillloom`) and a **native Tauri 2 desktop / menubar app** (with one-click **English / 中文** switching).

Instead of copying the same skills into 5 different hidden folders and hoping they stay in sync, SkillLoom centralizes everything into `~/.agents/skills`, respects how each agent discovers skills natively, watches your filesystem in real time for rogue installs or updates, and audits how many prompt tokens your skills silently consume on every session.

---

## Why SkillLoom?

If you use two or more AI coding agents on the same machine, your skill directories quickly degrade into chaos. Here is what SkillLoom solves out of the box:

| The Problem | What Happens Without SkillLoom | How SkillLoom Solves It |
|---|---|---|
| **Silent Version Drift** | The same skill is copied into `.claude/skills`, `.cursor/skills`, `.qoder/skills`, and `.codebuddy/skills`. You fix a bug in one; the others stay stale. | **Single Source of Truth (`~/.agents/skills`)** with per-skill symlinks (or SHA-256 tracked `Copy` mode) and automatic cleanup of redundant `NativeHub` shadows. |
| **Rogue Installs & In-Place Updates** | Installing a skill inside Agent A drops it straight into Agent A's private folder — recreating duplicates. Or an agent overwrites a skill in place. | **Real-Time Auto-Absorb Guardian** watches both agent folders *and* the Hub via native OS events (`FSEvents` / `inotify` / Win32), classifies changes (`NewSkill`, `IdenticalDuplicate`, `DriftConflict`), shows a unified diff, and propagates Hub updates to `Copy`-mode agents. |
| **Hidden Prompt Token Tax & Hallucinations** | Every active skill injects its metadata into every session's system prompt. Dozens of forgotten skills quietly burn thousands of tokens per turn and trigger false skill matches. | **Context Hygiene & Cold Archive** calculates per-agent startup token budgets (English + CJK aware), fuses agent usage logs to flag `STALE` and `HEAVY` skills, and lets you cold-archive unused skills (reclaiming 100% of tokens) and restore them anytime with links intact. |
| **Unsafe Uninstalls & Broken Hooks** | Deleting a shared skill leaves dangling symlinks in other agents, deletes your local Git source repo, or leaves dead hooks in `settings.json` / `AGENTS.md`. | **Ref-Counted Safe Uninstall & Undo Journal** separates `detach` from `uninstall`, refuses to delete referenced skills, never deletes `~/dev/skills/` repos, audits residual config hooks/markers, and records every change in a reversible `undo` journal. |

---

## Visual Tour

### 1. Interactive Skill × Agent Matrix

See every skill across every detected agent in one grid. Distinguish self-developed Git skills (`DEV` from `~/dev/skills/`) from third-party skills (`HUB`), toggle any skill on/off per agent with a click, inspect `Linked` / `Native` / `Copied` / `Override` states, and install new skills from Git, `owner/repo@skill`, local paths, or `.skill` archives.

<img src="./docs/screenshots/matrix.png" alt="SkillLoom Skill × Agent Matrix" width="100%" />

### 2. Auto-Absorb Intake Queue & Inline Diff Viewer

Installed or modified a skill directly inside Claude Code, Cursor, or WorkBuddy? SkillLoom detects it automatically after write-stability debouncing, compares it against your Hub via SHA-256 tree hashing, and surfaces a file-by-file unified diff when drift occurs. Choose **Overwrite Hub**, **Keep Hub**, or **Mark Override** without losing work.

<img src="./docs/screenshots/intake-diff.png" alt="SkillLoom Auto-Absorb Intake Queue with Unified Diff" width="100%" />

### 3. Context Hygiene & Per-Agent Token Budget

Stop paying a silent prompt tax on every turn. SkillLoom estimates startup token costs per agent, combines real usage signals (`~/.qoder/skill-usage.json`, `~/.codex/mention_usage.json`, and file activity) to highlight `STALE` and `HEAVY` skills, and lets you **Cold Archive** them in one click — reclaiming tokens immediately while keeping one-click **Restore** available forever.

<img src="./docs/screenshots/hygiene.png" alt="SkillLoom Context Hygiene & Per-Agent Token Budget" width="100%" />

### 4. SSOT Health Doctor & Reversible Undo Journal

Audit your entire local skill graph for broken symlinks, duplicate copies, or `NativeHub` shadows. Preview every sync plan before touching disk (`Preview Sync`), apply fixes cleanly, and roll back any past sync, archive, or absorb transaction with one click (`Undo`).

<img src="./docs/screenshots/doctor-history.png" alt="SkillLoom Doctor & Transaction History" width="100%" />

---

## How SkillLoom Compares

| Capability | Manual Symlinks | One-Shot CLI Installers (`npx skills`) | **SkillLoom** |
|---|:---:|:---:|:---:|
| Unified `~/.agents/skills` SSOT + `~/dev/skills` dual-source | Manual | Partial | **Built-in** |
| `NativeHub` awareness (zero duplicate context shadows) | No | Partial | **Built-in** |
| Real-time watcher catching installs done *inside* individual agents | No | No | **Built-in (SafeNotify & AutoSafe)** |
| File-level unified diff for drift conflicts | No | No | **Built-in (CLI + Desktop UI)** |
| Per-agent prompt token budget & stale skill Cold Archive / Restore | No | No | **Built-in** |
| Ref-counted safe uninstall + `AGENTS.md` / `settings.json` hook audit | No | No | **Built-in** |
| Durable transaction journal & one-click `undo` rollback | No | No | **Built-in** |
| Native Desktop / Menubar App + Zero-dependency CLI | No | CLI only | **Both (shared Rust core)** |

---

## Architecture

```text
  Self-Developed Sources                Third-Party / Git / Zip / skills.sh
   ~/dev/skills/<name> ──(symlink)──┐                   │
                                    ▼                   ▼
                           ┌──────────────────────────────────┐
                           │   Unified Hub: ~/.agents/skills  │
                           └────────────────┬─────────────────┘
                                            │
         ┌──────────────────────────────────┴──────────────────────────────────┐
         ▼                                                                     ▼
   NativeHub / HubOnly (auto-discovered, zero shadows)         DedicatedDir (per-skill symlink or Copy)
   • OpenAI Codex   • Qoder   • Antigravity                    • Claude Code   • Cursor      • Windsurf
   • Pi Agent       • DeepSeek Harness                         • CodeBuddy     • WorkBuddy   • Gemini CLI
                                                               • OpenCode      • Trae        • Kiro

   ▲ Live Guardian (FSEvents / inotify / Win32)
     • Scenario A: Watches agent dirs ──▶ Auto-Absorb new/drifted skills back into Hub
     • Scenario B: Watches Hub & dev sources ──▶ Auto-propagates in-place updates to Copy-mode agents
```

### Key Design Principles

- **Native-Hub Awareness**: Agents like Codex, Qoder, Antigravity, Pi, and DeepSeek Harness already scan `~/.agents/skills` natively. SkillLoom never drops redundant shadow links into their private directories (and detects existing shadows for safe cleanup).
- **Two-Way Update Compatibility**:
  - **Scenario A**: An agent installs a brand-new copy or modified copy into its own `skills/` directory → SkillLoom catches it in the Intake Queue (`SafeNotify` by default, or `AutoSafe` to absorb safe new/identical skills automatically while always pausing on drift).
  - **Scenario B**: An agent updates a symlinked skill in place (writing through the symlink straight into `~/.agents/skills/<skill>` or `~/dev/skills/<skill>`) → Symlinked agents see it instantly, and SkillLoom's Hub watcher automatically syncs `Copy`-mode agents so nothing falls behind.
- **Safe by Default**: Every mutating operation writes a JSON transaction journal with backups under `~/.config/skillloom/backups/`, making `skillloom undo` reliable and instantaneous.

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

Need an internal or newly released agent? Add or override any agent in `~/.config/skillloom/agents.toml`:

```toml
[[agents]]
id = "my-internal-agent"
display_name = "Internal Agent"
home_dir = "~/.my-agent"
discovery = "dedicated_dir" # or "native_hub" / "hub_only"
sync_mode = "symlink"       # or "copy"
```

---

## Download & Install

### Desktop App (Prebuilt Installers — No Rust Required)

Grab the latest native installer from [GitHub Releases](https://github.com/blueelwang/skillloom/releases/latest):

| Platform | Desktop App | CLI Binary |
|---|---|---|
| **macOS (Apple Silicon `arm64`)** | [SkillLoom_0.1.0_aarch64.dmg](https://github.com/blueelwang/skillloom/releases/download/v0.1.0/SkillLoom_0.1.0_aarch64.dmg) | [skillloom-v0.1.0-aarch64-apple-darwin.tar.gz](https://github.com/blueelwang/skillloom/releases/download/v0.1.0/skillloom-v0.1.0-aarch64-apple-darwin.tar.gz) |
| **macOS (Intel `x86_64`)** | [SkillLoom_0.1.0_x64.dmg](https://github.com/blueelwang/skillloom/releases/download/v0.1.0/SkillLoom_0.1.0_x64.dmg) | [skillloom-v0.1.0-x86_64-apple-darwin.tar.gz](https://github.com/blueelwang/skillloom/releases/download/v0.1.0/skillloom-v0.1.0-x86_64-apple-darwin.tar.gz) |
| **Windows (`x86_64`)** | [Setup.exe](https://github.com/blueelwang/skillloom/releases/download/v0.1.0/SkillLoom_0.1.0_x64-setup.exe) · [MSI](https://github.com/blueelwang/skillloom/releases/download/v0.1.0/SkillLoom_0.1.0_x64_en-US.msi) | [skillloom-v0.1.0-x86_64-pc-windows-msvc.zip](https://github.com/blueelwang/skillloom/releases/download/v0.1.0/skillloom-v0.1.0-x86_64-pc-windows-msvc.zip) |
| **Linux (`x86_64`)** | [AppImage](https://github.com/blueelwang/skillloom/releases/download/v0.1.0/SkillLoom_0.1.0_amd64.AppImage) · [DEB](https://github.com/blueelwang/skillloom/releases/download/v0.1.0/SkillLoom_0.1.0_amd64.deb) | [skillloom-v0.1.0-x86_64-unknown-linux-gnu.tar.gz](https://github.com/blueelwang/skillloom/releases/download/v0.1.0/skillloom-v0.1.0-x86_64-unknown-linux-gnu.tar.gz) |

> **macOS Gatekeeper Note**: Open-source builds are currently unsigned. After dragging `SkillLoom.app` to Applications, if macOS warns about an unidentified developer, run:
> ```bash
> xattr -cr /Applications/SkillLoom.app
> ```

### One-Line CLI Install (macOS & Linux)

```bash
curl -fsSL https://raw.githubusercontent.com/blueelwang/skillloom/main/install.sh | bash
```

### Build from Source (Rust 1.85+)

```bash
git clone git@github.com:blueelwang/skillloom.git
cd skillloom
cargo install --path crates/cli
```

### Run or Package the Desktop App from Source (Tauri 2 + React)

```bash
pnpm --dir apps/desktop install
pnpm --dir apps/desktop run tauri dev      # Run locally with live menubar tray + watcher
pnpm --dir apps/desktop run tauri build    # Build native .app / .dmg / installer
```

> **UI-Only Preview Mode (No Tauri Backend Needed):** Contributors can preview the Desktop UI in any browser with sanitized mock data:
> ```bash
> pnpm --dir apps/desktop run dev
> # Open http://localhost:1420/?demo=1 (supports &tab=matrix|intake|hygiene|doctor|settings&lang=en|zh)
> ```

---

## Everyday CLI Commands

```bash
# 1. Discover installed agents & inspect your skill health
skillloom agents
skillloom doctor
skillloom status

# 2. Audit startup prompt token budgets & cold-archive stale skills
skillloom audit
skillloom archive <stale-skill>      # Reclaim 100% startup tokens immediately
skillloom restore <stale-skill>      # Restore anytime with all original links intact

# 3. Install from Git, private repo, skills.sh shorthand, local dir, or .skill archive
skillloom install vercel-labs/agent-skills@find-skills --agents claude,cursor
skillloom install ~/dev/skills/git-workflow --link-dev --agents claude,codebuddy
skillloom install ./dist/my-skill.skill --agents claude

# 4. Safe ref-counted detach / uninstall + config side-effect audit
skillloom refs git-workflow          # Shows agent links + AGENTS.md / settings.json hooks
skillloom detach git-workflow --agents claude
skillloom uninstall my-skill --detach-all

# 5. Catch skills installed inside individual agents
skillloom absorb scan
skillloom absorb apply claude/new-skill --action absorb --also-link cursor
skillloom watch                      # SafeNotify real-time watcher
skillloom watch --auto               # AutoSafe (auto-absorbs new/dup, pauses on drift)

# 6. Preview/run SSOT sync, inspect diffs, or roll back any operation
skillloom sync --dry-run
skillloom sync --replace-copies --clean-shadows
skillloom diff my-skill --agent codebuddy
skillloom history
skillloom undo
```

> Every CLI command supports `--json` for scripting, CI pipelines, and agent automation (`watch --json` streams NDJSON events).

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

SkillLoom is organized as a modular Rust Cargo workspace + Tauri 2 desktop frontend so the CLI and Desktop App share **100% of the core engine**:

```text
skillloom/
├── crates/
│   ├── agent-registry/      # 14 built-in agent adapters + TOML overrides + filesystem detection
│   ├── ssot-engine/         # Manifest, SHA-256 tree hash, unified diff, journal/undo, doctor/status/sync
│   ├── package-lifecycle/   # Multi-source installer, Zip Slip defense, git updates, ref-counted uninstall, side-effect audit
│   ├── auto-absorb/         # Native OS watcher (notify), debounce, 3-way intake, Scenario A & B propagation
│   ├── context-hygiene/     # Prompt token budget estimator, agent usage parsers, cold archive & restore
│   └── cli/                 # Standalone `skillloom` single binary
├── apps/
│   └── desktop/             # Tauri 2 + React 19 + TypeScript + Tailwind CSS v4 menubar/desktop app (EN / 中文)
└── docs/
    └── screenshots/         # High-DPI screenshots used in documentation
```

---

## Development & Verification

```bash
# Rust workspace checks
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --check

# Desktop frontend checks
pnpm --dir apps/desktop run typecheck
pnpm --dir apps/desktop run test
pnpm --dir apps/desktop run build
```

---

## License

[MIT](./LICENSE) © 2026 blueelwang
