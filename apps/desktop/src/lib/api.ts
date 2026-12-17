import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AbsorbDecision,
  AppSettings,
  ArchivedSkillMeta,
  ArchiveResult,
  AuditOptions,
  DetectedAgent,
  DirDiff,
  DoctorReport,
  HygieneAuditReport,
  InstallOptions,
  InstallResult,
  IntakeCandidate,
  ResolveResult,
  RestoreResult,
  SkillMatrix,
  SkillReferences,
  SyncOptions,
  SyncPlan,
  SyncResult,
  ToggleResult,
  TransactionSummary,
  UndoResult,
  UninstallOptions,
  UninstallResult,
  WatchEvent,
} from "./types";

export const api = {
  getAgents: (includeAll: boolean) =>
    invoke<DetectedAgent[]>("get_agents", { includeAll }),

  getStatus: () => invoke<SkillMatrix>("get_status"),
  runDoctor: () => invoke<DoctorReport>("run_doctor"),

  planSync: (opts: SyncOptions) => invoke<SyncPlan>("plan_sync", { opts }),
  applySync: (opts: SyncOptions) => invoke<SyncResult>("apply_sync", { opts }),

  diffAgentSkill: (agent: string, skill: string) =>
    invoke<DirDiff>("diff_agent_skill", { agent, skill }),

  toggleAgentSkill: (agent: string, skill: string, enabled: boolean) =>
    invoke<ToggleResult>("toggle_agent_skill", { agent, skill, enabled }),

  installSkill: (source: string, opts: InstallOptions) =>
    invoke<InstallResult>("install_skill", { source, opts }),

  inspectRefs: (skill: string) =>
    invoke<SkillReferences>("inspect_refs", { skill }),

  uninstallSkill: (skill: string, opts: UninstallOptions) =>
    invoke<UninstallResult>("uninstall_skill", { skill, opts }),

  updateSkill: (skill: string) => invoke<InstallResult>("update_skill", { skill }),

  scanIntake: () => invoke<IntakeCandidate[]>("scan_intake"),
  listIntake: () => invoke<IntakeCandidate[]>("list_intake"),
  resolveIntake: (id: string, decision: AbsorbDecision) =>
    invoke<ResolveResult>("resolve_intake", { id, decision }),

  runAudit: (opts: AuditOptions) =>
    invoke<HygieneAuditReport>("run_audit", { opts }),

  archiveSkill: (skill: string) => invoke<ArchiveResult>("archive_skill", { skill }),
  listArchived: () => invoke<ArchivedSkillMeta[]>("list_archived"),
  restoreSkill: (skill: string) => invoke<RestoreResult>("restore_skill", { skill }),

  listTransactions: () => invoke<TransactionSummary[]>("list_transactions"),
  undoTransaction: (txId?: string) =>
    invoke<UndoResult>("undo_transaction", { txId: txId ?? null }),
  pruneBackups: (keepLast: number) =>
    invoke<number>("prune_backups", { keepLast }),

  getAppSettings: () => invoke<AppSettings>("get_app_settings"),
  updateAppSettings: (settings: AppSettings) =>
    invoke<AppSettings>("update_app_settings", { settings }),

  onWatchEvent: (cb: (ev: WatchEvent) => void): Promise<UnlistenFn> =>
    listen<WatchEvent>("skillloom://watch-event", (event) => cb(event.payload)),

  onNavigate: (cb: (tab: string) => void): Promise<UnlistenFn> =>
    listen<string>("skillloom://navigate", (event) => cb(event.payload)),
};
