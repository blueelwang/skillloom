import { useCallback, useEffect, useState } from "react";
import { InstallModal } from "./components/InstallModal";
import { Sidebar, type NavTab } from "./components/Sidebar";
import { SkillDrawer } from "./components/SkillDrawer";
import { api } from "./lib/api";
import type {
  AbsorbDecision,
  AppSettings,
  ArchivedSkillMeta,
  DetectedAgent,
  DoctorReport,
  HygieneAuditReport,
  InstallOptions,
  IntakeCandidate,
  SkillMatrix,
  SkillMatrixRow,
  SyncOptions,
  TransactionSummary,
} from "./lib/types";
import { DoctorHistoryView } from "./views/DoctorHistoryView";
import { HygieneView } from "./views/HygieneView";
import { IntakeView } from "./views/IntakeView";
import { MatrixView } from "./views/MatrixView";
import { SettingsView } from "./views/SettingsView";

const DEFAULT_SETTINGS: AppSettings = {
  watch_policy: "safe_notify",
  debounce_ms: 1500,
  stale_days: 30,
  heavy_token_threshold: 200,
  notifications_enabled: true,
  language: "en",
};

function initialTab(): NavTab {
  if (typeof window === "undefined") return "matrix";
  const param = new URLSearchParams(window.location.search).get("tab");
  if (
    param === "matrix" ||
    param === "intake" ||
    param === "hygiene" ||
    param === "doctor" ||
    param === "settings"
  ) {
    return param;
  }
  return "matrix";
}

