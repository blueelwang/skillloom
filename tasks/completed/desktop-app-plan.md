# Implementation Plan: desktop-app

> Module: `desktop-app` ([SPEC-desktop-app.md](../SPEC-desktop-app.md))
> Task list target: [tasks/todo.md](./todo.md)

## Overview

Implement `apps/desktop` — the Tauri 2 + React 19 + TypeScript + Tailwind CSS v4 menubar/tray desktop application linked directly in-process to all 5 core Rust crates (`agent-registry`, `ssot-engine`, `package-lifecycle`, `auto-absorb`, `context-hygiene`). Includes system tray residency (show in Dock + Menubar when open, hide to Menubar on close), live OS file watcher + native OS notifications, built-in **EN / 中文** switcher, and all 5 focused views (Matrix, Intake Queue with Diff Viewer, Context Hygiene, Doctor & History, Settings).

## Architecture Decisions

- **In-process workspace crate (`apps/desktop/src-tauri`)**: Added as a member of root `Cargo.toml` so `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` continuously guard the desktop backend alongside the 6 existing crates.
- **Minimal custom i18n dictionary (`src/lib/i18n.ts`)**: Zero extra runtime i18n bundle weight — strongly typed `en` / `zh` dictionary keyed cleanly, persisted via `AppSettings.language` (`"en" | "zh"`), toggleable in one click from Sidebar or Settings.
- **Tauri tray + macOS activation policy**: On macOS, showing the main window restores `ActivationPolicy::Regular` (Dock + Menubar); closing hides the window and switches to `ActivationPolicy::Accessory` (Menubar-only resident daemon) while keeping `AbsorbWatcher` alive.
- **Clean icon assets**: Generate crisp programmatic PNG/ICNS/ICO icons (including monochrome macOS template tray icon) under `apps/desktop/src-tauri/icons/` so Tauri builds out of the box with zero external design blockers.

## Task List

### Phase 1: Tauri 2 Backend & Workspace Integration
- [x] Task 1: Generate app & tray icons, scaffold `apps/desktop/src-tauri` (`Cargo.toml`, `tauri.conf.json`, `capabilities/default.json`, `build.rs`), and add to root workspace
- [x] Task 2: Implement `settings.rs` (`AppSettings` atomic JSON), `state.rs` (managed `WatchHandle` lifecycle), `commands.rs` (all Tauri IPC commands + `toggle_agent_skill` unit tests), and `lib.rs` (tray menu, Dock/hide-on-close, OS notifications)

### Checkpoint: Backend Ready
- [x] `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` pass (with placeholder `dist/` or after Phase 2 frontend build)

### Phase 2: Frontend Shell, IPC Layer & i18n
- [x] Task 3: Scaffold `apps/desktop` (`package.json`, Vite 6, React 19, Tailwind v4, Vitest), install deps via `pnpm`, and implement `lib/types.ts`, `lib/api.ts`, and `lib/i18n.ts` (`EN / 中文`)
- [x] Task 4: Build shared components (`Sidebar.tsx`, `DiffViewer.tsx`, `InstallModal.tsx`, `SkillDrawer.tsx`)

### Phase 3: Five Views, Tests & Full Verification
- [x] Task 5: Implement all 5 views (`MatrixView`, `IntakeView`, `HygieneView`, `DoctorHistoryView`, `SettingsView`) and wire `App.tsx` with live `skillloom://watch-event` subscription & toasts
- [x] Task 6: Add Vitest unit tests (`DiffViewer`, `i18n`, view helpers), run full frontend + Rust workspace gates (`typecheck`, `test`, `build`, `cargo test --workspace`, `cargo clippy`, `cargo fmt --check`, and `cargo build -p skillloom-desktop`)

### Checkpoint: Stage 2 Complete
- [x] All 3 Success Criteria in `SPEC-desktop-app.md` verified
- [x] Ready for user to launch & test live on macOS!
