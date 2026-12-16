# Implementation Plan: package-lifecycle

> Module: `package-lifecycle` ([SPEC-package-lifecycle.md](../SPEC-package-lifecycle.md))
> Task list target: [tasks/todo.md](./todo.md)

## Overview

Implement `crates/package-lifecycle` (`skillloom-package-lifecycle`) on top of `skillloom-ssot-engine` and `skillloom-agent-registry`. It delivers multi-source skill installation (local dir, `.skill`/`.zip` archive, arbitrary Git/private repos, `skills.sh` shorthand), lockfile provenance tracking (`~/.config/skillloom/lock.toml`), lightweight remote update checks (`git ls-remote`) + reversible updates, ref-counted safe `detach` & `uninstall` (protecting `dev_sources` and backing up Hub copies for `undo`), and read-only config side-effect auditing (`AGENTS.md`, `CLAUDE.md`, `settings.json`).

## Architecture Decisions

- **Reuse `SsotEngine`'s `JournalStore` for every mutation**: Installs, updates, detaches, and uninstalls all record reversible actions (`CopiedDir`, `BackedUpDir`, `CreatedSymlink`, `RemovedSymlink`, `UpdatedManifest`) so `engine.undo()` works uniformly across every lifecycle command.
- **Lockfile updates alongside manifest**: `lock.toml` uses the same atomic write mechanism (`tmp` + `rename`) and records `source`, `subdir`, `git_ref`, `commit_sha`, `content_hash`, `installed_at`, and `updated_at`.
- **Safe `git` subprocess wrapper**: Always executes `git` with argument slices (`GIT_TERMINAL_PROMPT=0`), never shell interpolation. Shallow clones (`--depth 1`) keep installs fast while full ref checkout falls back gracefully when a specific commit SHA is requested.
- **Staging-first installs**: All archive extractions and Git clones happen inside a `tempfile::TempDir` staging folder; validation (`SKILL.md` discovery & conflict checks) completes before a single byte touches `~/.agents/skills/`.
- **Zip Slip defense**: Every zip entry is validated through `ZipFile::enclosed_name()`; any entry with `..` or absolute path fails immediately with `LifecycleError::UnsafeArchivePath`.

## Dependency Graph

```text
Task 1: Workspace `zip` dep + error.rs + lockfile.rs
        │
        ├── Task 2: source.rs (InstallSource parser & discovery) + archive.rs (safe zip)
        │       │
        │       └── Task 5: installer.rs (install, check_updates, update) + lib.rs
        │
        └── Task 3: side_effects.rs (AGENTS.md / settings.json scanner)
                │
                └── Task 4: uninstall.rs (inspect_references, detach, safe uninstall)
                        │
                        └── Task 6: Offline integration tests & full workspace gate
```

## Task List

### Phase 1: Foundation
- [x] Task 1: Add `zip` workspace dep, scaffold `crates/package-lifecycle`, implement `error.rs` & `lockfile.rs`
- [x] Task 2: Implement `source.rs` (`InstallSource` parser + multi-skill discovery) & `archive.rs` (Zip Slip safe extraction)

### Checkpoint: Foundation
- [x] Source parsing, lockfile round-trip, and Zip Slip rejection tests pass; `clippy` clean

### Phase 2: Side-Effects & Safe Uninstall
- [x] Task 3: Implement read-only `side_effects.rs` scanner (`MarkerBlock`, `HookCommand`, `PathReference`)
- [x] Task 4: Implement `uninstall.rs` (`inspect_references`, `detach`, ref-counted transactional `uninstall`)

### Checkpoint: Uninstall & Audit
- [x] Reference inspection, safe uninstall refusal/detach_all, `dev_sources` protection, and side-effect audit tests pass

### Phase 3: Installer, Updater & Integration
- [x] Task 5: Implement `installer.rs` (`install`, `check_updates`, `update`) and `PackageManager` facade (`lib.rs`)
- [x] Task 6: Write offline integration test suite (`tests/lifecycle_integration.rs`) and pass full workspace gate

### Checkpoint: Complete
- [x] All 5 Success Criteria in `SPEC-package-lifecycle.md` verified
- [x] Ready for human review before moving to `SPEC-auto-absorb.md`

## Risks and Mitigations

| Risk | Impact | Mitigation |
|---|---|---|
| Malicious `.skill`/`.zip` writing outside staging directory | High | Strictly validate every entry via `enclosed_name()` and reject symlinks/traversal entries |
| Uninstalling a skill leaves broken symlinks in other agents | High | `inspect_references` checks both manifest declarations and live symlinks; `uninstall` refuses unless `detach_all`/`force` |
| Uninstalling a `dev_source` deletes developer's source repo | High | Explicitly branch on `manifest.dev_sources.contains_key(skill)` — only unlink Hub mount, never touch `~/dev/skills/` |
| `git` hanging on private repo password prompt | Med | Always set `GIT_TERMINAL_PROMPT=0` on every `git` subprocess |

## Open Questions

- None (all decisions approved and recorded in `SPEC-package-lifecycle.md`).
