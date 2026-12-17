# Spec: desktop-app

> Module id: `desktop-app` (see [CAPABILITY-MAP.md](./CAPABILITY-MAP.md))
> Depends on: `agent-registry`, `ssot-engine`, `package-lifecycle`, `auto-absorb`, `context-hygiene`

## Assumptions

1. **In-process Rust Core**: `apps/desktop/src-tauri` links directly against the 5 workspace core crates (zero CLI subprocess spawning), sharing the exact same `serde` JSON schemas as `skillloom --json`.
2. **Menubar / Tray Resident**: Closing the main window hides it to the system tray so the native OS filesystem watcher (`auto-absorb`) stays active in the background at minimal memory footprint; quitting is explicit via the tray menu or `Cmd+Q`.
3. **App settings persistence**: Desktop-specific preferences (watch policy `safe_notify` vs `auto_safe`, `debounce_ms`, `stale_days`, `heavy_token_threshold`, OS notification toggle, UI language `en` | `zh`) are stored atomically in `~/.config/skillloom/app-settings.json`.
4. **Package manager**: Uses `pnpm` (verified locally: `pnpm 11.22.0`, `node v26.14.0`) inside `apps/desktop/`.
5. **macOS first-class, cross-platform clean**: Uses standard Tauri 2 tray (`tray-icon` feature) and `tauri-plugin-notification` APIs that compile cleanly on macOS, Linux, and Windows.

---

## Objective

Build the **SkillLoom Desktop Menubar/Tray Application** (`apps/desktop`) with Tauri 2 + React/TypeScript + Tailwind CSS, giving users a fast, visual, resident guardian for all their AI agent skills:

1. **System Tray & Background Guardian**:
   - Starts `AbsorbService::start_watcher` automatically on app launch using persisted `AppSettings`.
   - Updates tray menu item (`Pending Intake (N)`) and emits Tauri events (`skillloom://watch-event`) to the UI in real time.
   - Fires native OS notifications when a newly installed skill or drift conflict is detected (clicking brings SkillLoom to front on the Intake Queue view).
   - Tray menu quick actions: `Open SkillLoom`, `Pending Intake (N)`, `Watch Policy: SafeNotify / AutoSafe`, `Run Sync`, `Quit`.
2. **Five Clean Views**:
   - **Matrix** *(home)*: Interactive `Skill × Agent` grid. Toggle `DedicatedDir` cells ON/OFF directly (links or detaches transactionally), see `Native` badges on `NativeHub`/`HubOnly` columns, search/filter skills, open a detail drawer (references, `AGENTS.md`/`settings.json` side-effect hits, update, archive, safe uninstall), and install new skills via modal (`Git` / `skills.sh` / local dir / `.skill` zip).
   - **Intake Queue** *(with live badge)*: Displays all pending reverse-absorb candidates (`NewSkill`, `IdenticalDuplicate`, `DriftConflict`) with an inline unified Diff viewer (`+`/`-` highlighted hunks) and one-click resolution buttons (`Absorb`, `Deduplicate`, `Overwrite Hub`, `Keep Hub`, `Keep Local Only`, `Mark Override`).
   - **Context Hygiene**: Per-agent startup token budget progress bars & reclaimable token callouts, sortable skill token/usage/staleness table (`STALE` / `HEAVY` badges), one-click `Archive`, and an **Archived Cold Storage** tab with one-click `Restore`.
   - **Doctor & History**: Live `DoctorReport` health diagnostics with `Sync` dry-run preview & apply, plus reversible transaction history with one-click `Undo` and `Prune Backups`.
   - **Settings**: Live watcher policy switch (`SafeNotify` vs `AutoSafe`), debounce duration, audit thresholds (`stale_days`, `heavy_token_threshold`), OS notifications toggle, and full 14-agent registry table.

---

## Tech Stack

- **Desktop Shell**: Tauri 2 (`tauri = "2"` with `tray-icon`, `tauri-build = "2"`, `tauri-plugin-notification = "2"`)
- **Frontend**: React 19 + TypeScript (strict) + Vite 6 + Tailwind CSS v4 + `lucide-react`
- **Testing**:
  - Rust: `cargo test` + `cargo clippy --workspace --all-targets -- -D warnings`
  - Frontend: `pnpm tsc --noEmit`, `pnpm test` (Vitest), `pnpm build`

---

## Commands

```bash
# Install frontend dependencies
pnpm --dir apps/desktop install

# Type-check, test, and build frontend
pnpm --dir apps/desktop run typecheck
pnpm --dir apps/desktop run test
pnpm --dir apps/desktop run build

# Check & test Rust workspace (including Tauri backend crate)
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --check

# Launch desktop app in dev mode (or build macOS .app bundle)
pnpm --dir apps/desktop run tauri dev
pnpm --dir apps/desktop run tauri build --debug
```

---

## Project Structure

