# Spec: context-hygiene

> Module id: `context-hygiene` (see [CAPABILITY-MAP.md](./CAPABILITY-MAP.md))
> Depends on: `package-lifecycle` ([SPEC-package-lifecycle.md](./SPEC-package-lifecycle.md)), `ssot-engine`, `agent-registry`

## Assumptions

1. **Zero new third-party dependencies**: Token estimation uses a fast, deterministic CJK + Latin BPE heuristic (no multi-megabyte `tiktoken` vocab tables needed), keeping the release binary tiny (~4 MB) and startup instant (<10ms).
2. **Cold archive storage location**: Archived skills live under `<config_dir>/archived-skills/<skill>/` with metadata `<config_dir>/archived-skills/<skill>.meta.json` (default `~/.config/skillloom/archived-skills/`).
3. **`dev_sources` protection on archive**: Archiving a skill mounted from `~/dev/skills/<name>` ONLY detaches agent links and unmounts the Hub symlink while recording `dev_source_path` in `.meta.json` — the developer's source directory in `~/dev/skills/` is NEVER moved or deleted, and `restore` re-mounts the symlink cleanly.
4. **Usage signal parsing is best-effort and read-only**: Reads native agent usage logs when present (`~/.qoder/skill-usage.json`, `~/.codex/mention_usage.json`) without failing if a file is missing or its schema evolves; falls back cleanly to `SKILL.md` mtime + `lock.toml` `installed_at`.
5. **Reversible via both `restore` AND `undo`**: Both `archive` and `restore` execute through `JournalStore`, so users can reverse immediately via `skillloom undo` or bring a cold-archived skill back months later via `skillloom restore <skill>`.

---

## Objective

Eliminate **Context Budget Bloat** and **Routing Noise / Hallucinations** caused by accumulating unused or overly verbose skills across AI coding agents (`crates/context-hygiene`), plus expose `audit`, `archive`, and `restore` in `skillloom` CLI:

1. **Prompt Token Budget Estimator (`tokens.rs`)**:
   - Estimates two metrics per skill from `SKILL.md`:
     - `startup_tokens`: tokens injected into EVERY session/turn for skill discovery (`name` + `description` + ~12 tokens list framing; ASCII chars / 4 + CJK/non-ASCII chars × 0.7).
     - `full_tokens`: total tokens of `SKILL.md` when triggered.
   - Aggregates **per-agent total startup token budget** (`AgentTokenBudget`), including how many tokens come from `stale` skills (immediate reclaimable savings!).
   - Flags `is_heavy` when `startup_tokens >= heavy_token_threshold` (default `200`).
2. **Multi-Agent Usage Collector & Stale Detector (`usage.rs`, `audit.rs`)**:
   - Reads native agent usage records:
     - **Qoder**: `<qoder_home>/skill-usage.json` (`{ "<skill>": { "usageCount": N, "lastUsedAt": epoch_ms } }`).
     - **Codex**: `<codex_home>/mention_usage.json` (`["/path/to/skills/<skill>/SKILL.md", ...]`, using file mtime as `last_used_at`).
   - Merges usage counts & latest `last_used_at` per skill, falling back to `SKILL.md` mtime / `lock.toml` `installed_at` for `inactive_days`.
   - Marks a skill `is_stale = true` when `inactive_days >= stale_days` (default `30` days).
   - Computes `reclaimable_tokens` per agent if all stale skills were archived/detached.
3. **Cold Archive & Instant Restore (`archive.rs`)**:
   - `archive(skill)`: detaches all `DedicatedDir` agent links, moves Hub skill dir into `archived-skills/<skill>/` (or unmounts Hub symlink if `dev_source`), saves `.meta.json` (previous `dedicated_agents`, `dev_source_path`, `locked_entry`, `archived_at`), and updates `manifest.toml` + `lock.toml` inside a single `JournalStore` transaction.
   - `list_archived()`: lists all cold-archived skills with their archived timestamp, previously attached agents, and saved startup tokens.
   - `restore(skill)`: moves `archived-skills/<skill>/` back to Hub (or re-mounts `dev_source` symlink), restores previous `DedicatedDir` agent links, `manifest.toml`, and `lock.toml` inside a single `JournalStore` transaction.
4. **CLI Integration (`crates/cli`)**:
   - `skillloom audit [--stale-days 30] [--heavy-tokens 200] [--json]`
   - `skillloom archive <skill> [--json]` / `skillloom archive --list [--json]`
   - `skillloom restore <skill> [--json]`

---

## Tech Stack

- **Language**: Rust (Edition 2024, MSRV `1.85+`)
- **Crate**: `crates/context-hygiene` (`skillloom-context-hygiene`)
- **Workspace Dependencies**: Zero new external crates — reuses existing `skillloom-agent-registry`, `skillloom-ssot-engine`, `skillloom-package-lifecycle`, `chrono`, `serde`, `serde_json`, `thiserror`, `toml`.

---

## Commands

```bash
# Test context-hygiene crate
cargo test -p skillloom-context-hygiene -- --nocapture

# Full workspace test, lint & format gate
cargo test --workspace -- --nocapture
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --check

# Re-install updated skillloom CLI & test read-only audit on local machine
cargo build --release -p skillloom-cli
install -m 755 target/release/skillloom ~/.local/bin/skillloom
skillloom audit
```

---

## Project Structure

