import { useMemo, useState } from "react";
import { Archive, ArrowDownUp, RotateCcw } from "lucide-react";
import { t } from "../lib/i18n";
import type {
  ArchivedSkillMeta,
  HygieneAuditReport,
  UiLanguage,
} from "../lib/types";

interface HygieneViewProps {
  report: HygieneAuditReport | null;
  archived: ArchivedSkillMeta[];
  lang: UiLanguage;
  busy: boolean;
  onArchive: (skill: string) => Promise<void>;
  onRestore: (skill: string) => Promise<void>;
}

export function HygieneView({
  report,
  archived,
  lang,
  busy,
  onArchive,
  onRestore,
}: HygieneViewProps) {
  const [subTab, setSubTab] = useState<"active" | "archived">("active");
  const [sortBy, setSortBy] = useState<"tokens" | "uses" | "idle">("uses");

  const sortedSkills = useMemo(() => {
    if (!report) return [];
    const copy = [...report.skills];
    copy.sort((a, b) => {
      if (sortBy === "uses") {
        return (
          b.usage.total_uses - a.usage.total_uses ||
          b.startup_tokens - a.startup_tokens ||
          a.skill.localeCompare(b.skill)
        );
      }
      if (sortBy === "idle") {
        return (
          b.inactive_days - a.inactive_days ||
          b.startup_tokens - a.startup_tokens ||
          a.skill.localeCompare(b.skill)
        );
      }
      return (
        b.startup_tokens - a.startup_tokens ||
        b.usage.total_uses - a.usage.total_uses ||
        a.skill.localeCompare(b.skill)
      );
    });
    return copy;
  }, [report, sortBy]);

  const maxTokens = Math.max(
    1,
    ...(report?.agent_budgets.map((b) => b.total_startup_tokens) ?? [1]),
  );

  return (
    <div className="flex h-full flex-col">
      <header className="flex items-center justify-between border-b border-slate-200 px-6 py-4 dark:border-slate-800">
        <div>
          <h2 className="text-base font-semibold">{t(lang, "hygieneTitle")}</h2>
          <p className="text-xs text-slate-500 dark:text-slate-400">
            {t(lang, "hygieneSubtitle")}
          </p>
        </div>

        <div className="flex rounded-lg border border-slate-200 bg-slate-100 p-0.5 text-xs dark:border-slate-800 dark:bg-slate-900">
          <button
            type="button"
            onClick={() => setSubTab("active")}
            className={`rounded-md px-3 py-1 font-medium ${
              subTab === "active"
                ? "bg-white text-slate-900 shadow-xs dark:bg-slate-800 dark:text-slate-100"
                : "text-slate-500"
            }`}
          >
            {t(lang, "tabActiveSkills")} ({report?.total_hub_skills ?? 0})
          </button>
          <button
            type="button"
            onClick={() => setSubTab("archived")}
            className={`rounded-md px-3 py-1 font-medium ${
              subTab === "archived"
                ? "bg-white text-slate-900 shadow-xs dark:bg-slate-800 dark:text-slate-100"
                : "text-slate-500"
            }`}
          >
            {t(lang, "tabArchivedSkills")} ({archived.length})
          </button>
        </div>
      </header>

      <div className="flex-1 space-y-6 overflow-y-auto p-6">
        {subTab === "active" && report && (
          <>
            <section className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
              {report.agent_budgets.map((b) => {
                const totalPct = Math.min(
                  100,
                  Math.round((b.total_startup_tokens / maxTokens) * 100),
                );
                const stalePct =
                  b.total_startup_tokens > 0
                    ? Math.round(
                        (b.reclaimable_tokens / b.total_startup_tokens) * 100,
                      )
                    : 0;
                return (
                  <div
                    key={b.agent}
                    className="rounded-xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900"
                  >
                    <div className="flex items-baseline justify-between">
                      <span className="text-xs font-semibold uppercase tracking-wide text-slate-700 dark:text-slate-200">
                        {b.agent}
                      </span>
                      <span className="font-mono text-sm font-bold text-indigo-600 dark:text-indigo-400">
                        ~{b.total_startup_tokens.toLocaleString()} tok
                      </span>
                    </div>
                    <div className="mt-2 h-2 w-full overflow-hidden rounded-full bg-slate-100 dark:bg-slate-800">
                      <div
                        className="flex h-full bg-indigo-500"
                        style={{ width: `${totalPct}%` }}
                      >
                        {stalePct > 0 && (
                          <div
                            className="ml-auto h-full bg-amber-400"
                            style={{ width: `${stalePct}%` }}
                          />
                        )}
                      </div>
                    </div>
                    <div className="mt-2 flex items-center justify-between text-[11px] text-slate-500">
                      <span>{b.loaded_skill_count} skills</span>
                      {b.reclaimable_tokens > 0 && (
                        <span className="font-medium text-amber-600 dark:text-amber-400">
                          ~{b.reclaimable_tokens} {t(lang, "reclaimable")} (
                          {b.stale_skill_count} {t(lang, "staleSkillsCount")})
                        </span>
                      )}
                    </div>
                  </div>
                );
              })}
            </section>

            <section className="overflow-hidden rounded-xl border border-slate-200 bg-white dark:border-slate-800 dark:bg-slate-900">
              <table className="w-full border-collapse text-left text-xs">
                <thead className="border-b border-slate-200 bg-slate-50 dark:border-slate-800 dark:bg-slate-950">
                  <tr>
                    <th className="px-4 py-2.5 font-semibold">{t(lang, "colSkill")}</th>
                    <th className="px-3 py-2.5 text-right font-semibold">
                      <button
                        type="button"
                        onClick={() => setSortBy("tokens")}
                        className={`inline-flex items-center gap-1 hover:text-indigo-600 ${
                          sortBy === "tokens" ? "text-indigo-600 dark:text-indigo-400" : ""
                        }`}
                      >
                        {t(lang, "colTokens")}
                        <ArrowDownUp className="h-3 w-3" />
                      </button>
                    </th>
                    <th className="px-3 py-2.5 text-right font-semibold">
                      <button
                        type="button"
                        onClick={() => setSortBy("uses")}
                        className={`inline-flex items-center gap-1 hover:text-indigo-600 ${
                          sortBy === "uses" ? "text-indigo-600 dark:text-indigo-400" : ""
                        }`}
                      >
                        {t(lang, "colUses")}
                        <ArrowDownUp className="h-3 w-3" />
                      </button>
                    </th>
                    <th className="px-3 py-2.5 text-right font-semibold">
                      <button
                        type="button"
                        onClick={() => setSortBy("idle")}
                        className={`inline-flex items-center gap-1 hover:text-indigo-600 ${
                          sortBy === "idle" ? "text-indigo-600 dark:text-indigo-400" : ""
                        }`}
                      >
                        {t(lang, "colIdle")}
                        <ArrowDownUp className="h-3 w-3" />
                      </button>
                    </th>
                    <th className="px-3 py-2.5 font-semibold">{t(lang, "colFlags")}</th>
                    <th className="px-4 py-2.5 text-right font-semibold">
                      {t(lang, "colActions")}
                    </th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-slate-100 dark:divide-slate-800/70">
                  {sortedSkills.map((s) => {
                    const agentBreakdown = Object.entries(s.usage.by_agent ?? {}).sort(
                      (a, b) => b[1] - a[1],
                    );
                    return (
                    <tr key={s.skill} className="hover:bg-slate-50 dark:hover:bg-slate-800/40">
                      <td className="px-4 py-2.5 font-medium">{s.skill}</td>
                      <td className="px-3 py-2.5 text-right font-mono">
                        ~{s.startup_tokens}
                      </td>
                      <td className="px-3 py-2.5 text-right">
                        <div className="font-mono font-semibold text-slate-800 dark:text-slate-100">
                          {s.usage.total_uses}
                        </div>
                        {agentBreakdown.length > 0 && (
                          <div className="mt-0.5 flex flex-wrap justify-end gap-1">
                            {agentBreakdown.map(([aid, cnt]) => (
                              <span
                                key={aid}
                                className="rounded bg-slate-100 px-1 py-0.5 font-mono text-[9px] text-slate-500 dark:bg-slate-800 dark:text-slate-400"
                              >
                                {aid}:{cnt}
                              </span>
                            ))}
                          </div>
                        )}
                      </td>
                      <td className="px-3 py-2.5 text-right font-mono">
                        {s.inactive_days}d
                      </td>
                      <td className="px-3 py-2.5">
                        <div className="flex flex-wrap gap-1">
                          {s.is_stale && (
                            <span className="rounded bg-amber-100 px-1.5 py-0.5 text-[10px] font-semibold text-amber-800 dark:bg-amber-500/20 dark:text-amber-300">
                              STALE
                            </span>
                          )}
                          {s.is_heavy && (
                            <span className="rounded bg-rose-100 px-1.5 py-0.5 text-[10px] font-semibold text-rose-700 dark:bg-rose-500/20 dark:text-rose-300">
                              HEAVY
                            </span>
                          )}
                          {s.direct_dev ? (
                            <span className="rounded bg-violet-100 px-1.5 py-0.5 text-[10px] font-semibold text-violet-700 dark:bg-violet-500/20 dark:text-violet-300">
                              {t(lang, "badgeDevDirect")}
                            </span>
                          ) : (
                            s.is_dev_source && (
                              <span className="rounded bg-indigo-100 px-1.5 py-0.5 text-[10px] font-semibold text-indigo-700 dark:bg-indigo-500/20 dark:text-indigo-300">
                                dev
                              </span>
                            )
                          )}
                        </div>
                      </td>
                      <td className="px-4 py-2.5 text-right">
                        {!s.direct_dev && (
                          <button
                            type="button"
                            disabled={busy}
                            onClick={() => void onArchive(s.skill)}
                            className="inline-flex items-center gap-1 rounded-md border border-slate-200 px-2.5 py-1 text-[11px] font-medium text-slate-600 hover:bg-indigo-50 hover:text-indigo-700 disabled:opacity-50 dark:border-slate-700 dark:text-slate-300"
                          >
                            <Archive className="h-3 w-3" />
                            {t(lang, "btnArchive")}
                          </button>
                        )}
                      </td>
                    </tr>
                    );
                  })}
                </tbody>
              </table>
            </section>
          </>
        )}

        {subTab === "archived" && (
          <section className="space-y-2.5">
            {archived.length === 0 ? (
              <div className="flex h-48 items-center justify-center rounded-xl border border-dashed border-slate-300 text-xs text-slate-400 dark:border-slate-700">
                {t(lang, "noArchived")}
              </div>
            ) : (
              archived.map((item) => (
                <div
                  key={item.skill}
                  className="flex items-center justify-between rounded-xl border border-slate-200 bg-white px-4 py-3 dark:border-slate-800 dark:bg-slate-900"
                >
                  <div>
                    <div className="flex items-center gap-2 text-xs font-semibold">
                      <span>{item.skill}</span>
                      <span className="font-mono text-[11px] text-emerald-600">
                        -~{item.startup_tokens} tok/agent
                      </span>
                    </div>
                    <div className="mt-0.5 text-[11px] text-slate-400">
                      {item.archived_at.slice(0, 10)} ·{" "}
                      {item.previous_agents.length > 0
                        ? item.previous_agents.join(", ")
                        : "NativeHub"}
                    </div>
                  </div>
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void onRestore(item.skill)}
                    className="flex items-center gap-1.5 rounded-lg bg-indigo-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-indigo-700 disabled:opacity-50"
                  >
                    <RotateCcw className="h-3.5 w-3.5" />
                    {t(lang, "btnRestore")}
                  </button>
                </div>
              ))
            )}
          </section>
        )}
      </div>
    </div>
  );
}
