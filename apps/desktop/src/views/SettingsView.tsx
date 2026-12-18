import { useEffect, useState } from "react";
import { FolderPlus, Save, Trash2 } from "lucide-react";
import { t } from "../lib/i18n";
import type {
  AbsorbPolicy,
  AppSettings,
  DetectedAgent,
  UiLanguage,
} from "../lib/types";

interface SettingsViewProps {
  settings: AppSettings;
  devRoots: string[];
  allAgents: DetectedAgent[];
  lang: UiLanguage;
  busy: boolean;
  onSave: (next: AppSettings) => Promise<void>;
  onAddDevRoot: (path: string) => Promise<void>;
  onRemoveDevRoot: (path: string) => Promise<void>;
}

export function SettingsView({
  settings,
  devRoots,
  allAgents,
  lang,
  busy,
  onSave,
  onAddDevRoot,
  onRemoveDevRoot,
}: SettingsViewProps) {
  const [draft, setDraft] = useState<AppSettings>(settings);
  const [newDevRoot, setNewDevRoot] = useState("");

  useEffect(() => {
    setDraft(settings);
  }, [settings]);

  return (
    <div className="flex h-full flex-col">
      <header className="flex items-center justify-between border-b border-slate-200 px-6 py-4 dark:border-slate-800">
        <h2 className="text-base font-semibold">{t(lang, "settingsTitle")}</h2>
        <button
          type="button"
          disabled={busy}
          onClick={() => void onSave(draft)}
          className="flex items-center gap-1.5 rounded-lg bg-indigo-600 px-4 py-1.5 text-xs font-medium text-white hover:bg-indigo-700 disabled:opacity-50"
        >
          <Save className="h-3.5 w-3.5" />
          {t(lang, "saveSettings")}
        </button>
      </header>

      <div className="flex-1 space-y-6 overflow-y-auto p-6">
        <section className="space-y-4 rounded-xl border border-slate-200 bg-white p-5 text-xs dark:border-slate-800 dark:bg-slate-900">
          <div>
            <label className="font-semibold text-slate-700 dark:text-slate-200">
              {t(lang, "watchPolicyLabel")}
            </label>
            <div className="mt-2 grid grid-cols-1 gap-2 sm:grid-cols-2">
              {(["safe_notify", "auto_safe"] as AbsorbPolicy[]).map((pol) => {
                const active = draft.watch_policy === pol;
                return (
                  <button
                    key={pol}
                    type="button"
                    onClick={() => setDraft({ ...draft, watch_policy: pol })}
                    className={`rounded-lg border p-3 text-left transition-colors ${
                      active
                        ? "border-indigo-500 bg-indigo-50/70 dark:bg-indigo-500/15"
                        : "border-slate-200 hover:bg-slate-50 dark:border-slate-800"
                    }`}
                  >
                    <div className="font-semibold">
                      {pol === "safe_notify"
                        ? t(lang, "policySafe")
                        : t(lang, "policyAuto")}
                    </div>
                    <p className="mt-1 text-[11px] text-slate-500 dark:text-slate-400">
                      {pol === "safe_notify"
                        ? t(lang, "watchPolicySafeDesc")
                        : t(lang, "watchPolicyAutoDesc")}
                    </p>
                  </button>
                );
              })}
            </div>
          </div>

          <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
            <label className="space-y-1">
              <span className="font-medium text-slate-700 dark:text-slate-300">
                {t(lang, "debounceLabel")}
              </span>
              <input
                type="number"
                min={200}
                step={100}
                value={draft.debounce_ms}
                onChange={(e) =>
                  setDraft({ ...draft, debounce_ms: Number(e.target.value) || 1500 })
                }
                className="w-full rounded-lg border border-slate-300 bg-white px-3 py-1.5 font-mono dark:border-slate-700 dark:bg-slate-950"
              />
            </label>

            <label className="space-y-1">
              <span className="font-medium text-slate-700 dark:text-slate-300">
                {t(lang, "staleDaysLabel")}
              </span>
              <input
                type="number"
                min={1}
                value={draft.stale_days}
                onChange={(e) =>
                  setDraft({ ...draft, stale_days: Number(e.target.value) || 30 })
                }
                className="w-full rounded-lg border border-slate-300 bg-white px-3 py-1.5 font-mono dark:border-slate-700 dark:bg-slate-950"
              />
            </label>

            <label className="space-y-1">
              <span className="font-medium text-slate-700 dark:text-slate-300">
                {t(lang, "heavyTokensLabel")}
              </span>
              <input
                type="number"
                min={50}
                step={10}
                value={draft.heavy_token_threshold}
                onChange={(e) =>
                  setDraft({
                    ...draft,
                    heavy_token_threshold: Number(e.target.value) || 200,
                  })
                }
                className="w-full rounded-lg border border-slate-300 bg-white px-3 py-1.5 font-mono dark:border-slate-700 dark:bg-slate-950"
              />
            </label>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-4 pt-2">
            <label className="flex cursor-pointer items-center gap-2 font-medium">
              <input
                type="checkbox"
                checked={draft.notifications_enabled}
                onChange={(e) =>
                  setDraft({ ...draft, notifications_enabled: e.target.checked })
                }
                className="rounded border-slate-300 text-indigo-600"
              />
              {t(lang, "notificationsLabel")}
            </label>

            <div className="flex items-center gap-2">
              <span className="font-medium">{t(lang, "languageLabel")}:</span>
              <select
                value={draft.language}
                onChange={(e) =>
                  setDraft({ ...draft, language: e.target.value as UiLanguage })
                }
                className="rounded-lg border border-slate-300 bg-white px-2.5 py-1 dark:border-slate-700 dark:bg-slate-950"
              >
                <option value="en">English</option>
                <option value="zh">简体中文</option>
              </select>
            </div>
          </div>
        </section>

        <section className="space-y-3 rounded-xl border border-slate-200 bg-white p-5 text-xs dark:border-slate-800 dark:bg-slate-900">
          <div>
            <h3 className="text-sm font-semibold text-slate-800 dark:text-slate-100">
              {t(lang, "devRootsTitle")}
            </h3>
            <p className="mt-1 text-[11px] leading-relaxed text-slate-500 dark:text-slate-400">
              {t(lang, "devRootsDesc")}
            </p>
          </div>

          <form
            className="flex gap-2"
            onSubmit={(e) => {
              e.preventDefault();
              const trimmed = newDevRoot.trim();
              if (!trimmed) return;
              void onAddDevRoot(trimmed).then(() => setNewDevRoot(""));
            }}
          >
            <input
              type="text"
              value={newDevRoot}
              onChange={(e) => setNewDevRoot(e.target.value)}
              placeholder={t(lang, "devRootsPlaceholder")}
              className="flex-1 rounded-lg border border-slate-300 bg-white px-3 py-1.5 font-mono text-xs focus:border-indigo-500 focus:outline-none dark:border-slate-700 dark:bg-slate-950"
            />
            <button
              type="submit"
              disabled={busy || !newDevRoot.trim()}
              className="flex items-center gap-1.5 rounded-lg bg-indigo-600 px-3.5 py-1.5 text-xs font-medium text-white hover:bg-indigo-700 disabled:opacity-50"
            >
              <FolderPlus className="h-3.5 w-3.5" />
              {t(lang, "devRootsAdd")}
            </button>
          </form>

          {devRoots.length === 0 ? (
            <p className="text-[11px] text-slate-400">{t(lang, "devRootsEmpty")}</p>
          ) : (
            <ul className="divide-y divide-slate-100 rounded-lg border border-slate-200 dark:divide-slate-800 dark:border-slate-800">
              {devRoots.map((root) => (
                <li
                  key={root}
                  className="flex items-center justify-between gap-3 px-3 py-2"
                >
                  <span className="truncate font-mono text-[11px] text-slate-700 dark:text-slate-200">
                    {root}
                  </span>
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void onRemoveDevRoot(root)}
                    className="flex shrink-0 items-center gap-1 rounded-md px-2 py-1 text-[11px] font-medium text-rose-600 hover:bg-rose-50 disabled:opacity-50 dark:text-rose-400 dark:hover:bg-rose-500/15"
                  >
                    <Trash2 className="h-3 w-3" />
                    {t(lang, "devRootsRemove")}
                  </button>
                </li>
              ))}
            </ul>
          )}
        </section>

        <section className="space-y-3">
          <h3 className="text-sm font-semibold">{t(lang, "agentsRegistryTitle")}</h3>
          <div className="overflow-hidden rounded-xl border border-slate-200 bg-white text-xs dark:border-slate-800 dark:bg-slate-900">
            <table className="w-full border-collapse text-left">
              <thead className="border-b border-slate-200 bg-slate-50 dark:border-slate-800 dark:bg-slate-950">
                <tr>
                  <th className="px-4 py-2 font-semibold">ID</th>
                  <th className="px-3 py-2 font-semibold">Agent</th>
                  <th className="px-3 py-2 font-semibold">Discovery</th>
                  <th className="px-3 py-2 font-semibold">Detected</th>
                  <th className="px-4 py-2 font-semibold">Skills Dir</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-slate-100 dark:divide-slate-800/70">
                {allAgents.map((a) => (
                  <tr key={a.spec.id}>
                    <td className="px-4 py-2 font-mono">{a.spec.id}</td>
                    <td className="px-3 py-2 font-medium">{a.spec.display_name}</td>
                    <td className="px-3 py-2 font-mono text-[11px]">
                      {a.spec.discovery}
                    </td>
                    <td className="px-3 py-2">
                      {a.home_exists || a.skills_dir_exists ? (
                        <span className="rounded bg-emerald-100 px-1.5 py-0.5 text-[10px] font-semibold text-emerald-700 dark:bg-emerald-500/20 dark:text-emerald-300">
                          Installed
                        </span>
                      ) : (
                        <span className="text-slate-400">—</span>
                      )}
                    </td>
                    <td className="max-w-xs truncate px-4 py-2 font-mono text-[11px] text-slate-500">
                      {a.spec.skills_dir ?? "(hub only)"}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </section>
      </div>
    </div>
  );
}