```text
/Users/wym/dev/skillloom/
├── SPEC-context-hygiene.md
└── crates/
    └── context-hygiene/
        ├── Cargo.toml
        ├── src/
        │   ├── lib.rs         # HygieneService facade & exports
        │   ├── error.rs       # HygieneError (thiserror)
        │   ├── tokens.rs      # Mixed English/CJK token estimator
        │   ├── usage.rs       # Native agent usage log parsers (Qoder, Codex)
        │   ├── audit.rs       # HygieneAuditReport, SkillHygieneEntry, AgentTokenBudget
        │   └── archive.rs     # Transactional archive(), list_archived(), restore()
        └── tests/
            └── hygiene_integration.rs
```

---

## Public Interface Contract (Boundary)

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditOptions {
    pub stale_days: u64,            // default: 30
    pub heavy_token_threshold: u64, // default: 200
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillUsageSummary {
    pub total_uses: u64,
    pub last_used_at: Option<DateTime<Utc>>,
    pub sources: Vec<AgentId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillHygieneEntry {
    pub skill: SkillName,
    pub is_dev_source: bool,
    pub startup_tokens: u64,
    pub full_tokens: u64,
    pub is_heavy: bool,
    pub usage: SkillUsageSummary,
    pub last_activity_at: Option<DateTime<Utc>>,
    pub inactive_days: u64,
    pub is_stale: bool,
    pub active_agents: Vec<AgentId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentTokenBudget {
    pub agent: AgentId,
    pub loaded_skill_count: usize,
    pub total_startup_tokens: u64,
    pub stale_skill_count: usize,
    pub reclaimable_tokens: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HygieneAuditReport {
    pub options: AuditOptions,
    pub total_hub_skills: usize,
    pub stale_skill_count: usize,
    pub heavy_skill_count: usize,
    pub agent_budgets: Vec<AgentTokenBudget>,
    pub skills: Vec<SkillHygieneEntry>, // sorted by startup_tokens desc
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchivedSkillMeta {
    pub skill: SkillName,
    pub archived_at: DateTime<Utc>,
    pub startup_tokens: u64,
    pub previous_agents: Vec<AgentId>,
    pub dev_source_path: Option<PathBuf>,
    pub locked_entry: Option<LockedSkill>,
}
```

### Core `HygieneService` Methods

```rust
impl HygieneService {
    pub fn new(pm: PackageManager) -> Self;
    pub fn audit(&self, opts: AuditOptions) -> Result<HygieneAuditReport, HygieneError>;
    pub fn archive(&self, skill: &SkillName) -> Result<ArchiveResult, HygieneError>;
    pub fn list_archived(&self) -> Result<Vec<ArchivedSkillMeta>, HygieneError>;
    pub fn restore(&self, skill: &SkillName) -> Result<RestoreResult, HygieneError>;
}
```

---

## Code Style

- Inherit workspace lints (`clippy::all = "deny"`, `unwrap_used = "deny"`, `expect_used = "deny"`).
- All usage-file parsing is strictly read-only and skips malformed/unknown entries gracefully (never fails an audit because an agent upgraded its JSON format).

---

## Testing Strategy

- **Framework**: Unit tests + integration tests in `crates/context-hygiene/tests/hygiene_integration.rs` + CLI binary tests in `crates/cli/tests/cli_integration.rs`.
- **Key Test Scenarios**:
  1. **Token estimation**: English-only, Chinese-only, and mixed frontmatter produce realistic positive token estimates; heavy descriptions trigger `is_heavy = true`.
  2. **Usage parsing & staleness**: Qoder `skill-usage.json` (recent vs 60 days old) + Codex `mention_usage.json` accurately classify active vs stale skills and compute per-agent `reclaimable_tokens`.
  3. **Archive & Restore (Hub skill)**: `archive` detaches Claude, moves Hub skill to `archived-skills/`, shrinks `audit` token budget to 0; `restore` brings skill back to Hub AND restores Claude symlink & `lock.toml`!
  4. **Archive & Restore (`dev_source`)**: `archive` unmounts Hub symlink + detaches Claude without touching `~/dev/skills/<name>`; `restore` re-mounts Hub symlink & Claude symlink!
  5. **CLI commands**: `skillloom audit --json`, `skillloom archive <skill>`, `skillloom archive --list`, `skillloom restore <skill>` verified end-to-end.

---

## Boundaries

- **Always**:
  - Keep `audit` strictly read-only.
  - Execute `archive` and `restore` through `JournalStore` transactions.
  - Protect `dev_sources` source directories from ever being moved or deleted on `archive`.
- **Ask first**:
  - Adding any new external crate dependency (none required for this module).
- **Never**:
  - Auto-archive or auto-delete stale skills without explicit user invocation.

---

## Success Criteria

1. `cargo test --workspace` passes all unit and integration tests across all 6 crates with 0 failures.
2. `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --check` pass with 0 warnings.
3. Running read-only `skillloom audit` on the user's real machine displays real per-agent startup token budgets, parses real `~/.qoder/skill-usage.json` & `~/.codex/mention_usage.json`, and identifies stale/heavy skills accurately!

---

## Resolved Decisions (Approved)

1. **Default thresholds**: `stale_days = 30` and `heavy_token_threshold = 200` (both configurable via CLI flags and future Desktop App settings).
2. **Fallback for unlogged skills**: When a skill has no native usage entries in Qoder/Codex logs, fall back to `SKILL.md` mtime / `lock.toml` `installed_at` so newly installed skills are never falsely flagged as stale.
