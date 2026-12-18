import { useMemo, useState } from "react";
import { Plus, RefreshCw, Search } from "lucide-react";
import { t } from "../lib/i18n";
import type {
  CellState,
  DetectedAgent,
  SkillMatrix,
  SkillMatrixRow,
  UiLanguage,
} from "../lib/types";

interface MatrixViewProps {
  matrix: SkillMatrix | null;
  agents: DetectedAgent[];
  lang: UiLanguage;
  busy: boolean;
  onRefresh: () => void;
  onOpenInstall: () => void;
  onSelectSkill: (row: SkillMatrixRow) => void;
  onToggleCell: (agent: string, skill: string, enable: boolean) => Promise<void>;
}

type FilterKind = "all" | "dev" | "hub" | "issues";

function hasIssue(row: SkillMatrixRow): boolean {
  return Object.values(row.cells).some((c) =>
    ["out_of_sync", "shadow", "duplicate_copy", "broken"].includes(c),
  );
}

export function MatrixView({
  matrix,
  agents,
  lang,
  busy,
  onRefresh,
  onOpenInstall,
  onSelectSkill,
  onToggleCell,
}: MatrixViewProps) {
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<FilterKind>("all");

  const agentMap = useMemo(() => {
    const m = new Map<string, DetectedAgent>();
    for (const a of agents) m.set(a.spec.id, a);
    return m;
  }, [agents]);

  const rows = useMemo(() => {
    if (!matrix) return [];
    const q = query.trim().toLowerCase();
    return matrix.rows.filter((r) => {
      if (filter === "dev" && r.source !== "dev") return false;
      if (filter === "hub" && r.source !== "hub") return false;
      if (filter === "issues" && !hasIssue(r)) return false;
      if (!q) return true;
      return (
        r.skill.toLowerCase().includes(q) ||
        (r.metadata.description ?? "").toLowerCase().includes(q)
      );
    });
  }, [matrix, query, filter]);

  const renderCell = (agentId: string, row: SkillMatrixRow) => {
    const state: CellState = row.cells[agentId] ?? "absent";
    const info = agentMap.get(agentId);
    const isDedicated = info?.spec.discovery === "dedicated_dir";
    const isHubOnly = info?.spec.discovery === "hub_only";
    const hasSkillsDir = info?.spec.skills_dir != null;
    const isDirectDev = Boolean(row.direct_dev);
    const isDevSkill = row.source === "dev";

    // HubOnly agent (e.g. Antigravity) on a dev skill: clicking toggles Hub mount <-> direct-link mode!
    if (isHubOnly && isDevSkill && (state === "native" || state === "absent")) {
      const mounted = state === "native";
      return (
        <button
          type="button"
          disabled={busy}
          title={mounted ? t(lang, "hubOnlyUnmountTooltip") : t(lang, "hubOnlyTooltip")}
          onClick={(e) => {
            e.stopPropagation();
            void onToggleCell(agentId, row.skill, !mounted);
          }}
          className={`inline-flex items-center whitespace-nowrap rounded-md px-2 py-0.5 text-[11px] font-medium transition-colors disabled:opacity-50 ${
            mounted
              ? "bg-indigo-50 text-indigo-700 ring-1 ring-indigo-200 hover:bg-indigo-100 dark:bg-indigo-500/15 dark:text-indigo-300 dark:ring-indigo-500/30"
              : "bg-slate-50 text-slate-400 ring-1 ring-slate-200 hover:bg-slate-100 hover:text-slate-600 dark:bg-slate-900 dark:text-slate-500 dark:ring-slate-800"
          }`}
        >
          {mounted ? t(lang, "stateNative") : t(lang, "stateAbsent")}
        </button>
      );
    }

    if (state === "native") {
      return (
        <span
          title={t(lang, "nativeTooltip")}
          className="inline-flex whitespace-nowrap rounded-md bg-slate-100 px-2 py-0.5 text-[11px] font-medium text-slate-600 dark:bg-slate-800 dark:text-slate-300"
        >
          {t(lang, "stateNative")}
        </span>
      );
    }

    if (
      (isDedicated || isDirectDev) &&
      hasSkillsDir &&
      (state === "linked" || state === "copied" || state === "absent")
    ) {
      const active = state === "linked" || state === "copied";
      return (
        <button
          type="button"
          disabled={busy}
          onClick={(e) => {
            e.stopPropagation();
            void onToggleCell(agentId, row.skill, !active);
          }}
          className={`inline-flex items-center rounded-md px-2 py-0.5 text-[11px] font-medium transition-colors disabled:opacity-50 ${
            active
              ? "bg-emerald-50 text-emerald-700 ring-1 ring-emerald-200 hover:bg-emerald-100 dark:bg-emerald-500/15 dark:text-emerald-300 dark:ring-emerald-500/30"
              : "bg-slate-50 text-slate-400 ring-1 ring-slate-200 hover:bg-slate-100 hover:text-slate-600 dark:bg-slate-900 dark:text-slate-500 dark:ring-slate-800"
          }`}
        >
          {state === "linked"
            ? t(lang, "stateLinked")
            : state === "copied"
              ? t(lang, "stateCopied")
              : t(lang, "stateAbsent")}
        </button>
      );
    }

    const badgeMap: Record<CellState, { label: string; cls: string }> = {
      native: { label: t(lang, "stateNative"), cls: "bg-slate-100 text-slate-600" },
      linked: { label: t(lang, "stateLinked"), cls: "bg-emerald-100 text-emerald-700" },
      copied: { label: t(lang, "stateCopied"), cls: "bg-emerald-100 text-emerald-700" },
      out_of_sync: {
        label: t(lang, "stateOutOfSync"),
        cls: "bg-amber-100 text-amber-800 dark:bg-amber-500/20 dark:text-amber-300",
      },
      shadow: {
        label: t(lang, "stateShadow"),
        cls: "bg-rose-100 text-rose-700 dark:bg-rose-500/20 dark:text-rose-300",
      },
      duplicate_copy: {
        label: t(lang, "stateDuplicate"),
        cls: "bg-rose-100 text-rose-700 dark:bg-rose-500/20 dark:text-rose-300",
      },
      local_override: {
        label: t(lang, "stateOverride"),
        cls: "bg-indigo-100 text-indigo-700 dark:bg-indigo-500/20 dark:text-indigo-300",
      },
      broken: {
        label: t(lang, "stateBroken"),
        cls: "bg-rose-100 text-rose-700 dark:bg-rose-500/20 dark:text-rose-300",
      },
      absent: { label: t(lang, "stateAbsent"), cls: "text-slate-400" },
    };

    const b = badgeMap[state];
    return (
      <span
        title={isDirectDev && !hasSkillsDir ? t(lang, "hubOnlyTooltip") : undefined}
        className={`inline-flex rounded-md px-2 py-0.5 text-[11px] font-medium ${b.cls}`}
      >
        {b.label}
      </span>
    );
  };

  return (
    <div className="flex h-full flex-col">
      <header className="flex flex-wrap items-center justify-between gap-3 border-b border-slate-200 px-6 py-4 dark:border-slate-800">
        <div className="flex items-center gap-2">
          <div className="relative">
            <Search className="pointer-events-none absolute top-2 left-2.5 h-3.5 w-3.5 text-slate-400" />
            <input
              type="text"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={t(lang, "searchPlaceholder")}
              className="w-64 rounded-lg border border-slate-200 bg-white py-1.5 pr-3 pl-8 text-xs focus:border-indigo-500 focus:outline-none dark:border-slate-700 dark:bg-slate-900"
            />
          </div>

          <div className="flex rounded-lg border border-slate-200 bg-slate-100 p-0.5 text-xs dark:border-slate-800 dark:bg-slate-900">
            {(["all", "dev", "hub", "issues"] as FilterKind[]).map((f) => (
              <button
                key={f}
                type="button"
                onClick={() => setFilter(f)}
                className={`rounded-md px-2.5 py-1 text-[11px] font-medium transition-colors ${
                  filter === f
                    ? "bg-white text-slate-900 shadow-xs dark:bg-slate-800 dark:text-slate-100"
                    : "text-slate-500 hover:text-slate-800 dark:text-slate-400"
                }`}
              >
                {f === "all"
                  ? t(lang, "filterAll")
                  : f === "dev"
                    ? t(lang, "filterDev")
                    : f === "hub"
                      ? t(lang, "filterHub")
                      : t(lang, "filterIssues")}
              </button>
            ))}
          </div>
        </div>

        <div className="flex items-center gap-2">
          <button
            type="button"
            disabled={busy}
            onClick={onRefresh}
            className="flex items-center gap-1.5 rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-50 disabled:opacity-50 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-200"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${busy ? "animate-spin" : ""}`} />
            {t(lang, "refresh")}
          </button>
          <button
            type="button"
            onClick={onOpenInstall}
            className="flex items-center gap-1.5 rounded-lg bg-indigo-600 px-3.5 py-1.5 text-xs font-medium text-white hover:bg-indigo-700"
          >
            <Plus className="h-3.5 w-3.5" />
            {t(lang, "installSkill")}
          </button>
        </div>
      </header>

      <div className="flex-1 overflow-auto">
        {!matrix || rows.length === 0 ? (
          <div className="flex h-64 items-center justify-center text-xs text-slate-400">
            {t(lang, "emptyMatrix")}
          </div>
        ) : (
          <table className="w-full border-collapse text-left text-xs">
            <thead className="sticky top-0 z-10 border-b border-slate-200 bg-slate-50/95 backdrop-blur-xs dark:border-slate-800 dark:bg-slate-900/95">
              <tr>
                <th className="px-6 py-2.5 font-semibold text-slate-600 dark:text-slate-300">
                  {t(lang, "colSkill")} ({rows.length})
                </th>
                <th className="px-3 py-2.5 font-semibold text-slate-600 dark:text-slate-300">
                  {t(lang, "colSource")}
                </th>
                {matrix.agents.map((aid) => (
                  <th
                    key={aid}
                    className="px-3 py-2.5 text-center font-semibold text-slate-600 dark:text-slate-300"
                  >
                    {agentMap.get(aid)?.spec.display_name ?? aid}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-100 dark:divide-slate-800/70">
              {rows.map((row) => (
                <tr
                  key={row.skill}
                  className="transition-colors hover:bg-slate-50/80 dark:hover:bg-slate-800/30"
                >
                  <td className="max-w-xs px-6 py-2.5">
                    <button
                      type="button"
                      onClick={() => onSelectSkill(row)}
                      className="group block w-full text-left"
                    >
                      <div className="font-medium text-slate-900 group-hover:text-indigo-600 dark:text-slate-100 dark:group-hover:text-indigo-400">
                        {row.skill}
                      </div>
                      {row.metadata.description && (
                        <div className="truncate text-[11px] text-slate-400">
                          {row.metadata.description}
                        </div>
                      )}
                    </button>
                  </td>
                  <td className="px-3 py-2.5">
                    <span
                      title={row.dev_path ?? undefined}
                      className={`inline-block whitespace-nowrap rounded px-1.5 py-0.5 text-[10px] font-semibold uppercase ${
                        row.direct_dev
                          ? "bg-violet-100 text-violet-700 dark:bg-violet-500/20 dark:text-violet-300"
                          : row.source === "dev"
                            ? "bg-indigo-100 text-indigo-700 dark:bg-indigo-500/20 dark:text-indigo-300"
                            : "bg-slate-100 text-slate-600 dark:bg-slate-800 dark:text-slate-300"
                      }`}
                    >
                      {row.direct_dev ? t(lang, "badgeDevDirect") : row.source}
                    </span>
                  </td>
                  {matrix.agents.map((aid) => (
                    <td key={aid} className="px-3 py-2.5 text-center">
                      {renderCell(aid, row)}
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>
    </div>
  );
}
