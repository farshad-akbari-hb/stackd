/**
 * FileTree — list of changed files (Pipeline redesign).
 *
 * Flat list (no folder grouping) — matches the design's left rail
 * for the Review screen. Selected row gets the brand-soft `--sel-bg`
 * background; status letter is one of the design's semantic colors
 * (success / warning / destructive); +/- counts are tabular.
 */

import type { FileDiff, FileStatus } from "@/ipc";

interface FileTreeProps {
  files: FileDiff[];
  selected: number;
  onSelect: (index: number) => void;
}

export function FileTree({ files, selected, onSelect }: FileTreeProps) {
  if (files.length === 0) {
    return (
      <p className="px-2.5 py-2 text-[11px] text-muted-foreground">
        No files changed.
      </p>
    );
  }
  return (
    <ul className="flex flex-col gap-0.5">
      {files.map((f, i) => (
        <li key={(f.new_path ?? f.old_path ?? "") + i}>
          <button
            onClick={() => onSelect(i)}
            className={
              // Design: padding 8 10, borderRadius 6 (rounded-md), marginBottom 2.
              "flex w-full items-center gap-2 rounded-md px-2.5 py-2 text-left transition-colors " +
              (i === selected
                ? "bg-[var(--sel-bg)] text-foreground"
                : "hover:bg-muted/60")
            }
          >
            <span
              className={
                "w-3 shrink-0 font-mono text-[10px] font-semibold " +
                statusColor(f.status)
              }
            >
              {statusLetter(f.status)}
            </span>
            <span className="min-w-0 flex-1 truncate font-mono text-[12px] text-foreground">
              {f.new_path ?? f.old_path ?? "(unknown)"}
            </span>
            {f.additions > 0 && (
              <span className="font-mono text-[10px] text-success">
                +{f.additions}
              </span>
            )}
            {f.deletions > 0 && (
              <span className="font-mono text-[10px] text-destructive">
                −{f.deletions}
              </span>
            )}
          </button>
        </li>
      ))}
    </ul>
  );
}

function statusLetter(s: FileStatus): string {
  if (s === "ADDED") return "A";
  if (s === "MODIFIED") return "M";
  if (s === "DELETED") return "D";
  if (s === "RENAMED") return "R";
  if (s === "COPIED") return "C";
  if (s === "MODE_ONLY") return "T";
  return "·";
}

function statusColor(s: FileStatus): string {
  if (s === "ADDED") return "text-success";
  if (s === "DELETED") return "text-destructive";
  return "text-warning";
}
