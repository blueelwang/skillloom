import { useEffect, useState } from "react";
import { Download, Loader2, Search, X } from "lucide-react";
import { api } from "../lib/api";
import { t } from "../lib/i18n";
import type {
  DetectedAgent,
  InstallOptions,
  RegistrySkillHit,
  UiLanguage,
} from "../lib/types";

interface InstallModalProps {
  open: boolean;
  agents: DetectedAgent[];
  lang: UiLanguage;
  busy: boolean;
  onClose: () => void;
  onSubmit: (source: string, opts: InstallOptions) => Promise<void>;
}

function shouldAutoSearch(raw: string): boolean {
  const s = raw.trim().replace(/^["']|["']$/g, "");
  if (s.length < 2) return false;
  if (
    s.startsWith("/") ||
    s.startsWith("~") ||
    s.startsWith(".") ||
    s.startsWith("\\\\") ||
    /^[A-Za-z]:[\\/]/.test(s) ||
    s.startsWith("http://") ||
    s.startsWith("https://") ||
    s.startsWith("git@") ||
    s.includes("://") ||
    s.endsWith(".skill") ||
    s.endsWith(".zip")
  ) {
    return false;
  }
  // Already an explicit owner/repo or owner/repo@skill specifier
  if (s.includes("/") || s.includes("\\")) return false;
  return true;
}

function formatInstalls(count: number): string {
  if (count >= 1_000_000) return `${(count / 1_000_000).toFixed(1)}M`;
  if (count >= 1_000) return `${(count / 1_000).toFixed(1)}K`;
  return String(count);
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
  const [submitting, setSubmitting] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const [searching, setSearching] = useState(false);
  const [searchError, setSearchError] = useState<string | null>(null);
  const [results, setResults] = useState<RegistrySkillHit[]>([]);
  const [hasSearched, setHasSearched] = useState(false);

  useEffect(() => {
    if (!open) return;
    const trimmed = source.trim();
    if (!shouldAutoSearch(trimmed)) {
      setResults([]);
      setSearchError(null);
      setHasSearched(false);
      setSearching(false);
      return;
    }

    let cancelled = false;
    setSearching(true);
    setSearchError(null);
    const timer = setTimeout(() => {
      api
        .searchRegistrySkills(trimmed, 8)
        .then((hits) => {
          if (!cancelled) {
            setResults(hits);
            setHasSearched(true);
          }
        })
        .catch((err) => {
          if (!cancelled) {
            setResults([]);
            setSearchError(String(err));
            setHasSearched(true);
          }
        })
        .finally(() => {
          if (!cancelled) setSearching(false);
        });
    }, 300);

    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [source, open]);

  if (!open) return null;

  const dedicatedAgents = agents.filter(
    (a) => a.spec.discovery === "dedicated_dir",
  );

  const toggleAgent = (id: string) => {
    setSelectedAgents((prev) =>
      prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id],
    );
  };

  const handleSelectHit = (hit: RegistrySkillHit) => {
    setSource(hit.install_spec);
    setErrorMsg(null);
    setResults([]);
    setHasSearched(false);
  };

  const isInstalling = submitting || busy;

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!source.trim() || isInstalling) return;
    setErrorMsg(null);
    setSubmitting(true);
    try {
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
      setResults([]);
      setHasSearched(false);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setSubmitting(false);
    }
  };

  const handleClose = () => {
    setErrorMsg(null);
    setSearchError(null);
    onClose();
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 p-4 backdrop-blur-xs">
      <div className="w-full max-w-lg rounded-xl border border-slate-200 bg-white shadow-xl dark:border-slate-800 dark:bg-slate-900">
        <div className="flex items-center justify-between border-b border-slate-200 px-5 py-3.5 dark:border-slate-800">
          <h2 className="text-sm font-semibold">{t(lang, "installModalTitle")}</h2>
          <button
            type="button"
            onClick={handleClose}
            className="rounded p-1 text-slate-400 hover:bg-slate-100 hover:text-slate-600 dark:hover:bg-slate-800"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <form onSubmit={handleSubmit} className="space-y-4 p-5">
          <div className="relative">
            <Search className="pointer-events-none absolute top-2.5 left-3 h-3.5 w-3.5 text-slate-400" />
            <input
              type="text"
              value={source}
              onChange={(e) => {
                setSource(e.target.value);
                if (errorMsg) setErrorMsg(null);
              }}
              placeholder={t(lang, "installSourcePlaceholder")}
              className="w-full rounded-lg border border-slate-300 bg-white py-2 pr-8 pl-8 text-xs text-slate-900 placeholder:text-slate-400 focus:border-indigo-500 focus:outline-none dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              autoFocus
            />
            {searching && (
              <Loader2 className="absolute top-2.5 right-2.5 h-3.5 w-3.5 animate-spin text-indigo-500" />
            )}
          </div>

          {(searching || hasSearched) && (
            <div className="overflow-hidden rounded-lg border border-slate-200 bg-slate-50/70 dark:border-slate-800 dark:bg-slate-950/70">
              <div className="flex items-center justify-between border-b border-slate-200 px-3 py-1.5 text-[10px] font-semibold text-slate-500 dark:border-slate-800 dark:text-slate-400">
                <span>
                  {searching ? t(lang, "installSearching") : t(lang, "installSearchHeader")}
                </span>
                {!searching && results.length > 0 && <span>{results.length}</span>}
              </div>

              {searchError ? (
                <div className="px-3 py-2 text-[11px] text-rose-600 dark:text-rose-400">
                  {searchError}
                </div>
              ) : !searching && results.length === 0 ? (
                <div className="px-3 py-2.5 text-[11px] text-slate-400">
                  {t(lang, "installNoResults")}
                </div>
              ) : (
                <ul className="max-h-52 divide-y divide-slate-200/70 overflow-y-auto dark:divide-slate-800/70">
                  {results.map((hit) => (
                    <li key={hit.id || hit.install_spec}>
                      <button
                        type="button"
                        onClick={() => handleSelectHit(hit)}
                        className="flex w-full items-center justify-between gap-3 px-3 py-2 text-left transition-colors hover:bg-indigo-50/80 dark:hover:bg-indigo-500/15"
                      >
                        <div className="min-w-0">
                          <div className="truncate text-xs font-semibold text-slate-800 dark:text-slate-100">
                            {hit.name}
                          </div>
                          <div className="truncate font-mono text-[10px] text-slate-500 dark:text-slate-400">
                            {hit.install_spec}
                          </div>
                        </div>
                        <span className="flex shrink-0 items-center gap-1 rounded bg-slate-200/70 px-1.5 py-0.5 font-mono text-[10px] text-slate-600 dark:bg-slate-800 dark:text-slate-300">
                          <Download className="h-2.5 w-2.5" />
                          {formatInstalls(hit.installs)}
                        </span>
                      </button>
                    </li>
                  ))}
                </ul>
              )}
            </div>
          )}

          {submitting && (
            <div className="flex items-center gap-2 rounded-lg border border-indigo-200 bg-indigo-50/80 px-3 py-2 text-xs text-indigo-700 dark:border-indigo-500/30 dark:bg-indigo-500/15 dark:text-indigo-300">
              <Loader2 className="h-3.5 w-3.5 shrink-0 animate-spin" />
              <span>{t(lang, "installInProgressHint")}</span>
            </div>
          )}

          {errorMsg && (
            <div className="rounded-lg border border-rose-200 bg-rose-50 px-3 py-2 text-xs break-words text-rose-700 dark:border-rose-500/30 dark:bg-rose-500/15 dark:text-rose-300">
              {errorMsg}
            </div>
          )}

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
              disabled={submitting}
              onClick={handleClose}
              className="rounded-lg border border-slate-200 px-3.5 py-1.5 text-xs font-medium text-slate-600 hover:bg-slate-100 disabled:opacity-50 dark:border-slate-700 dark:text-slate-300 dark:hover:bg-slate-800"
            >
              {t(lang, "cancel")}
            </button>
            <button
              type="submit"
              disabled={isInstalling || !source.trim()}
              className="flex items-center gap-1.5 rounded-lg bg-indigo-600 px-4 py-1.5 text-xs font-medium text-white hover:bg-indigo-700 disabled:opacity-50"
            >
              {submitting && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
              {submitting ? t(lang, "installSubmitting") : t(lang, "installSubmit")}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
