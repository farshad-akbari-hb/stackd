/**
 * FileTree — list of changed files with +/- counts and status.
 *
 * v0.2: flat list (no folder grouping). Folder grouping is M5
 * polish once we add the command palette and need a unified tree
 * widget anyway.
 */

import { Badge } from "@/components/ui/badge";
import type { FileDiff, FileStatus } from "@/ipc";

interface FileTreeProps {
  files: FileDiff[];
  selected: number;
  onSelect: (index: number) => void;
}

export function FileTree({ files, selected, onSelect }: FileTreeProps) {
  if (files.length === 0) {
    return (
      <p className="px-3 py-2 text-xs text-muted-foreground">
        No files changed.
      </p>
    );
  }
  return (
    <ul className="flex flex-col">
      {files.map((f, i) => (
        <li key={(f.new_path ?? f.old_path ?? "") + i}>
          <button
            onClick={() => onSelect(i)}
            className={
              "flex w-full items-center gap-2 px-3 py-1.5 text-left text-xs hover:bg-muted/50 " +
              (i === selected ? "bg-muted" : "")
            }
          >
            <StatusGlyph status={f.status} />
            <span className="truncate font-mono">
              {f.new_path ?? f.old_path ?? "(unknown)"}
            </span>
            <span className="ml-auto flex items-center gap-1 font-mono">
              <span className="text-emerald-600 dark:text-emerald-400">+{f.additions}</span>
              <span className="text-rose-600 dark:text-rose-400">-{f.deletions}</span>
            </span>
          </button>
        </li>
      ))}
    </ul>
  );
}

function StatusGlyph({ status }: { status: FileStatus }) {
  if (status === "ADDED") return <Badge variant="secondary">A</Badge>;
  if (status === "DELETED") return <Badge variant="destructive">D</Badge>;
  if (status === "RENAMED") return <Badge variant="outline">R</Badge>;
  if (status === "COPIED") return <Badge variant="outline">C</Badge>;
  if (status === "MODE_ONLY") return <Badge variant="outline">T</Badge>;
  return <Badge variant="outline">M</Badge>;
}