export function App() {
  const [tab, setTab] = useState<NavTab>(initialTab);
  const [busy, setBusy] = useState(false);
  const [toast, setToast] = useState<{ kind: "ok" | "err"; text: string } | null>(null);

  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [devRoots, setDevRoots] = useState<string[]>([]);
  const [installedAgents, setInstalledAgents] = useState<DetectedAgent[]>([]);
  const [allAgents, setAllAgents] = useState<DetectedAgent[]>([]);
  const [matrix, setMatrix] = useState<SkillMatrix | null>(null);
  const [doctor, setDoctor] = useState<DoctorReport | null>(null);
  const [intake, setIntake] = useState<IntakeCandidate[]>([]);
  const [audit, setAudit] = useState<HygieneAuditReport | null>(null);
  const [archived, setArchived] = useState<ArchivedSkillMeta[]>([]);
  const [history, setHistory] = useState<TransactionSummary[]>([]);

  const [selectedRow, setSelectedRow] = useState<SkillMatrixRow | null>(null);
  const [installOpen, setInstallOpen] = useState(false);

  const flash = useCallback((kind: "ok" | "err", text: string) => {
    setToast({ kind, text });
    setTimeout(() => setToast(null), 4000);
  }, []);

  const refreshAll = useCallback(async (overrideSettings?: AppSettings) => {
    setBusy(true);
    try {
      const cfg = overrideSettings ?? (await api.getAppSettings());
      setSettings(cfg);
      const [inst, all, st, doc, pending, hyg, arch, txs, roots] = await Promise.all([
        api.getAgents(false),
        api.getAgents(true),
        api.getStatus(),
        api.runDoctor(),
        api.listIntake(),
        api.runAudit({
          stale_days: cfg.stale_days,
          heavy_token_threshold: cfg.heavy_token_threshold,
        }),
        api.listArchived(),
        api.listTransactions(),
        api.getDevRoots(),
      ]);
      setInstalledAgents(inst);
      setAllAgents(all);
      setMatrix(st);
      setDoctor(doc);
      setIntake(pending);
      setAudit(hyg);
      setArchived(arch);
      setHistory(txs);
      setDevRoots(roots);
    } catch (err) {
      flash("err", String(err));
    } finally {
      setBusy(false);
    }
  }, [flash]);

  useEffect(() => {
    void refreshAll();
  }, [refreshAll]);

  useEffect(() => {
    let unlistenWatch: (() => void) | undefined;
    let unlistenNav: (() => void) | undefined;

    void api
      .onWatchEvent((ev) => {
        if (ev.event === "candidate_detected") {
          flash("ok", `Detected ${ev.candidate.id}`);
        } else if (ev.event === "auto_absorbed") {
          flash("ok", `Auto-absorbed ${ev.candidate.id}`);
        } else if (ev.event === "hub_updated") {
          const extra =
            ev.synced_copy_agents.length > 0
              ? ` -> synced ${ev.synced_copy_agents.join(", ")}`
              : "";
          flash("ok", `Hub updated: ${ev.skill}${extra}`);
        } else if (ev.event === "watch_error") {
          flash("err", ev.message);
        }
        void refreshAll();
      })
      .then((fn) => {
        unlistenWatch = fn;
      });

    void api
      .onNavigate((target) => {
        if (
          target === "matrix" ||
          target === "intake" ||
          target === "hygiene" ||
          target === "doctor" ||
          target === "settings"
        ) {
          setTab(target);
        }
      })
      .then((fn) => {
        unlistenNav = fn;
      });

    return () => {
      unlistenWatch?.();
      unlistenNav?.();
    };
  }, [flash, refreshAll]);

  const handleToggleLanguage = async () => {
    const next: AppSettings = {
      ...settings,
      language: settings.language === "en" ? "zh" : "en",
    };
    try {
      const saved = await api.updateAppSettings(next);
      setSettings(saved);
    } catch (err) {
      flash("err", String(err));
    }
  };

  const runAction = async (fn: () => Promise<string>) => {
    setBusy(true);
    try {
      const msg = await fn();
      flash("ok", msg);
      await refreshAll();
    } catch (err) {
      flash("err", String(err));
    } finally {
      setBusy(false);
    }
  };

  const lang = settings.language;

  return (
    <div className="flex h-screen w-screen overflow-hidden bg-slate-50 text-slate-900 dark:bg-slate-950 dark:text-slate-100">
      <Sidebar
        activeTab={tab}
        onSelectTab={setTab}
        pendingCount={intake.length}
        errorCount={doctor?.error_count ?? 0}
        watchPolicy={settings.watch_policy}
        lang={lang}
        onToggleLanguage={() => void handleToggleLanguage()}
      />

      <main className="relative flex-1 overflow-hidden">
        {tab === "matrix" && (
          <MatrixView
            matrix={matrix}
            agents={installedAgents}
            lang={lang}
            busy={busy}
            onRefresh={() => void refreshAll()}
            onOpenInstall={() => setInstallOpen(true)}
            onSelectSkill={setSelectedRow}
            onToggleCell={(agent, skill, enabled) =>
              runAction(async () => {
                await api.toggleAgentSkill(agent, skill, enabled);
                return enabled
                  ? `Linked ${skill} -> ${agent}`
                  : `Detached ${skill} from ${agent}`;
              })
            }
          />
        )}

        {tab === "intake" && (
          <IntakeView
            candidates={intake}
            agents={installedAgents}
            lang={lang}
            busy={busy}
            onScan={() =>
              runAction(async () => {
                const found = await api.scanIntake();
                return `Scan complete (${found.length} pending)`;
              })
            }
            onResolve={(id, decision: AbsorbDecision) =>
              runAction(async () => {
                await api.resolveIntake(id, decision);
                return `Resolved ${id}`;
              })
            }
          />
        )}

        {tab === "hygiene" && (
          <HygieneView
            report={audit}
            archived={archived}
            lang={lang}
            busy={busy}
            onArchive={(skill) =>
              runAction(async () => {
                const res = await api.archiveSkill(skill);
                return `Archived ${skill} (-~${res.reclaimed_startup_tokens_per_agent} tok/agent)`;
              })
            }
            onRestore={(skill) =>
              runAction(async () => {
                await api.restoreSkill(skill);
                return `Restored ${skill}`;
              })
            }
          />
        )}

        {tab === "doctor" && (
          <DoctorHistoryView
            doctor={doctor}
            history={history}
            lang={lang}
            busy={busy}
            onPreviewSync={(opts: SyncOptions) => api.planSync(opts)}
            onApplySync={(opts: SyncOptions) =>
              runAction(async () => {
                const res = await api.applySync(opts);
                return `Applied ${res.applied_actions.length} sync action(s)`;
              })
            }
            onUndo={(txId) =>
              runAction(async () => {
                const res = await api.undoTransaction(txId);
                return `Undid ${res.tx_id} (${res.reverted_actions} actions)`;
              })
            }
            onPruneBackups={() =>
              runAction(async () => {
                const n = await api.pruneBackups(20);
                return `Pruned ${n} old backup(s)`;
              })
            }
          />
        )}

        {tab === "settings" && (
          <SettingsView
            settings={settings}
            devRoots={devRoots}
            allAgents={allAgents}
            lang={lang}
            busy={busy}
            onSave={(next) =>
              runAction(async () => {
                const saved = await api.updateAppSettings(next);
                setSettings(saved);
                return "Settings saved & watcher updated";
              })
            }
            onPickDevRoot={async () => {
              try {
                const picked = await api.pickDevRootFolder();
                if (!picked) return;
                await runAction(async () => {
                  const next = await api.addDevRoot(picked);
                  setDevRoots(next);
                  return `Added dev folder: ${picked}`;
                });
              } catch (err) {
                flash("err", String(err));
              }
            }}
            onRemoveDevRoot={(path) =>
              runAction(async () => {
                const next = await api.removeDevRoot(path);
                setDevRoots(next);
                return `Removed dev folder: ${path}`;
              })
            }
          />
        )}
      </main>

      <SkillDrawer
        row={selectedRow}
        lang={lang}
        busy={busy}
        onClose={() => setSelectedRow(null)}
        onArchive={(skill) =>
          runAction(async () => {
            await api.archiveSkill(skill);
            setSelectedRow(null);
            return `Archived ${skill}`;
          })
        }
        onUpdate={(skill) =>
          runAction(async () => {
            await api.updateSkill(skill);
            return `Updated ${skill}`;
          })
        }
        onUninstall={(skill) =>
          runAction(async () => {
            await api.uninstallSkill(skill, { detach_all: true, force: false });
            setSelectedRow(null);
            return `Uninstalled ${skill}`;
          })
        }
        onMountDevToHub={(skill) =>
          runAction(async () => {
            await api.mountDevToHub(skill);
            setSelectedRow(null);
            return `Mounted ${skill} to ~/.agents/skills/`;
          })
        }
        onUnmountDevFromHub={(skill) =>
          runAction(async () => {
            await api.unmountDevFromHub(skill);
            setSelectedRow(null);
            return `Unmounted ${skill} from ~/.agents/skills/ (direct-link mode)`;
          })
        }
      />

      <InstallModal
        open={installOpen}
        agents={installedAgents}
        lang={lang}
        busy={busy}
        onClose={() => setInstallOpen(false)}
        onSubmit={async (source, opts: InstallOptions) => {
          setBusy(true);
          try {
            const res = await api.installSkill(source, opts);
            setInstallOpen(false);
            flash("ok", `Installed ${res.installed.map((i) => i.skill).join(", ")}`);
            await refreshAll();
          } catch (err) {
            const msg = String(err);
            flash("err", msg);
            throw new Error(msg);
          } finally {
            setBusy(false);
          }
        }}
      />

      {toast && (
        <div
          className={`fixed right-5 bottom-5 z-[100] max-w-md rounded-lg px-4 py-2.5 text-xs font-medium shadow-lg ${
            toast.kind === "err"
              ? "bg-rose-600 text-white"
              : "bg-slate-900 text-white dark:bg-indigo-600"
          }`}
        >
          {toast.text}
        </div>
      )}
    </div>
  );
}
