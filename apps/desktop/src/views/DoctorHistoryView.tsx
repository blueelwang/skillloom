import { useState } from "react";
import { CheckCircle2, RotateCcw, ShieldAlert, Trash2, Wrench } from "lucide-react";
import { t } from "../lib/i18n";
import type {
  DoctorReport,
  SyncOptions,
  SyncPlan,
  TransactionSummary,
  UiLanguage,
} from "../lib/types";

interface DoctorHistoryViewProps {
  doctor: DoctorReport | null;
  history: TransactionSummary[];
  lang: UiLanguage;
  busy: boolean;
  onPreviewSync: (opts: SyncOptions) => Promise<SyncPlan>;
  onApplySync: (opts: SyncOptions) => Promise<void>;
  onUndo: (txId?: string) => Promise<void>;
  onPruneBackups: () => Promise<void>;
}

export function DoctorHistoryView({
  doctor,
  history,
  lang,
  busy,
  onPreviewSync,
  onApplySync,
  onUndo,
  onPruneBackups,
}: DoctorHistoryViewProps) {
  const [replaceCopies, setReplaceCopies] = useState(true);
  const [cleanShadows, setCleanShadows] = useState(true);
  const [preview, setPreview] = useState<SyncPlan | null>(null);

  const handlePreview = async () => {
    const plan = await onPreviewSync({
      replace_copies: replaceCopies,
      clean_shadows: cleanShadows,
    });
    setPreview(plan);
  };

  return (
    <div className="flex h-full flex-col">
      <header className="flex items-center justify-between border-b border-slate-200 px-6 py-4 dark:border-slate-800">
        <h2 className="text-base font-semibold">{t(lang, "doctorTitle")}</h2>
        <div className="flex items-center gap-2">
          <button
            type="button"
            disabled={busy}
            onClick={() => void handlePreview()}
            className="rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-50 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-200"
          >
            {t(lang, "btnPreviewSync")}
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={() => {
              setPreview(null);
              void onApplySync({
                replace_copies: replaceCopies,
                clean_shadows: cleanShadows,
              });
            }}
            className="flex items-center gap-1.5 rounded-lg bg-indigo-600 px-3.5 py-1.5 text-xs font-medium text-white hover:bg-indigo-700 disabled:opacity-50"
          >
            <Wrench className="h-3.5 w-3.5" />
            {t(lang, "btnApplySync")}
          </button>
        </div>
      </header>

      <div className="flex-1 space-y-6 overflow-y-auto p-6">
        <div className="flex flex-wrap gap-4 text-xs text-slate-600 dark:text-slate-300">
          <label className="flex cursor-pointer items-center gap-2">
            <input
              type="checkbox"
              checked={replaceCopies}
              onChange={(e) => setReplaceCopies(e.target.checked)}
              className="rounded border-slate-300 text-indigo-600"
            />
            {t(lang, "replaceCopies")}
          </label>
          <label className="flex cursor-pointer items-center gap-2">
            <input
              type="checkbox"
              checked={cleanShadows}
              onChange={(e) => setCleanShadows(e.target.checked)}
              className="rounded border-slate-300 text-indigo-600"
            />
            {t(lang, "cleanShadows")}
          </label>
        </div>

        {doctor && (
          <section className="rounded-xl border border-slate-200 bg-white p-5 dark:border-slate-800 dark:bg-slate-900">
            {doctor.diagnostics.length === 0 ? (
              <div className="flex items-center gap-2.5 text-xs font-medium text-emerald-700 dark:text-emerald-300">
                <CheckCircle2 className="h-5 w-5" />
                <span>
                  {t(lang, "doctorHealthy")} ({doctor.hub_skill_count} skills in{" "}
                  <code className="font-mono">{doctor.hub_dir}</code>)
                </span>
              </div>
            ) : (
              <div className="space-y-2.5">
                <div className="flex items-center gap-2 text-xs font-semibold text-amber-700 dark:text-amber-300">
                  <ShieldAlert className="h-4 w-4" />
                  <span>
                    {t(lang, "doctorIssues")}: {doctor.error_count} errors,{" "}
                    {doctor.warning_count} warnings
                  </span>
                </div>
                <div className="space-y-1.5">
                  {doctor.diagnostics.map((d, i) => (
                    <div
                      key={i}
                      className="flex items-center gap-2 rounded-lg bg-slate-50 px-3 py-2 font-mono text-[11px] dark:bg-slate-950"
                    >
                      <span
                        className={`rounded px-1.5 py-0.5 text-[10px] font-bold uppercase ${
                          d.severity === "error"
                            ? "bg-rose-100 text-rose-700 dark:bg-rose-500/20 dark:text-rose-300"
                            : "bg-amber-100 text-amber-800 dark:bg-amber-500/20 dark:text-amber-300"
                        }`}
                      >
                        {d.severity}
                      </span>
                      <span className="truncate">
                        {d.detail.kind}
                        {d.detail.agent ? ` [${d.detail.agent}]` : ""}
                        {d.detail.skill ? ` ${d.detail.skill}` : ""}
                        {d.detail.path ? ` (${d.detail.path})` : ""}
                      </span>
                    </div>
                  ))}
                </div>
              </div>
            )}
          </section>
        )}

        {preview && (
          <section className="rounded-xl border border-indigo-200 bg-indigo-50/40 p-4 text-xs dark:border-indigo-500/30 dark:bg-indigo-500/10">
            <h3 className="font-semibold text-indigo-800 dark:text-indigo-200">
              Sync Preview ({preview.actions.length} actions)
            </h3>
            <ul className="mt-2 space-y-1 font-mono text-[11px]">
              {preview.actions.map((a, idx) => (
                <li key={idx}>
                  • {a.kind} {a.agent ? `[${a.agent}]` : ""} {a.skill ?? ""}
                </li>
              ))}
            </ul>
          </section>
        )}

        <section className="space-y-3">
          <div className="flex items-center justify-between">
            <h3 className="text-sm font-semibold">{t(lang, "historyTitle")}</h3>
            <div className="flex gap-2">
              <button
                type="button"
                disabled={busy || !history.some((h) => !h.undone)}
                onClick={() => void onUndo()}
                className="flex items-center gap-1.5 rounded-lg border border-slate-200 px-3 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-40 dark:border-slate-700 dark:text-slate-200"
              >
                <RotateCcw className="h-3.5 w-3.5" />
                {t(lang, "btnUndoLatest")}
              </button>
              <button
                type="button"
                disabled={busy || history.length === 0}
                onClick={() => void onPruneBackups()}
                className="flex items-center gap-1.5 rounded-lg border border-slate-200 px-3 py-1.5 text-xs font-medium text-slate-500 hover:bg-slate-100 disabled:opacity-40 dark:border-slate-700 dark:text-slate-400"
              >
                <Trash2 className="h-3.5 w-3.5" />
                {t(lang, "btnPruneBackups")}
              </button>
            </div>
          </div>

          {history.length === 0 ? (
            <div className="rounded-xl border border-dashed border-slate-300 p-6 text-center text-xs text-slate-400 dark:border-slate-700">
              {t(lang, "noHistory")}
            </div>
          ) : (
            <div className="divide-y divide-slate-100 overflow-hidden rounded-xl border border-slate-200 bg-white text-xs dark:divide-slate-800 dark:border-slate-800 dark:bg-slate-900">
              {history.map((tx) => (
                <div
                  key={tx.id}
                  className="flex items-center justify-between px-4 py-2.5"
                >
                  <div>
                    <div className="flex items-center gap-2">
                      <span className="font-mono font-medium">{tx.id}</span>
                      <span
                        className={`rounded px-1.5 py-0.5 text-[10px] font-semibold ${
                          tx.undone
                            ? "bg-slate-100 text-slate-500 dark:bg-slate-800"
                            : "bg-emerald-100 text-emerald-700 dark:bg-emerald-500/20 dark:text-emerald-300"
                        }`}
                      >
                        {tx.undone ? "undone" : "active"}
                      </span>
                    </div>
                    <p className="mt-0.5 text-[11px] text-slate-500">
                      {tx.summary} ({tx.action_count} actions)
                    </p>
                  </div>
                  {!tx.undone && (
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => void onUndo(tx.id)}
                      className="rounded-md border border-slate-200 px-2.5 py-1 text-[11px] font-medium hover:bg-slate-100 dark:border-slate-700"
                    >
                      Undo
                    </button>
                  )}
                </div>
              ))}
            </div>
          )}
        </section>
      </div>
    </div>
  );
}
