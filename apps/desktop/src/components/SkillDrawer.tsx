import { useEffect, useState } from "react";
import { Archive, Link2, RefreshCw, Trash2, Unlink, X } from "lucide-react";
import { api } from "../lib/api";
import { t } from "../lib/i18n";
import type { SkillMatrixRow, SkillReferences, UiLanguage } from "../lib/types";

interface SkillDrawerProps {
  row: SkillMatrixRow | null;
  lang: UiLanguage;
  busy: boolean;
  onClose: () => void;
  onArchive: (skill: string) => Promise<void>;
  onUpdate: (skill: string) => Promise<void>;
  onUninstall: (skill: string) => Promise<void>;
  onMountDevToHub: (skill: string) => Promise<void>;
  onUnmountDevFromHub: (skill: string) => Promise<void>;
}

export function SkillDrawer({
  row,
  lang,
  busy,
  onClose,
  onArchive,
  onUpdate,
  onUninstall,
  onMountDevToHub,
  onUnmountDevFromHub,
}: SkillDrawerProps) {
  const [refs, setRefs] = useState<SkillReferences | null>(null);
  const [loading, setLoading] = useState(false);

  useEffect(() => {
    if (!row) {
      setRefs(null);
      return;
    }
    let cancelled = false;
    setLoading(true);
    api
      .inspectRefs(row.skill)
      .then((res) => {
        if (!cancelled) setRefs(res);
      })
      .catch(() => {
        if (!cancelled) setRefs(null);
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [row]);

  if (!row) return null;

  return (
    <div className="fixed inset-y-0 right-0 z-40 flex w-96 flex-col border-l border-slate-200 bg-white shadow-2xl dark:border-slate-800 dark:bg-slate-900">
      <div className="flex items-start justify-between border-b border-slate-200 px-5 py-4 dark:border-slate-800">
        <div className="min-w-0">
          <div className="flex items-center gap-2">
            <h2 className="truncate text-sm font-semibold">{row.skill}</h2>
            <span className="rounded bg-slate-100 px-1.5 py-0.5 text-[10px] font-semibold uppercase text-slate-600 dark:bg-slate-800 dark:text-slate-300">
              {row.direct_dev ? t(lang, "badgeDevDirect") : row.source}
            </span>
          </div>
          {row.metadata.description && (
            <p className="mt-1.5 line-clamp-4 text-xs leading-relaxed text-slate-500 dark:text-slate-400">
              {row.metadata.description}
            </p>
          )}
        </div>
        <button
          type="button"
          onClick={onClose}
          className="ml-2 rounded p-1 text-slate-400 hover:bg-slate-100 hover:text-slate-600 dark:hover:bg-slate-800"
        >
          <X className="h-4 w-4" />
        </button>
      </div>

      <div className="flex-1 space-y-5 overflow-y-auto p-5 text-xs">
        {row.direct_dev && (
          <div className="space-y-1.5 rounded-lg border border-violet-200 bg-violet-50/70 p-3 dark:border-violet-500/30 dark:bg-violet-500/10">
            <p className="text-[11px] leading-relaxed text-violet-800 dark:text-violet-200">
              {t(lang, "drawerDirectDevNote")}
            </p>
            {row.dev_path && (
              <div className="pt-1">
                <div className="text-[10px] font-semibold text-violet-700 dark:text-violet-300">
                  {t(lang, "drawerDevPath")}
                </div>
                <div className="break-all font-mono text-[10px] text-slate-600 dark:text-slate-300">
                  {row.dev_path}
                </div>
              </div>
            )}
          </div>
        )}
        {loading ? (
          <p className="text-slate-400">Loading...</p>
        ) : refs ? (
          <>
            <section className="space-y-2">
              <h3 className="font-semibold text-slate-700 dark:text-slate-200">
                {t(lang, "drawerReferences")}
              </h3>
              <div className="space-y-1.5 rounded-lg border border-slate-200 bg-slate-50 p-3 dark:border-slate-800 dark:bg-slate-950">
                <div>
                  <span className="text-slate-500">DedicatedDir: </span>
                  <span className="font-medium">
                    {refs.dedicated_agents.length > 0
                      ? refs.dedicated_agents.join(", ")
                      : "—"}
                  </span>
                </div>
                <div>
                  <span className="text-slate-500">NativeHub: </span>
                  <span className="font-medium">
                    {refs.native_hub_agents.length > 0
                      ? refs.native_hub_agents.join(", ")
                      : "—"}
                  </span>
                </div>
              </div>
            </section>

            <section className="space-y-2">
              <h3 className="font-semibold text-slate-700 dark:text-slate-200">
                {t(lang, "drawerSideEffects")} ({refs.config_refs.length})
              </h3>
              {refs.config_refs.length === 0 ? (
                <p className="text-slate-500">{t(lang, "drawerNoSideEffects")}</p>
              ) : (
                <div className="space-y-2">
                  {refs.config_refs.map((hit, idx) => (
                    <div
                      key={idx}
                      className="rounded-lg border border-amber-200 bg-amber-50/60 p-2.5 dark:border-amber-500/30 dark:bg-amber-500/10"
                    >
                      <div className="flex items-center justify-between text-[11px] font-medium text-amber-800 dark:text-amber-300">
                        <span>
                          [{hit.agent}] {hit.kind}
                        </span>
                        <span className="font-mono">L{hit.line_number}</span>
                      </div>
                      <div className="mt-1 truncate font-mono text-[10px] text-slate-500">
                        {hit.file}
                      </div>
                      <div className="mt-1 break-all font-mono text-[10px] text-slate-700 dark:text-slate-300">
                        {hit.excerpt}
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </section>
          </>
        ) : null}
      </div>

      {row.direct_dev ? (
        <div className="flex flex-wrap gap-2 border-t border-slate-200 p-4 dark:border-slate-800">
          <button
            type="button"
            disabled={busy}
            onClick={() => void onMountDevToHub(row.skill)}
            className="flex items-center gap-1.5 rounded-lg bg-indigo-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-indigo-700 disabled:opacity-50"
          >
            <Link2 className="h-3.5 w-3.5" />
            {t(lang, "btnMountToHub")}
          </button>
        </div>
      ) : (
        <div className="flex flex-wrap gap-2 border-t border-slate-200 p-4 dark:border-slate-800">
          {row.source === "dev" && (
            <button
              type="button"
              disabled={busy}
              onClick={() => void onUnmountDevFromHub(row.skill)}
              className="flex items-center gap-1.5 rounded-lg border border-violet-200 px-3 py-1.5 text-xs font-medium text-violet-700 hover:bg-violet-50 disabled:opacity-50 dark:border-violet-500/40 dark:text-violet-300 dark:hover:bg-violet-500/15"
            >
              <Unlink className="h-3.5 w-3.5" />
              {t(lang, "btnUnmountFromHub")}
            </button>
          )}
        {row.source === "hub" && (
          <button
            type="button"
            disabled={busy}
            onClick={() => onUpdate(row.skill)}
            className="flex items-center gap-1.5 rounded-lg border border-slate-200 px-3 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-50 dark:border-slate-700 dark:text-slate-200 dark:hover:bg-slate-800"
          >
            <RefreshCw className="h-3.5 w-3.5" />
            {t(lang, "btnUpdate")}
          </button>
        )}
        <button
          type="button"
          disabled={busy}
          onClick={() => onArchive(row.skill)}
          className="flex items-center gap-1.5 rounded-lg border border-indigo-200 bg-indigo-50 px-3 py-1.5 text-xs font-medium text-indigo-700 hover:bg-indigo-100 disabled:opacity-50 dark:border-indigo-500/30 dark:bg-indigo-500/15 dark:text-indigo-300"
        >
          <Archive className="h-3.5 w-3.5" />
          {t(lang, "btnArchive")}
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={() => onUninstall(row.skill)}
          className="ml-auto flex items-center gap-1.5 rounded-lg bg-rose-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-rose-700 disabled:opacity-50"
        >
          <Trash2 className="h-3.5 w-3.5" />
          {t(lang, "btnUninstall")}
        </button>
        </div>
      )}
    </div>
  );
}
