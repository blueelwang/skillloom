export type DiscoveryMode = "native_hub" | "dedicated_dir" | "hub_only";
export type SyncMode = "symlink" | "copy";
export type UiLanguage = "en" | "zh";
export type AbsorbPolicy = "safe_notify" | "auto_safe";

export interface AgentSpec {
  id: string;
  display_name: string;
  home_dir: string;
  probe_dirs: string[];
  skills_dir: string | null;
  discovery: DiscoveryMode;
  sync_mode: SyncMode;
  ignore_patterns: string[];
  config_refs: string[];
  is_builtin: boolean;
}

export interface DetectedAgent {
  spec: AgentSpec;
  home_exists: boolean;
  skills_dir_exists: boolean;
}

export interface SkillMetadata {
  name: string | null;
  description: string | null;
  has_skill_md: boolean;
}

export type SkillSource = "dev" | "hub";

export type CellState =
  | "native"
  | "linked"
  | "copied"
  | "out_of_sync"
  | "shadow"
  | "duplicate_copy"
  | "local_override"
  | "broken"
  | "absent";

export interface SkillMatrixRow {
  skill: string;
  source: SkillSource;
  direct_dev?: boolean;
  dev_path?: string | null;
  metadata: SkillMetadata;
  cells: Record<string, CellState>;
}

export interface SkillMatrix {
  agents: string[];
  rows: SkillMatrixRow[];
}

export type Severity = "error" | "warning" | "info";

export interface Diagnostic {
  severity: Severity;
  detail: {
    kind: string;
    skill?: string;
    agent?: string | null;
    path?: string;
    expected?: string;
    actual?: string;
    source?: string;
    target?: string;
    same_content?: boolean;
    is_symlink?: boolean;
  };
}

export interface DoctorReport {
  hub_dir: string;
  hub_skill_count: number;
  diagnostics: Diagnostic[];
  error_count: number;
  warning_count: number;
  info_count: number;
}

export interface SyncOptions {
  replace_copies: boolean;
  clean_shadows: boolean;
}

export interface SyncPlan {
  actions: Array<{ kind: string; skill?: string; agent?: string; path?: string; link?: string; target?: string }>;
  warnings: string[];
}

export interface SyncResult {
  tx_id: string | null;
  applied_actions: SyncPlan["actions"];
  warnings: string[];
}

export type FileDiffStatus = "added" | "removed" | "modified";

export type FileDiffContent =
  | { type: "text"; unified_diff: string }
  | { type: "binary"; left_size: number | null; right_size: number | null };

export interface FileDiff {
  rel_path: string;
  status: FileDiffStatus;
  content: FileDiffContent;
}

export interface DirDiff {
  left_hash: string;
  right_hash: string;
  identical: boolean;
  files: FileDiff[];
}

export type IntakeClassification =
  | { kind: "new_skill" }
  | { kind: "identical_duplicate" }
  | { kind: "drift_conflict"; diff: DirDiff };

export interface IntakeCandidate {
  id: string;
  agent: string;
  skill: string;
  incoming_path: string;
  incoming_hash: string;
  metadata: SkillMetadata;
  classification: IntakeClassification;
  detected_at: string;
}

export type AbsorbDecision =
  | { action: "absorb_new"; also_link_agents: string[] }
  | { action: "deduplicate" }
  | { action: "overwrite_hub" }
  | { action: "keep_hub" }
  | { action: "keep_local_only" }
  | { action: "mark_local_override" };

export interface ResolveResult {
  candidate_id: string;
  decision: AbsorbDecision;
  tx_id: string | null;
}

export type WatchEvent =
  | { event: "candidate_detected"; candidate: IntakeCandidate }
  | { event: "auto_absorbed"; candidate: IntakeCandidate; tx_id: string | null }
  | { event: "candidate_cleared"; id: string }
  | {
      event: "hub_updated";
      skill: string;
      new_hash: string;
      synced_copy_agents: string[];
      tx_id: string | null;
    }
  | { event: "watch_error"; message: string };

export interface ConfigRefHit {
  agent: string;
  file: string;
  line_number: number;
  kind: "marker_block" | "hook_command" | "path_reference";
  excerpt: string;
}

export interface SkillReferences {
  skill: string;
  exists_in_hub: boolean;
  is_dev_source: boolean;
  dedicated_agents: string[];
  native_hub_agents: string[];
  config_refs: ConfigRefHit[];
}

export interface InstallOptions {
  select_skills: string[];
  target_agents: string[];
  link_as_dev: boolean;
  force: boolean;
}

export interface RegistrySkillHit {
  id: string;
  source: string;
  skill_id: string;
  name: string;
  installs: number;
  install_spec: string;
}

export interface InstallResult {
  installed: Array<{
    skill: string;
    hub_path: string;
    content_hash: string;
    commit_sha: string | null;
    linked_as_dev: boolean;
  }>;
  linked_agents: string[];
  tx_id: string | null;
}

export interface UninstallOptions {
  detach_all: boolean;
  force: boolean;
}

export interface UninstallResult {
  skill: string;
  detached_agents: string[];
  removed_from_hub: boolean;
  preserved_dev_source: string | null;
  config_refs: ConfigRefHit[];
  tx_id: string | null;
}

export interface ToggleResult {
  agent: string;
  skill: string;
  enabled: boolean;
  tx_id: string | null;
}

export interface AuditOptions {
  stale_days: number;
  heavy_token_threshold: number;
}

export interface SkillUsageSummary {
  total_uses: number;
  last_used_at: string | null;
  sources: string[];
  by_agent?: Record<string, number>;
}

export interface SkillHygieneEntry {
  skill: string;
  is_dev_source: boolean;
  direct_dev?: boolean;
  startup_tokens: number;
  full_tokens: number;
  is_heavy: boolean;
  usage: SkillUsageSummary;
  last_activity_at: string | null;
  inactive_days: number;
  is_stale: boolean;
  active_agents: string[];
}

export interface AgentTokenBudget {
  agent: string;
  loaded_skill_count: number;
  total_startup_tokens: number;
  stale_skill_count: number;
  reclaimable_tokens: number;
}

export interface HygieneAuditReport {
  options: AuditOptions;
  total_hub_skills: number;
  stale_skill_count: number;
  heavy_skill_count: number;
  agent_budgets: AgentTokenBudget[];
  skills: SkillHygieneEntry[];
}

export interface ArchivedSkillMeta {
  skill: string;
  archived_at: string;
  startup_tokens: number;
  previous_agents: string[];
  dev_source_path?: string | null;
}

export interface ArchiveResult {
  skill: string;
  reclaimed_startup_tokens_per_agent: number;
  detached_agents: string[];
  preserved_dev_source: string | null;
  tx_id: string | null;
}

export interface RestoreResult {
  skill: string;
  restored_agents: string[];
  restored_as_dev: boolean;
  tx_id: string | null;
}

export interface TransactionSummary {
  id: string;
  created_at: string;
  summary: string;
  action_count: number;
  undone: boolean;
}

export interface UndoResult {
  tx_id: string;
  reverted_actions: number;
}

export interface AppSettings {
  watch_policy: AbsorbPolicy;
  debounce_ms: number;
  stale_days: number;
  heavy_token_threshold: number;
  notifications_enabled: boolean;
  language: UiLanguage;
}
