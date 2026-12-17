# Capability Map: skillloom

**skillloom** — Open-source Multi-Agent Skill SSOT Manager & Guardian (Rust Core + CLI + Tauri 2 Menubar/Tray App).

## Modules

| Module id | Responsibility | Depends on |
|---|---|---|
| `agent-registry` | Built-in and user-extensible AI agent adapter registry: path auto-detection, native hub (`~/.agents/skills`) awareness, symlink capability, private ignore rules, and related config paths (`AGENTS.md`, `settings.json`, etc.) | — |
| `ssot-engine` | Declarative manifest management, Hub + Dev dual-source mounting, per-skill symlink / fallback copy sync, transactional backup & `undo` rollback, `doctor` diagnostics (duplicates, shadows, broken links, content drift), and file-level diff | `agent-registry` |
| `package-lifecycle` | Multi-source install (`skills.sh`, arbitrary Git/private repos, local paths, `.skill`/`.zip`), update checks, ref-counted safe uninstall (`detach` vs `uninstall`), and side-effect auditing (`AGENTS.md` / hooks path checks) | `ssot-engine` |
| `auto-absorb` | Cross-platform filesystem watcher (FSEvents / inotify / Win32) with write-stability debounce, 3-way intake classification (new skill intake, identical dedup, drift conflict), safe-mode confirmation queue, and optional auto-absorb mode | `ssot-engine` |
| `context-hygiene` | Prompt token budget auditing per skill & per agent, multi-agent usage signal fusion (e.g., Qoder `skill-usage.json`, Codex `mention_usage.json`) for stale skill detection, and reversible cold-archive / restore to reclaim context tokens | `package-lifecycle` |
| `cli` | Standalone single-binary CLI (`doctor`, `status`, `sync`, `install`, `uninstall`, `absorb`, `watch`, `audit`, `archive`, `restore`, `undo`, `promote`) with human-readable and `--json` outputs | `package-lifecycle`, `auto-absorb`, `context-hygiene` |
| `desktop-app` | Tauri 2 menubar/tray resident app + React/TypeScript UI: background watch daemon, OS notifications for one-click absorb, Skill × Agent matrix toggles, visual drift diff viewer, token budget & stale cleanup panel, rollback history, and settings | `package-lifecycle`, `auto-absorb`, `context-hygiene` |

## Build Order

- **Stage 1 (MVP Core + CLI)**: `agent-registry` → `ssot-engine` → `package-lifecycle`, `auto-absorb` → `context-hygiene` → `cli`
- **Stage 2 (Desktop Menubar App)**: `desktop-app`

## Spec Index

- `agent-registry` → [SPEC-agent-registry.md](./SPEC-agent-registry.md)
- `ssot-engine` → [SPEC-ssot-engine.md](./SPEC-ssot-engine.md)
- `package-lifecycle` → [SPEC-package-lifecycle.md](./SPEC-package-lifecycle.md)
- `auto-absorb` → [SPEC-auto-absorb.md](./SPEC-auto-absorb.md)
- `context-hygiene` → [SPEC-context-hygiene.md](./SPEC-context-hygiene.md)
- `cli` → [SPEC-cli.md](./SPEC-cli.md)
- `desktop-app` → [SPEC-desktop-app.md](./SPEC-desktop-app.md)
