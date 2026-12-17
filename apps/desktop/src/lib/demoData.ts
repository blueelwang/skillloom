import type {
  AppSettings,
  ArchivedSkillMeta,
  DetectedAgent,
  DoctorReport,
  HygieneAuditReport,
  IntakeCandidate,
  SkillMatrix,
  SkillReferences,
  TransactionSummary,
} from "./types";

export const DEMO_AGENTS: DetectedAgent[] = [
  {
    spec: {
      id: "claude",
      display_name: "Claude Code",
      home_dir: "~/.claude",
      probe_dirs: [],
      skills_dir: "~/.claude/skills",
      discovery: "dedicated_dir",
      sync_mode: "symlink",
      ignore_patterns: [],
      config_refs: ["~/.claude/CLAUDE.md", "~/.claude/settings.json"],
      is_builtin: true,
    },
    home_exists: true,
    skills_dir_exists: true,
  },
  {
    spec: {
      id: "codex",
      display_name: "OpenAI Codex",
      home_dir: "~/.codex",
      probe_dirs: [],
      skills_dir: "~/.codex/skills",
      discovery: "native_hub",
      sync_mode: "symlink",
      ignore_patterns: [".system"],
      config_refs: ["~/.codex/AGENTS.md"],
      is_builtin: true,
    },
    home_exists: true,
    skills_dir_exists: true,
  },
  {
    spec: {
      id: "cursor",
      display_name: "Cursor",
      home_dir: "~/.cursor",
      probe_dirs: [],
      skills_dir: "~/.cursor/skills",
      discovery: "dedicated_dir",
      sync_mode: "symlink",
      ignore_patterns: [],
      config_refs: ["~/.cursor/rules"],
      is_builtin: true,
    },
    home_exists: true,
    skills_dir_exists: true,
  },
  {
    spec: {
      id: "qoder",
      display_name: "Qoder",
      home_dir: "~/.qoder",
      probe_dirs: [],
      skills_dir: "~/.qoder/skills",
      discovery: "native_hub",
      sync_mode: "symlink",
      ignore_patterns: [],
      config_refs: ["~/.qoder/AGENTS.md"],
      is_builtin: true,
    },
    home_exists: true,
    skills_dir_exists: true,
  },
  {
    spec: {
      id: "codebuddy",
      display_name: "CodeBuddy",
      home_dir: "~/.codebuddy",
      probe_dirs: [],
      skills_dir: "~/.codebuddy/skills",
      discovery: "dedicated_dir",
      sync_mode: "symlink",
      ignore_patterns: [],
      config_refs: ["~/.codebuddy/AGENTS.md"],
      is_builtin: true,
    },
    home_exists: true,
    skills_dir_exists: true,
  },
  {
    spec: {
      id: "pi",
      display_name: "Pi Agent",
      home_dir: "~/.pi/agent",
      probe_dirs: [],
      skills_dir: "~/.pi/agent/skills",
      discovery: "native_hub",
      sync_mode: "symlink",
      ignore_patterns: [],
      config_refs: ["~/.pi/agent/AGENTS.md"],
      is_builtin: true,
    },
    home_exists: true,
    skills_dir_exists: true,
  },
  {
    spec: {
      id: "kiro",
      display_name: "Kiro",
      home_dir: "~/.kiro",
      probe_dirs: [],
      skills_dir: "~/.kiro/skills",
      discovery: "dedicated_dir",
      sync_mode: "copy",
      ignore_patterns: [],
      config_refs: ["~/.kiro/steering"],
      is_builtin: true,
    },
    home_exists: true,
    skills_dir_exists: true,
  },
];

