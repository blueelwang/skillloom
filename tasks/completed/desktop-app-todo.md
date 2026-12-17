# Tasks: desktop-app

> Plan: [tasks/plan.md](./plan.md) | Spec: [SPEC-desktop-app.md](../SPEC-desktop-app.md)

## Task 1: Scaffold `apps/desktop/src-tauri` & icons

**Description:** Generate valid app icons (PNG/ICO/ICNS + macOS tray template PNG), configure `tauri.conf.json`, `capabilities/default.json`, `build.rs`, and `apps/desktop/src-tauri/Cargo.toml`, and register it in the root Cargo workspace.

**Acceptance criteria:**
- [x] Valid PNG icons (`32x32.png`, `128x128.png`, `128x128@2x.png`, `icon.png`, `tray-icon.png`) exist for Tauri bundler
- [x] `tauri.conf.json` configures `frontendDist: "../dist"`, `devUrl: "http://localhost:1420"`, clean window sizing (`1120x740`, min `900x600`), and app identifier `dev.skillloom.desktop`

**Verification:**
- [x] Files exist and JSON validates cleanly

**Dependencies:** None

**Files likely touched:**
- `Cargo.toml`
- `apps/desktop/src-tauri/Cargo.toml`
- `apps/desktop/src-tauri/build.rs`
- `apps/desktop/src-tauri/tauri.conf.json`
- `apps/desktop/src-tauri/capabilities/default.json`
- `apps/desktop/src-tauri/icons/*`

**Estimated scope:** Medium

---

## Task 2: Tauri backend (`settings.rs`, `state.rs`, `commands.rs`, `lib.rs`, `main.rs`)

**Description:** Implement atomic `AppSettings` (with `language: "en" | "zh"`), managed `AppState` holding active `WatchHandle`, all 22 thin `#[tauri::command]` handlers (including `toggle_agent_skill` for one-click matrix linking/detaching), tray menu + macOS Dock/hide-on-close behavior, and background watcher → Tauri event + OS notification bridge.

**Acceptance criteria:**
- [x] `settings.rs` and `toggle_agent_skill_core` pass isolated `TempDir` unit tests
- [x] Zero `unwrap()` / `expect()` in production Rust code
- [x] Updating settings restarts the watcher cleanly with the new policy/debounce

**Verification:**
- [x] Tests pass: `cargo test -p skillloom-desktop`
- [x] Lint passes: `cargo clippy -p skillloom-desktop --all-targets -- -D warnings`

**Dependencies:** Task 1

**Files likely touched:**
- `apps/desktop/src-tauri/src/settings.rs`
- `apps/desktop/src-tauri/src/state.rs`
- `apps/desktop/src-tauri/src/commands.rs`
- `apps/desktop/src-tauri/src/lib.rs`
- `apps/desktop/src-tauri/src/main.rs`

**Estimated scope:** Medium (5 files)

---

## Task 3: Frontend scaffold, `types.ts`, `api.ts` & `i18n.ts` (`EN / 中文`)

**Description:** Set up `apps/desktop` with Vite 6, React 19, TypeScript (strict), Tailwind CSS v4, `lucide-react`, `@tauri-apps/api`, and Vitest; install via `pnpm`; implement strict TS types matching all Rust `serde` payloads, typed IPC client (`api.ts`), and full `EN / 中文` dictionary (`i18n.ts`).

**Acceptance criteria:**
- [x] `pnpm --dir apps/desktop install` succeeds cleanly
- [x] `types.ts` matches every Rust struct/enum serialized by `commands.rs` 1:1
- [x] `i18n.ts` covers every UI label cleanly in both `en` and `zh` with compile-time key checking

**Verification:**
- [x] Typecheck passes: `pnpm --dir apps/desktop run typecheck`

**Dependencies:** Task 2

**Files likely touched:**
- `apps/desktop/package.json`
- `apps/desktop/tsconfig.json`
- `apps/desktop/vite.config.ts`
- `apps/desktop/index.html`
- `apps/desktop/src/index.css`
- `apps/desktop/src/lib/types.ts`
- `apps/desktop/src/lib/api.ts`
- `apps/desktop/src/lib/i18n.ts`

