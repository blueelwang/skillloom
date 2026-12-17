import {
  Activity,
  Flame,
  Grid2x2,
  Inbox,
  Languages,
  Settings,
  ShieldCheck,
} from "lucide-react";
import { t } from "../lib/i18n";
import type { AbsorbPolicy, UiLanguage } from "../lib/types";

export type NavTab = "matrix" | "intake" | "hygiene" | "doctor" | "settings";

interface SidebarProps {
  activeTab: NavTab;
  onSelectTab: (tab: NavTab) => void;
  pendingCount: number;
  errorCount: number;
  watchPolicy: AbsorbPolicy;
  lang: UiLanguage;
  onToggleLanguage: () => void;
}

export function Sidebar({
  activeTab,
  onSelectTab,
  pendingCount,
  errorCount,
  watchPolicy,
  lang,
  onToggleLanguage,
}: SidebarProps) {
  const navItems: Array<{
    id: NavTab;
    label: string;
    icon: typeof Grid2x2;
    badge?: number;
    badgeTone?: "amber" | "rose";
  }> = [
    { id: "matrix", label: t(lang, "navMatrix"), icon: Grid2x2 },
    {
      id: "intake",
      label: t(lang, "navIntake"),
      icon: Inbox,
      badge: pendingCount > 0 ? pendingCount : undefined,
      badgeTone: "amber",
    },
    { id: "hygiene", label: t(lang, "navHygiene"), icon: Flame },
    {
      id: "doctor",
      label: t(lang, "navDoctor"),
      icon: ShieldCheck,
      badge: errorCount > 0 ? errorCount : undefined,
      badgeTone: "rose",
    },
    { id: "settings", label: t(lang, "navSettings"), icon: Settings },
  ];

  return (
    <aside className="flex w-56 shrink-0 flex-col border-r border-slate-200 bg-white/80 dark:border-slate-800 dark:bg-slate-900/70">
      <div className="flex items-center gap-2.5 px-4 pt-5 pb-4">
        <div className="flex h-8 w-8 items-center justify-center rounded-lg bg-gradient-to-br from-indigo-600 to-cyan-600 text-white shadow-sm">
          <Grid2x2 className="h-4 w-4" />
        </div>
        <div>
          <h1 className="text-sm font-semibold tracking-tight text-slate-900 dark:text-slate-100">
            SkillLoom
          </h1>
          <p className="text-[11px] text-slate-500 dark:text-slate-400">
            {t(lang, "appTagline")}
          </p>
        </div>
      </div>

      <nav className="flex-1 space-y-1 px-2.5 py-2">
        {navItems.map((item) => {
          const Icon = item.icon;
          const active = activeTab === item.id;
          return (
            <button
              key={item.id}
              type="button"
              onClick={() => onSelectTab(item.id)}
              className={`flex w-full items-center justify-between rounded-lg px-3 py-2 text-left text-xs font-medium transition-colors ${
                active
                  ? "bg-indigo-50 text-indigo-700 dark:bg-indigo-500/15 dark:text-indigo-300"
                  : "text-slate-600 hover:bg-slate-100 hover:text-slate-900 dark:text-slate-400 dark:hover:bg-slate-800 dark:hover:text-slate-100"
              }`}
            >
              <span className="flex items-center gap-2.5">
                <Icon className="h-4 w-4" />
                {item.label}
              </span>
              {item.badge !== undefined && (
                <span
                  className={`rounded-full px-1.5 py-0.5 text-[10px] font-semibold ${
                    item.badgeTone === "rose"
                      ? "bg-rose-100 text-rose-700 dark:bg-rose-500/20 dark:text-rose-300"
                      : "bg-amber-100 text-amber-800 dark:bg-amber-500/20 dark:text-amber-300"
                  }`}
                >
                  {item.badge}
                </span>
              )}
            </button>
          );
        })}
      </nav>

      <div className="space-y-2 border-t border-slate-200 p-3 dark:border-slate-800">
        <div className="flex items-center gap-2 rounded-lg bg-emerald-50 px-2.5 py-1.5 text-[11px] text-emerald-700 dark:bg-emerald-500/10 dark:text-emerald-300">
          <Activity className="h-3.5 w-3.5 shrink-0" />
          <div className="min-w-0 truncate">
            <div className="font-medium">{t(lang, "watcherActive")}</div>
            <div className="text-[10px] opacity-80">
              {watchPolicy === "auto_safe"
                ? t(lang, "policyAuto")
                : t(lang, "policySafe")}
            </div>
          </div>
        </div>

        <button
          type="button"
          onClick={onToggleLanguage}
          className="flex w-full items-center justify-between rounded-lg border border-slate-200 bg-slate-50 px-2.5 py-1.5 text-xs font-medium text-slate-700 transition-colors hover:bg-slate-100 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-200 dark:hover:bg-slate-700"
        >
          <span className="flex items-center gap-1.5">
            <Languages className="h-3.5 w-3.5" />
            {lang === "en" ? "English" : "简体中文"}
          </span>
          <span className="rounded bg-slate-200 px-1.5 py-0.5 text-[10px] font-semibold text-slate-700 dark:bg-slate-700 dark:text-slate-200">
            {lang === "en" ? "中文" : "EN"}
          </span>
        </button>
      </div>
    </aside>
  );
}