export const DEMO_MATRIX: SkillMatrix = {
  agents: ["claude", "codex", "cursor", "qoder", "codebuddy", "pi", "kiro"],
  rows: [
    {
      skill: "git-workflow",
      source: "dev",
      metadata: {
        name: "git-workflow",
        description:
          "Safe multi-agent Git workflow preventing branch conflicts, force pushes, and noisy diffs.",
        has_skill_md: true,
      },
      cells: {
        claude: "linked",
        codex: "native",
        cursor: "linked",
        qoder: "native",
        codebuddy: "linked",
        pi: "native",
        kiro: "copied",
      },
    },
    {
      skill: "sql-schema-linter",
      source: "dev",
      metadata: {
        name: "sql-schema-linter",
        description:
          "Validates MySQL/Postgres DDL naming conventions, indexes, and migration safety rules.",
        has_skill_md: true,
      },
      cells: {
        claude: "linked",
        codex: "native",
        cursor: "linked",
        qoder: "native",
        codebuddy: "absent",
        pi: "native",
        kiro: "copied",
      },
    },
    {
      skill: "code-review-and-quality",
      source: "hub",
      metadata: {
        name: "code-review-and-quality",
        description:
          "Multi-axis code review checklist covering correctness, edge cases, and security.",
        has_skill_md: true,
      },
      cells: {
        claude: "linked",
        codex: "native",
        cursor: "linked",
        qoder: "native",
        codebuddy: "linked",
        pi: "native",
        kiro: "absent",
      },
    },
    {
      skill: "spec-driven-development",
      source: "hub",
      metadata: {
        name: "spec-driven-development",
        description:
          "Structured Specify -> Plan -> Tasks -> Implement gated workflow before coding.",
        has_skill_md: true,
      },
      cells: {
        claude: "linked",
        codex: "native",
        cursor: "absent",
        qoder: "native",
        codebuddy: "linked",
        pi: "native",
        kiro: "absent",
      },
    },
    {
      skill: "test-driven-development",
      source: "hub",
      metadata: {
        name: "test-driven-development",
        description:
          "Red-Green-Refactor loop and Prove-It bug reproduction pattern for reliable changes.",
        has_skill_md: true,
      },
      cells: {
        claude: "linked",
        codex: "native",
        cursor: "linked",
        qoder: "native",
        codebuddy: "linked",
        pi: "native",
        kiro: "copied",
      },
    },
    {
      skill: "find-skills",
      source: "hub",
      metadata: {
        name: "find-skills",
        description:
          "Discover and install modular agent skills from open registries and Git repositories.",
        has_skill_md: true,
      },
      cells: {
        claude: "absent",
        codex: "native",
        cursor: "absent",
        qoder: "native",
        codebuddy: "local_override",
        pi: "native",
        kiro: "absent",
      },
    },
    {
      skill: "api-and-interface-design",
      source: "hub",
      metadata: {
        name: "api-and-interface-design",
        description:
          "Guides stable REST, GraphQL, and module boundary contracts with versioning hygiene.",
        has_skill_md: true,
      },
      cells: {
        claude: "linked",
        codex: "native",
        cursor: "absent",
        qoder: "native",
        codebuddy: "linked",
        pi: "native",
        kiro: "absent",
      },
    },
    {
      skill: "legacy-webpack-migrator",
      source: "hub",
      metadata: {
        name: "legacy-webpack-migrator",
        description:
          "Migrates Webpack 4 configs and custom loaders to Vite with bundle verification.",
        has_skill_md: true,
      },
      cells: {
        claude: "absent",
        codex: "native",
        cursor: "absent",
        qoder: "native",
        codebuddy: "absent",
        pi: "native",
        kiro: "absent",
      },
    },
  ],
};

export const DEMO_INTAKE: IntakeCandidate[] = [
  {
    id: "claude/sql-schema-linter",
    agent: "claude",
    skill: "sql-schema-linter",
    incoming_path: "~/.claude/skills/sql-schema-linter",
    incoming_hash: "8f3c21a9e04b7d12",
    metadata: {
      name: "sql-schema-linter",
      description:
        "Updated inside Claude Code with stricter NOT NULL & BIGINT primary key rules.",
      has_skill_md: true,
    },
    classification: {
      kind: "drift_conflict",
      diff: {
        left_hash: "4b9e10c2d81f6a33",
        right_hash: "8f3c21a9e04b7d12",
        identical: false,
        files: [
          {
            rel_path: "SKILL.md",
            status: "modified",
            content: {
              type: "text",
              unified_diff: `--- a/SKILL.md
+++ b/SKILL.md
@@ -8,7 +8,9 @@
 ## Core Rules
 - All tables MUST include \`created_at\` and \`updated_at\`.
-- Nullable columns are allowed if documented.
+- Columns MUST default to \`NOT NULL\` with explicit defaults.
+- Primary keys MUST use \`UNSIGNED AUTO_INCREMENT\` (\`INT\` or \`BIGINT\`).
 - Composite indexes MUST start with \`ix_\` or \`uk_\`.`,
            },
          },
          {
            rel_path: "scripts/check_pk.py",
            status: "added",
            content: {
              type: "text",
              unified_diff: `--- a/scripts/check_pk.py
+++ b/scripts/check_pk.py
@@ -0,0 +1,4 @@
+#!/usr/bin/env python3
+def verify_primary_key(sql: str) -> bool:
+    return "AUTO_INCREMENT" in sql.upper()`,
            },
          },
        ],
      },
    },
    detected_at: "2026-12-17T02:10:00Z",
  },
  {
    id: "cursor/rust-perf-profiler",
    agent: "cursor",
    skill: "rust-perf-profiler",
    incoming_path: "~/.cursor/skills/rust-perf-profiler",
    incoming_hash: "a12f4c8903de11b0",
    metadata: {
      name: "rust-perf-profiler",
      description:
        "Flamegraph & cargo-bench profiling workflow for diagnosing Rust CPU and allocation hotspots.",
      has_skill_md: true,
    },
    classification: { kind: "new_skill" },
    detected_at: "2026-12-17T02:14:00Z",
  },
];