**Estimated scope:** Medium

---

## Task 4: Shared UI components (`Sidebar`, `DiffViewer`, `InstallModal`, `SkillDrawer`)

**Description:** Build polished, clean, light/dark-ready shared components: `Sidebar` (5 tabs, pending intake badge, live watcher pill, EN/中文 quick switch), `DiffViewer` (color-coded unified `+`/`-` hunks & binary badges), `InstallModal` (multi-source install with agent checkboxes & `--link-dev`), and `SkillDrawer` (metadata, refs, `AGENTS.md`/`settings.json` side-effect hits, update, archive, safe uninstall).

**Acceptance criteria:**
- [x] Zero `any` types; clean keyboard/accessible controls
- [x] `DiffViewer` renders added/removed/modified files and unified hunks clearly

**Verification:**
- [x] Typecheck passes: `pnpm --dir apps/desktop run typecheck`

**Dependencies:** Task 3

**Files likely touched:**
- `apps/desktop/src/components/Sidebar.tsx`
- `apps/desktop/src/components/DiffViewer.tsx`
- `apps/desktop/src/components/InstallModal.tsx`
- `apps/desktop/src/components/SkillDrawer.tsx`

**Estimated scope:** Medium (4 files)

---

## Task 5: Five core views & `App.tsx` live event wiring

**Description:** Implement `MatrixView`, `IntakeView`, `HygieneView`, `DoctorHistoryView`, and `SettingsView`, and wire `App.tsx` with initial data load, live `skillloom://watch-event` subscription (auto-refreshing badge/queue & showing toast), and clean error banners.

**Acceptance criteria:**
- [x] Clicking a `DedicatedDir` cell in `MatrixView` toggles symlink/detach live and refreshes matrix
- [x] `IntakeView` shows inline `DiffViewer` for `DriftConflict` and executes all 6 resolution actions
- [x] `HygieneView` displays per-agent token budget bars, stale/heavy table, one-click `Archive`, and `Archived` restore tab
- [x] `DoctorHistoryView` shows health diagnostics, `Sync` dry-run/apply, and one-click `Undo`
- [x] `SettingsView` updates watcher policy, debounce, thresholds, notifications, and `EN / 中文` live

**Verification:**
- [x] Build succeeds: `pnpm --dir apps/desktop run build`

**Dependencies:** Task 4

**Files likely touched:**
- `apps/desktop/src/views/MatrixView.tsx`
- `apps/desktop/src/views/IntakeView.tsx`
- `apps/desktop/src/views/HygieneView.tsx`
- `apps/desktop/src/views/DoctorHistoryView.tsx`
- `apps/desktop/src/views/SettingsView.tsx`
- `apps/desktop/src/App.tsx`
- `apps/desktop/src/main.tsx`

**Estimated scope:** Medium

---

## Task 6: Frontend tests & full workspace verification gate

**Description:** Add Vitest tests covering `i18n` key parity (`en` vs `zh`) and `DiffViewer` / helper logic; run complete frontend + Rust verification (`typecheck`, `test`, `build`, `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`, and `cargo build -p skillloom-desktop`).

**Acceptance criteria:**
- [x] `pnpm --dir apps/desktop run typecheck && pnpm --dir apps/desktop run test && pnpm --dir apps/desktop run build` exit 0
- [x] `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`, and `cargo build -p skillloom-desktop` exit 0

**Verification:**
- [x] All commands above exit 0 with zero errors and zero warnings

**Dependencies:** Task 5

**Files likely touched:**
- `apps/desktop/src/__tests__/i18n.test.ts`
- `apps/desktop/src/__tests__/diff.test.ts`

**Estimated scope:** Small (2 files)

---

## Checkpoint: Stage 2 Complete (After Task 6)
- [x] All 3 Success Criteria in `SPEC-desktop-app.md` verified
- [x] Ready to launch & smoke-test live on macOS
