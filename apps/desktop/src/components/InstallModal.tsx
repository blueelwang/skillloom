import { useState } from "react";
import { X } from "lucide-react";
import { t } from "../lib/i18n";
import type { DetectedAgent, InstallOptions, UiLanguage } from "../lib/types";

interface InstallModalProps {
  open: boolean;
  agents: DetectedAgent[];
  lang: UiLanguage;
  busy: boolean;
  onClose: () => void;
  onSubmit: (source: string, opts: InstallOptions) => Promise<void>;
}

export function InstallModal({
  open,
  agents,
  lang,
  busy,
  onClose,
  onSubmit,
}: InstallModalProps) {
  const [source, setSource] = useState("");
  const [selectedAgents, setSelectedAgents] = useState<string[]>([]);
  const [linkAsDev, setLinkAsDev] = useState(false);
  const [force, setForce] = useState(false);

  if (!open) return null;

  const dedicatedAgents = agents.filter(
    (a) => a.spec.discovery === "dedicated_dir",
  );

  const toggleAgent = (id: string) => {
    setSelectedAgents((prev) =>
      prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id],
    );
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!source.trim()) return;
    await onSubmit(source.trim(), {
      select_skills: [],
      target_agents: selectedAgents,
      link_as_dev: linkAsDev,
      force,
    });
    setSource("");
    setSelectedAgents([]);
    setLinkAsDev(false);
    setForce(false);
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 p-4 backdrop-blur-xs">
      <div className="w-full max-w-lg rounded-xl border border-slate-200 bg-white shadow-xl dark:border-slate-800 dark:bg-slate-900">
        <div className="flex items-center justify-between border-b border-slate-200 px-5 py-3.5 dark:border-slate-800">
          <h2 className="text-sm font-semibold">{t(lang, "installModalTitle")}</h2>
          <button
            type="button"
            onClick={onClose}
            className="rounded p-1 text-slate-400 hover:bg-slate-100 hover:text-slate-600 dark:hover:bg-slate-800"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <form onSubmit={handleSubmit} className="space-y-4 p-5">
          <div>
            <input
              type="text"
              value={source}
              onChange={(e) => setSource(e.target.value)}
              placeholder={t(lang, "installSourcePlaceholder")}
              className="w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-xs text-slate-900 placeholder:text-slate-400 focus:border-indigo-500 focus:outline-none dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              autoFocus
            />
          </div>

          <div className="space-y-2 text-xs text-slate-600 dark:text-slate-300">
            <label className="flex cursor-pointer items-center gap-2">
              <input
                type="checkbox"
                checked={linkAsDev}
                onChange={(e) => setLinkAsDev(e.target.checked)}
                className="rounded border-slate-300 text-indigo-600"
              />
              {t(lang, "installLinkDev")}
            </label>
            <label className="flex cursor-pointer items-center gap-2">
              <input
                type="checkbox"
                checked={force}
                onChange={(e) => setForce(e.target.checked)}
                className="rounded border-slate-300 text-indigo-600"
              />
              {t(lang, "installForce")}
            </label>
          </div>

          {dedicatedAgents.length > 0 && (
            <div>
              <p className="mb-2 text-xs font-medium text-slate-700 dark:text-slate-300">
                {t(lang, "installTargets")}
              </p>
              <div className="flex flex-wrap gap-2">
                {dedicatedAgents.map((a) => {
                  const active = selectedAgents.includes(a.spec.id);
                  return (
                    <button
                      key={a.spec.id}
                      type="button"
                      onClick={() => toggleAgent(a.spec.id)}
                      className={`rounded-md border px-2.5 py-1 text-xs font-medium transition-colors ${
                        active
                          ? "border-indigo-500 bg-indigo-50 text-indigo-700 dark:bg-indigo-500/20 dark:text-indigo-300"
                          : "border-slate-200 bg-slate-50 text-slate-600 hover:bg-slate-100 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-300"
                      }`}
                    >
                      {a.spec.display_name}
                    </button>
                  );
                })}
              </div>
            </div>
          )}

          <div className="flex justify-end gap-2 pt-2">
            <button
              type="button"
              onClick={onClose}
              className="rounded-lg border border-slate-200 px-3.5 py-1.5 text-xs font-medium text-slate-600 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-300 dark:hover:bg-slate-800"
            >
              {t(lang, "cancel")}
            </button>
            <button
              type="submit"
              disabled={busy || !source.trim()}
              className="rounded-lg bg-indigo-600 px-4 py-1.5 text-xs font-medium text-white hover:bg-indigo-700 disabled:opacity-50"
            >
              {t(lang, "installSubmit")}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