export const DEMO_AUDIT: HygieneAuditReport = {
  options: { stale_days: 30, heavy_token_threshold: 200 },
  total_hub_skills: 8,
  stale_skill_count: 3,
  heavy_skill_count: 2,
  agent_budgets: [
    {
      agent: "codex",
      loaded_skill_count: 9,
      total_startup_tokens: 1840,
      stale_skill_count: 3,
      reclaimable_tokens: 615,
    },
    {
      agent: "qoder",
      loaded_skill_count: 8,
      total_startup_tokens: 1690,
      stale_skill_count: 3,
      reclaimable_tokens: 615,
    },
    {
      agent: "pi",
      loaded_skill_count: 8,
      total_startup_tokens: 1690,
      stale_skill_count: 3,
      reclaimable_tokens: 615,
    },
    {
      agent: "claude",
      loaded_skill_count: 6,
      total_startup_tokens: 1185,
      stale_skill_count: 1,
      reclaimable_tokens: 190,
    },
    {
      agent: "codebuddy",
      loaded_skill_count: 6,
      total_startup_tokens: 1120,
      stale_skill_count: 1,
      reclaimable_tokens: 165,
    },
    {
      agent: "cursor",
      loaded_skill_count: 4,
      total_startup_tokens: 790,
      stale_skill_count: 0,
      reclaimable_tokens: 0,
    },
  ],
  skills: [
    {
      skill: "legacy-webpack-migrator",
      is_dev_source: false,
      startup_tokens: 260,
      full_tokens: 2420,
      is_heavy: true,
      usage: { total_uses: 0, last_used_at: null, sources: [] },
      last_activity_at: "2026-06-12T00:00:00Z",
      inactive_days: 188,
      is_stale: true,
      active_agents: ["codex", "qoder", "pi"],
    },
    {
      skill: "sql-schema-linter",
      is_dev_source: true,
      startup_tokens: 215,
      full_tokens: 3180,
      is_heavy: true,
      usage: { total_uses: 14, last_used_at: "2026-12-16T08:00:00Z", sources: ["codex", "qoder"] },
      last_activity_at: "2026-12-16T08:00:00Z",
      inactive_days: 1,
      is_stale: false,
      active_agents: ["claude", "codex", "cursor", "qoder", "pi", "kiro"],
    },
    {
      skill: "git-workflow",
      is_dev_source: true,
      startup_tokens: 194,
      full_tokens: 2890,
      is_heavy: false,
      usage: { total_uses: 27, last_used_at: "2026-12-17T01:30:00Z", sources: ["qoder", "codex"] },
      last_activity_at: "2026-12-17T01:30:00Z",
      inactive_days: 0,
      is_stale: false,
      active_agents: ["claude", "codex", "cursor", "qoder", "codebuddy", "pi", "kiro"],
    },
    {
      skill: "api-and-interface-design",
      is_dev_source: false,
      startup_tokens: 190,
      full_tokens: 1940,
      is_heavy: false,
      usage: { total_uses: 1, last_used_at: "2026-10-20T00:00:00Z", sources: ["qoder"] },
      last_activity_at: "2026-10-20T00:00:00Z",
      inactive_days: 58,
      is_stale: true,
      active_agents: ["claude", "codex", "qoder", "codebuddy", "pi"],
    },
    {
      skill: "find-skills",
      is_dev_source: false,
      startup_tokens: 165,
      full_tokens: 1120,
      is_heavy: false,
      usage: { total_uses: 2, last_used_at: "2026-11-01T00:00:00Z", sources: ["qoder"] },
      last_activity_at: "2026-11-01T00:00:00Z",
      inactive_days: 46,
      is_stale: true,
      active_agents: ["codex", "qoder", "codebuddy", "pi"],
    },
    {
      skill: "code-review-and-quality",
      is_dev_source: false,
      startup_tokens: 148,
      full_tokens: 1760,
      is_heavy: false,
      usage: { total_uses: 9, last_used_at: "2026-12-14T00:00:00Z", sources: ["qoder"] },
      last_activity_at: "2026-12-14T00:00:00Z",
      inactive_days: 3,
      is_stale: false,
      active_agents: ["claude", "codex", "cursor", "qoder", "codebuddy", "pi"],
    },
    {
      skill: "test-driven-development",
      is_dev_source: false,
      startup_tokens: 132,
      full_tokens: 2150,
      is_heavy: false,
      usage: { total_uses: 11, last_used_at: "2026-12-15T00:00:00Z", sources: ["qoder"] },
      last_activity_at: "2026-12-15T00:00:00Z",
      inactive_days: 2,
      is_stale: false,
      active_agents: ["claude", "codex", "cursor", "qoder", "codebuddy", "pi", "kiro"],
    },
    {
      skill: "spec-driven-development",
      is_dev_source: false,
      startup_tokens: 126,
      full_tokens: 1890,
      is_heavy: false,
      usage: { total_uses: 6, last_used_at: "2026-12-16T00:00:00Z", sources: ["qoder"] },
      last_activity_at: "2026-12-16T00:00:00Z",
      inactive_days: 1,
      is_stale: false,
      active_agents: ["claude", "codex", "qoder", "codebuddy", "pi"],
    },
  ],
};