```text
/Users/wym/dev/skillloom/
├── SPEC-desktop-app.md
└── apps/
    └── desktop/
        ├── package.json
        ├── tsconfig.json
        ├── vite.config.ts
        ├── index.html
        ├── src/
        │   ├── main.tsx
        │   ├── App.tsx                  # Shell layout, sidebar nav, tray/watch event listener
        │   ├── index.css                # Tailwind v4 theme & clean macOS styling
        │   ├── lib/
        │   │   ├── types.ts             # TS types mirroring Rust serde contracts 1:1
        │   │   └── api.ts               # Typed Tauri invoke wrapper + event listener
        │   ├── components/
        │   │   ├── Sidebar.tsx          # 5-tab nav with live intake badge & watch status pill
        │   │   ├── DiffViewer.tsx       # File-level & unified hunk (+/-) diff renderer
        │   │   ├── InstallModal.tsx     # Multi-source install dialog (skills.sh/Git/local/zip)
        │   │   └── SkillDrawer.tsx      # Detail panel: refs, side-effect hooks, archive, uninstall
        │   └── views/
        │       ├── MatrixView.tsx       # Interactive Skill × Agent toggle matrix
        │       ├── IntakeView.tsx       # Pending auto-absorb queue + inline diff & actions
        │       ├── HygieneView.tsx      # Per-agent token budgets, stale table & cold archive
        │       ├── DoctorHistoryView.tsx # Health diagnostics, sync preview & undo journal
        │       └── SettingsView.tsx     # Watcher policy, thresholds & agent registry overview
        └── src-tauri/
            ├── Cargo.toml               # Member of root Cargo workspace
            ├── build.rs
            ├── tauri.conf.json
            ├── capabilities/
            │   └── default.json         # Core + notification permissions
            ├── icons/                   # App icon + macOS template tray icon
            └── src/
                ├── main.rs
                ├── lib.rs               # Tauri builder, tray menu, hide-on-close, watcher bridge
                ├── settings.rs          # AppSettings atomic JSON persistence
                ├── state.rs             # Managed AppState (WatchHandle, active policy, mutex)
                └── commands.rs          # Thin #[tauri::command] IPC bridge to core crates
```

---

## Public Interface Contract (Tauri IPC Boundary)

All commands live in `apps/desktop/src-tauri/src/commands.rs` and serialize directly from the 5 core Rust crates:

- **Discovery & Status**: `get_agents(include_all: bool)`, `get_status()`, `run_doctor()`
- **Sync & Matrix Toggle**: `plan_sync(opts)`, `apply_sync(opts)`, `toggle_agent_skill(agent, skill, enabled)`
- **Package Lifecycle**: `install_skill(source, opts)`, `inspect_refs(skill)`, `uninstall_skill(skill, opts)`, `check_updates(skill?)`, `update_skill(skill)`, `promote_skill(agent, skill, to_dev, dev_root?)`
- **Auto-Absorb**: `scan_intake()`, `list_intake()`, `resolve_intake(id, decision)`
- **Context Hygiene**: `run_audit(opts)`, `archive_skill(skill)`, `list_archived()`, `restore_skill(skill)`
- **History & Undo**: `list_transactions()`, `undo_transaction(tx_id?)`, `prune_backups(keep_last)`
- **App Settings & Watcher**: `get_app_settings()`, `update_app_settings(settings)`

Event emitted from Rust backend to React frontend:
- `skillloom://watch-event` → serialized `WatchEvent` (`candidate_detected`, `auto_absorbed`, `candidate_cleared`, `watch_error`)

---

## Code Style

- Rust (`src-tauri`): inherits workspace lints (`clippy::all = "deny"`, `unwrap_used = "deny"`, `expect_used = "deny"`).
- TypeScript: `"strict": true`, zero `any`, clean pure functional React components with explicit error/toast feedback on every mutating IPC call.

---

## Testing Strategy

- **Rust backend unit tests** (`src-tauri/src/`):
  - `settings.rs`: default `AppSettings` and atomic save/load round-trip in `TempDir`.
  - `commands.rs` helper `toggle_agent_skill_core`: verifies enabling links a Hub skill to Claude and disabling detaches it cleanly in an isolated `TempDir`.
- **Frontend unit tests** (`apps/desktop/src/__tests__/`):
  - `DiffViewer` unified diff line classification & rendering tests.
  - `MatrixView` & `HygieneView` data formatting/filtering tests via Vitest.
- **Build verification**:
  - `pnpm --dir apps/desktop run build` produces clean Vite bundle (`dist/`).
  - `cargo clippy --workspace --all-targets -- -D warnings` passes cleanly including `apps/desktop/src-tauri`.

---

## Boundaries

- **Always**:
  - Keep all business logic inside the 5 core crates; `src-tauri` is strictly a thin IPC + tray + watcher-lifecycle bridge.
  - Hide main window to tray on close (`CloseRequested`) rather than killing the background watcher.
  - Run `pnpm typecheck`, `pnpm test`, `pnpm build`, `cargo test --workspace`, and `cargo clippy --workspace --all-targets -- -D warnings` before completion.
- **Ask first**:
  - Adding Tauri plugins beyond `tauri-plugin-notification` (e.g., `tauri-plugin-autostart` or `tauri-plugin-updater` for future releases).
- **Never**:
  - Mutate `/Users/wym` during automated tests.
  - Call `unwrap()` / `expect()` in `src-tauri` production code.

---

## Success Criteria

1. `pnpm --dir apps/desktop run typecheck && pnpm --dir apps/desktop run test && pnpm --dir apps/desktop run build` all pass with 0 errors.
2. `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` pass with 0 warnings across all 7 workspace crates (6 core/CLI crates + `skillloom-desktop`).
3. `cargo build -p skillloom-desktop` compiles cleanly with real tray icon, notification plugin, and embedded Vite frontend assets, ready to launch as a native macOS menubar app.

---

## Resolved Decisions (Approved)

1. **Dependencies**: Approved Tauri 2 (`tauri`, `tauri-build`, `tauri-plugin-notification`) on Rust and React 19 + TypeScript + Vite 6 + Tailwind CSS v4 + `lucide-react` + Vitest on frontend.
2. **macOS Dock behavior**: Show in both Menubar and Dock while the main window is open; closing the window hides it to the Menubar tray (switching activation policy cleanly so background watching stays unobtrusive).
3. **UI language**: Default to **English** with a built-in one-click **EN / 中文** language switcher persisted in `app-settings.json` (accessible from both Sidebar and Settings).
