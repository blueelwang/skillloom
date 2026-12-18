import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  DEMO_AGENTS,
  DEMO_ARCHIVED,
  DEMO_AUDIT,
  DEMO_DOCTOR,
  DEMO_HISTORY,
  DEMO_INTAKE,
  DEMO_MATRIX,
  DEMO_REFS,
  demoSettings,
} from "./demoData";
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
  RegistrySkillHit,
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

function isBrowserDemo(): boolean {
  if (typeof window === "undefined") return false;
  const hasTauri = "__TAURI_INTERNALS__" in window;
  return !hasTauri && new URLSearchParams(window.location.search).get("demo") === "1";
}

export const api = {
  getAgents: (includeAll: boolean) =>
    isBrowserDemo()
      ? Promise.resolve(DEMO_AGENTS)
      : invoke<DetectedAgent[]>("get_agents", { includeAll }),

  getStatus: () =>
    isBrowserDemo() ? Promise.resolve(DEMO_MATRIX) : invoke<SkillMatrix>("get_status"),
  runDoctor: () =>
    isBrowserDemo() ? Promise.resolve(DEMO_DOCTOR) : invoke<DoctorReport>("run_doctor"),

  planSync: (opts: SyncOptions) =>
    isBrowserDemo()
      ? Promise.resolve({ actions: [], warnings: [] })
      : invoke<SyncPlan>("plan_sync", { opts }),
  applySync: (opts: SyncOptions) => invoke<SyncResult>("apply_sync", { opts }),

  diffAgentSkill: (agent: string, skill: string) =>
    invoke<DirDiff>("diff_agent_skill", { agent, skill }),

  toggleAgentSkill: (agent: string, skill: string, enabled: boolean) =>
    invoke<ToggleResult>("toggle_agent_skill", { agent, skill, enabled }),

  searchRegistrySkills: (query: string, limit = 8) =>
    isBrowserDemo()
      ? Promise.resolve<RegistrySkillHit[]>([])
      : invoke<RegistrySkillHit[]>("search_registry_skills", { query, limit }),

  installSkill: (source: string, opts: InstallOptions) =>
    invoke<InstallResult>("install_skill", { source, opts }),

  inspectRefs: (skill: string) =>
    isBrowserDemo()
      ? Promise.resolve({ ...DEMO_REFS, skill })
      : invoke<SkillReferences>("inspect_refs", { skill }),

  uninstallSkill: (skill: string, opts: UninstallOptions) =>
    invoke<UninstallResult>("uninstall_skill", { skill, opts }),

  updateSkill: (skill: string) => invoke<InstallResult>("update_skill", { skill }),

  scanIntake: () =>
    isBrowserDemo() ? Promise.resolve(DEMO_INTAKE) : invoke<IntakeCandidate[]>("scan_intake"),
  listIntake: () =>
    isBrowserDemo() ? Promise.resolve(DEMO_INTAKE) : invoke<IntakeCandidate[]>("list_intake"),
  resolveIntake: (id: string, decision: AbsorbDecision) =>
    invoke<ResolveResult>("resolve_intake", { id, decision }),

  runAudit: (opts: AuditOptions) =>
    isBrowserDemo()
      ? Promise.resolve(DEMO_AUDIT)
      : invoke<HygieneAuditReport>("run_audit", { opts }),

  archiveSkill: (skill: string) => invoke<ArchiveResult>("archive_skill", { skill }),
  listArchived: () =>
    isBrowserDemo() ? Promise.resolve(DEMO_ARCHIVED) : invoke<ArchivedSkillMeta[]>("list_archived"),
  restoreSkill: (skill: string) => invoke<RestoreResult>("restore_skill", { skill }),

  listTransactions: () =>
    isBrowserDemo()
      ? Promise.resolve(DEMO_HISTORY)
      : invoke<TransactionSummary[]>("list_transactions"),
  undoTransaction: (txId?: string) =>
    invoke<UndoResult>("undo_transaction", { txId: txId ?? null }),
  pruneBackups: (keepLast: number) =>
    invoke<number>("prune_backups", { keepLast }),

  getDevRoots: () =>
    isBrowserDemo() ? Promise.resolve(["~/dev/skills"]) : invoke<string[]>("get_dev_roots"),
  pickDevRootFolder: () =>
    isBrowserDemo()
      ? Promise.resolve<string | null>("~/dev/skills")
      : invoke<string | null>("pick_dev_root_folder"),
  addDevRoot: (path: string) =>
    isBrowserDemo() ? Promise.resolve([path]) : invoke<string[]>("add_dev_root", { path }),
  removeDevRoot: (path: string) =>
    isBrowserDemo() ? Promise.resolve([]) : invoke<string[]>("remove_dev_root", { path }),
  mountDevToHub: (skill: string) =>
    invoke<string | null>("mount_dev_to_hub", { skill }),
  unmountDevFromHub: (skill: string) =>
    invoke<string | null>("unmount_dev_from_hub", { skill }),

  getAppSettings: () =>
    isBrowserDemo() ? Promise.resolve(demoSettings()) : invoke<AppSettings>("get_app_settings"),
  updateAppSettings: (settings: AppSettings) =>
    isBrowserDemo()
      ? Promise.resolve(settings)
      : invoke<AppSettings>("update_app_settings", { settings }),

  onWatchEvent: (cb: (ev: WatchEvent) => void): Promise<UnlistenFn> =>
    isBrowserDemo()
      ? Promise.resolve(() => {})
      : listen<WatchEvent>("skillloom://watch-event", (event) => cb(event.payload)),

  onNavigate: (cb: (tab: string) => void): Promise<UnlistenFn> =>
    isBrowserDemo()
      ? Promise.resolve(() => {})
      : listen<string>("skillloom://navigate", (event) => cb(event.payload)),
};