export const DEMO_ARCHIVED: ArchivedSkillMeta[] = [
  {
    skill: "docker-compose-v1-helper",
    archived_at: "2026-12-10T09:15:00Z",
    startup_tokens: 210,
    previous_agents: ["claude", "cursor"],
  },
];

export const DEMO_DOCTOR: DoctorReport = {
  hub_dir: "~/.agents/skills",
  hub_skill_count: 8,
  diagnostics: [],
  error_count: 0,
  warning_count: 0,
  info_count: 0,
};

export const DEMO_HISTORY: TransactionSummary[] = [
  {
    id: "tx-20261217-101422-0004",
    created_at: "2026-12-17T02:14:22Z",
    summary: "hub-sync copy agents for git-workflow",
    action_count: 2,
    undone: false,
  },
  {
    id: "tx-20261217-095810-0003",
    created_at: "2026-12-17T01:58:10Z",
    summary: "enable sql-schema-linter on cursor",
    action_count: 2,
    undone: false,
  },
  {
    id: "tx-20261216-181205-0002",
    created_at: "2026-12-16T10:12:05Z",
    summary: "archive docker-compose-v1-helper",
    action_count: 5,
    undone: false,
  },
  {
    id: "tx-20261216-162018-0001",
    created_at: "2026-12-16T08:20:18Z",
    summary: "initial SSOT sync across detected agents",
    action_count: 10,
    undone: false,
  },
];

export const DEMO_REFS: SkillReferences = {
  skill: "git-workflow",
  exists_in_hub: true,
  is_dev_source: true,
  dedicated_agents: ["claude", "cursor", "codebuddy", "kiro"],
  native_hub_agents: ["codex", "qoder", "pi"],
  config_refs: [
    {
      agent: "claude",
      file: "~/.claude/settings.json",
      line_number: 23,
      kind: "hook_command",
      excerpt: '"command": "bash \\"~/.claude/skills/git-workflow/scripts/hooks/guard-hook.sh\\" pre-bash"',
    },
    {
      agent: "codex",
      file: "~/.codex/AGENTS.md",
      line_number: 22,
      kind: "marker_block",
      excerpt: "<!-- BEGIN git-workflow -->",
    },
  ],
};

export function demoSettings(): AppSettings {
  const params = new URLSearchParams(window.location.search);
  const lang = params.get("lang") === "zh" ? "zh" : "en";
  return {
    watch_policy: "safe_notify",
    debounce_ms: 1500,
    stale_days: 30,
    heavy_token_threshold: 200,
    notifications_enabled: true,
    language: lang,
  };
}
