import { useState } from "react";
import { CheckCircle2, RefreshCw } from "lucide-react";
import { DiffViewer } from "../components/DiffViewer";
import { t } from "../lib/i18n";
import type {
  AbsorbDecision,
  DetectedAgent,
  IntakeCandidate,
  UiLanguage,
} from "../lib/types";

interface IntakeViewProps {
  candidates: IntakeCandidate[];
  agents: DetectedAgent[];
  lang: UiLanguage;
  busy: boolean;
  onScan: () => Promise<void>;
  onResolve: (id: string, decision: AbsorbDecision) => Promise<void>;
}

export function IntakeView({
  candidates,
  agents,
  lang,
  busy,
  onScan,
  onResolve,
}: IntakeViewProps) {
  const [alsoLinkById, setAlsoLinkById] = useState<Record<string, string[]>>({});
  const dedicatedAgents = agents.filter(
    (a) => a.spec.discovery === "dedicated_dir",
  );

  const toggleExtraAgent = (candId: string, agentId: string) => {
    setAlsoLinkById((prev) => {
      const cur = prev[candId] ?? [];
      const next = cur.includes(agentId)
        ? cur.filter((x) => x !== agentId)
        : [...cur, agentId];
      return { ...prev, [candId]: next };
    });
  };

  return (
    <div className="flex h-full flex-col">
      <header className="flex items-center justify-between border-b border-slate-200 px-6 py-4 dark:border-slate-800">
        <div>
          <h2 className="text-base font-semibold">{t(lang, "intakeTitle")}</h2>
          <p className="text-xs text-slate-500 dark:text-slate-400">
            {t(lang, "intakeSubtitle")}
          </p>
        </div>
        <button
          type="button"
          disabled={busy}
          onClick={() => void onScan()}
          className="flex items-center gap-1.5 rounded-lg bg-indigo-600 px-3.5 py-1.5 text-xs font-medium text-white hover:bg-indigo-700 disabled:opacity-50"
        >
          <RefreshCw className={`h-3.5 w-3.5 ${busy ? "animate-spin" : ""}`} />
          {t(lang, "scanNow")}
        </button>
      </header>

      <div className="flex-1 space-y-4 overflow-y-auto p-6">
        {candidates.length === 0 ? (
          <div className="flex h-64 flex-col items-center justify-center gap-2 rounded-xl border border-dashed border-slate-300 text-xs text-slate-500 dark:border-slate-700">
            <CheckCircle2 className="h-7 w-7 text-emerald-500" />
            <p>{t(lang, "noPendingIntake")}</p>
          </div>
        ) : (
          candidates.map((cand) => {
            const cls = cand.classification;
            const badge =
              cls.kind === "new_skill"
                ? {
                    text: t(lang, "badgeNewSkill"),
                    cls: "bg-indigo-100 text-indigo-700 dark:bg-indigo-500/20 dark:text-indigo-300",
                  }
                : cls.kind === "identical_duplicate"
                  ? {
                      text: t(lang, "badgeIdentical"),
                      cls: "bg-emerald-100 text-emerald-700 dark:bg-emerald-500/20 dark:text-emerald-300",
                    }
                  : {
                      text: t(lang, "badgeConflict"),
                      cls: "bg-amber-100 text-amber-800 dark:bg-amber-500/20 dark:text-amber-300",
                    };

            const selectedExtras = alsoLinkById[cand.id] ?? [];

            return (
              <div
                key={cand.id}
                className="space-y-4 rounded-xl border border-slate-200 bg-white p-5 shadow-xs dark:border-slate-800 dark:bg-slate-900"
              >
                <div className="flex items-start justify-between gap-3">
                  <div>
                    <div className="flex items-center gap-2">
                      <span className="font-mono text-sm font-semibold">
                        {cand.id}
                      </span>
                      <span
                        className={`rounded-md px-2 py-0.5 text-[11px] font-semibold ${badge.cls}`}
                      >
                        {badge.text}
                      </span>
                    </div>
                    <p className="mt-1 font-mono text-[11px] text-slate-400">
                      {cand.incoming_path}
                    </p>
                    {cand.metadata.description && (
                      <p className="mt-1.5 text-xs text-slate-600 dark:text-slate-300">
                        {cand.metadata.description}
                      </p>
                    )}
                  </div>
                </div>

                {cls.kind === "drift_conflict" && (
                  <DiffViewer diff={cls.diff} lang={lang} />
                )}

                {cls.kind === "new_skill" && dedicatedAgents.length > 0 && (
                  <div className="flex flex-wrap items-center gap-2 text-xs">
                    <span className="text-slate-500">
                      {t(lang, "alsoLinkLabel")}
                    </span>
                    {dedicatedAgents
                      .filter((a) => a.spec.id !== cand.agent)
                      .map((a) => {
                        const checked = selectedExtras.includes(a.spec.id);
                        return (
                          <button
                            key={a.spec.id}
                            type="button"
                            onClick={() => toggleExtraAgent(cand.id, a.spec.id)}
                            className={`rounded-md border px-2 py-0.5 text-[11px] font-medium ${
                              checked
                                ? "border-indigo-500 bg-indigo-50 text-indigo-700 dark:bg-indigo-500/20 dark:text-indigo-300"
                                : "border-slate-200 text-slate-500 hover:bg-slate-100 dark:border-slate-700"
                            }`}
                          >
                            {a.spec.display_name}
                          </button>
                        );
                      })}
                  </div>
                )}

                <div className="flex flex-wrap gap-2 pt-1">
                  {cls.kind === "new_skill" && (
                    <>
                      <button
                        type="button"
                        disabled={busy}
                        onClick={() =>
                          void onResolve(cand.id, {
                            action: "absorb_new",
                            also_link_agents: selectedExtras,
                          })
                        }
                        className="rounded-lg bg-indigo-600 px-3.5 py-1.5 text-xs font-medium text-white hover:bg-indigo-700 disabled:opacity-50"
                      >
                        {t(lang, "btnAbsorb")}
                      </button>
                      <button
                        type="button"
                        disabled={busy}
                        onClick={() =>
                          void onResolve(cand.id, { action: "keep_local_only" })
                        }
                        className="rounded-lg border border-slate-200 px-3 py-1.5 text-xs font-medium text-slate-600 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-300"
                      >
                        {t(lang, "btnLocalOnly")}
                      </button>
                    </>
                  )}

                  {cls.kind === "identical_duplicate" && (
                    <>
                      <button
                        type="button"
                        disabled={busy}
                        onClick={() =>
                          void onResolve(cand.id, { action: "deduplicate" })
                        }
                        className="rounded-lg bg-emerald-600 px-3.5 py-1.5 text-xs font-medium text-white hover:bg-emerald-700 disabled:opacity-50"
                      >
                        {t(lang, "btnDedup")}
                      </button>
                      <button
                        type="button"
                        disabled={busy}
                        onClick={() =>
                          void onResolve(cand.id, { action: "mark_local_override" })
                        }
                        className="rounded-lg border border-slate-200 px-3 py-1.5 text-xs font-medium text-slate-600 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-300"
                      >
                        {t(lang, "btnMarkOverride")}
                      </button>
                    </>
                  )}

                  {cls.kind === "drift_conflict" && (
                    <>
                      <button
                        type="button"
                        disabled={busy}
                        onClick={() =>
                          void onResolve(cand.id, { action: "overwrite_hub" })
                        }
                        className="rounded-lg bg-amber-600 px-3.5 py-1.5 text-xs font-medium text-white hover:bg-amber-700 disabled:opacity-50"
                      >
                        {t(lang, "btnOverwriteHub")}
                      </button>
                      <button
                        type="button"
                        disabled={busy}
                        onClick={() =>
                          void onResolve(cand.id, { action: "keep_hub" })
                        }
                        className="rounded-lg bg-indigo-600 px-3.5 py-1.5 text-xs font-medium text-white hover:bg-indigo-700 disabled:opacity-50"
                      >
                        {t(lang, "btnKeepHub")}
                      </button>
                      <button
                        type="button"
                        disabled={busy}
                        onClick={() =>
                          void onResolve(cand.id, { action: "mark_local_override" })
                        }
                        className="rounded-lg border border-slate-200 px-3 py-1.5 text-xs font-medium text-slate-600 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-300"
                      >
                        {t(lang, "btnMarkOverride")}
                      </button>
                    </>
                  )}
                </div>
              </div>
            );
          })
        )}
      </div>
    </div>
  );
}
