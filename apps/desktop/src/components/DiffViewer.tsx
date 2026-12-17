import { t } from "../lib/i18n";
import type { DirDiff, FileDiffStatus, UiLanguage } from "../lib/types";

export function classifyDiffLine(
  line: string,
): "add" | "remove" | "hunk" | "header" | "context" {
  if (line.startsWith("+++") || line.startsWith("---")) return "header";
  if (line.startsWith("@@")) return "hunk";
  if (line.startsWith("+")) return "add";
  if (line.startsWith("-")) return "remove";
  return "context";
}

function statusBadge(status: FileDiffStatus): string {
  switch (status) {
    case "added":
      return "bg-emerald-100 text-emerald-800 dark:bg-emerald-500/20 dark:text-emerald-300";
    case "removed":
      return "bg-rose-100 text-rose-800 dark:bg-rose-500/20 dark:text-rose-300";
    case "modified":
      return "bg-amber-100 text-amber-800 dark:bg-amber-500/20 dark:text-amber-300";
  }
}

interface DiffViewerProps {
  diff: DirDiff;
  lang: UiLanguage;
}

export function DiffViewer({ diff, lang }: DiffViewerProps) {
  if (diff.identical) {
    return (
      <p className="rounded-lg border border-slate-200 bg-slate-50 px-3 py-2 text-xs text-slate-500 dark:border-slate-800 dark:bg-slate-900">
        {t(lang, "diffIdentical")}
      </p>
    );
  }

  return (
    <div className="space-y-3">
      <div className="text-[11px] text-slate-500 dark:text-slate-400">
        {diff.files.length} {t(lang, "diffChangedFiles")} · Hub{" "}
        <code className="font-mono">{diff.left_hash.slice(0, 10)}</code> vs Incoming{" "}
        <code className="font-mono">{diff.right_hash.slice(0, 10)}</code>
      </div>

      {diff.files.map((file) => (
        <div
          key={file.rel_path}
          className="overflow-hidden rounded-lg border border-slate-200 dark:border-slate-800"
        >
          <div className="flex items-center justify-between bg-slate-100 px-3 py-1.5 text-xs dark:bg-slate-900">
            <span className="font-mono font-medium text-slate-800 dark:text-slate-200">
              {file.rel_path}
            </span>
            <span
              className={`rounded px-1.5 py-0.5 text-[10px] font-semibold uppercase ${statusBadge(file.status)}`}
            >
              {file.status}
            </span>
          </div>

          {file.content.type === "binary" ? (
            <div className="px-3 py-2 text-xs text-slate-500 dark:text-slate-400">
              Binary file (Hub: {file.content.left_size ?? 0}B → Incoming:{" "}
              {file.content.right_size ?? 0}B)
            </div>
          ) : (
            <pre className="max-h-72 overflow-auto bg-white p-2 font-mono text-[11px] leading-relaxed dark:bg-slate-950">
              {file.content.unified_diff.split("\n").map((line, i) => {
                const kind = classifyDiffLine(line);
                const cls =
                  kind === "add"
                    ? "bg-emerald-50 text-emerald-800 dark:bg-emerald-500/15 dark:text-emerald-300"
                    : kind === "remove"
                      ? "bg-rose-50 text-rose-800 dark:bg-rose-500/15 dark:text-rose-300"
                      : kind === "hunk"
                        ? "bg-indigo-50 text-indigo-700 dark:bg-indigo-500/15 dark:text-indigo-300"
                        : kind === "header"
                          ? "font-semibold text-slate-500"
                          : "text-slate-600 dark:text-slate-400";
                return (
                  <div key={i} className={`px-2 ${cls}`}>
                    {line || " "}
                  </div>
                );
              })}
            </pre>
          )}
        </div>
      ))}
    </div>
  );
}
