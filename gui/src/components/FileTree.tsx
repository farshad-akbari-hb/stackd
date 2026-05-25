/**
 * FileTree — folder-grouped tree view of changed files.
 *
 * Each path (e.g. "src/foo/bar.ts") is split on "/" and walked into a
 * nested tree where folders are collapsible and files are leaves.
 * Siblings are sorted folders-first, then alphabetically — IDE
 * convention.
 *
 * Selection is still index-based against the original `files` array
 * so this swap stays drop-in for `PrDetail`. Collapsed-folder state
 * lives in React state (a `Set<string>` of folder paths); v1 keeps
 * it ephemeral, persistence comes when we see usage demand.
 *
 * Two view modes (user-toggleable, persisted via localStorage):
 *   tree — the default, grouped + collapsible (see above)
 *   flat — files in their original diff order with full paths, no
 *          folder nodes. Selection still index-based against `files`.
 *
 * Rendering (tree mode):
 *   ▾ src              folder rows show a chevron toggle
 *     ▾ components
 *       A  Button.tsx  +12
 *       M  Card.tsx    +3  −1
 *     M  index.ts      +2  −0
 *   A  README.md       +8         file rows show status + path + ±
 */

import { useMemo, useState } from "react";

import type { FileDiff, FileStatus } from "@/ipc";

/* ─── tree model ─────────────────────────────────────────── */

type TreeNode =
  | { kind: "folder"; name: string; path: string; children: TreeNode[] }
  | {
      kind: "file";
      name: string;
      path: string;
      index: number;
      file: FileDiff;
    };

type Bucket = {
  files: Map<string, { index: number; file: FileDiff }>;
  folders: Map<string, Bucket>;
};

function buildTree(files: FileDiff[]): TreeNode[] {
  const root: Bucket = { files: new Map(), folders: new Map() };

  files.forEach((f, i) => {
    const fullPath = f.new_path ?? f.old_path ?? "?";
    const parts = fullPath.split("/").filter((p) => p.length > 0);
    if (parts.length === 0) return;
    let cur = root;
    // Descend into folders, creating buckets on the way.
    for (let p = 0; p < parts.length - 1; p++) {
      const seg = parts[p];
      let next = cur.folders.get(seg);
      if (!next) {
        next = { files: new Map(), folders: new Map() };
        cur.folders.set(seg, next);
      }
      cur = next;
    }
    const leaf = parts[parts.length - 1];
    cur.files.set(leaf, { index: i, file: f });
  });

  return flattenBucket(root, "");
}

function flattenBucket(bucket: Bucket, prefix: string): TreeNode[] {
  const folders: TreeNode[] = Array.from(bucket.folders.keys())
    .sort()
    .map((name) => {
      const path = prefix ? `${prefix}/${name}` : name;
      return {
        kind: "folder" as const,
        name,
        path,
        children: flattenBucket(bucket.folders.get(name)!, path),
      };
    });
  const filesArr: TreeNode[] = Array.from(bucket.files.keys())
    .sort()
    .map((name) => {
      const entry = bucket.files.get(name)!;
      const path = prefix ? `${prefix}/${name}` : name;
      return {
        kind: "file" as const,
        name,
        path,
        index: entry.index,
        file: entry.file,
      };
    });
  return [...folders, ...filesArr];
}

/** Collect every folder path in the tree, depth-first. Used by the
 *  "collapse all" action to seed the collapsed-Set in one shot. */
function collectFolderPaths(nodes: TreeNode[]): string[] {
  const out: string[] = [];
  const walk = (ns: TreeNode[]) => {
    for (const n of ns) {
      if (n.kind === "folder") {
        out.push(n.path);
        walk(n.children);
      }
    }
  };
  walk(nodes);
  return out;
}

/* ─── view-mode persistence ────────────────────────────────
 * Persist only the mode (tree/flat); collapsed-folder state stays
 * ephemeral so a fresh session shows everything expanded.
 */
type ViewMode = "tree" | "flat";
const VIEW_MODE_KEY = "stackd:file-tree:mode";

function loadViewMode(): ViewMode {
  if (typeof window === "undefined") return "tree";
  try {
    const raw = window.localStorage.getItem(VIEW_MODE_KEY);
    return raw === "flat" ? "flat" : "tree";
  } catch {
    return "tree";
  }
}

function saveViewMode(mode: ViewMode) {
  try {
    window.localStorage.setItem(VIEW_MODE_KEY, mode);
  } catch {
    // best-effort; quotas + private-mode failures are fine to swallow
  }
}

/* ─── component ─────────────────────────────────────────── */

interface FileTreeProps {
  files: FileDiff[];
  selected: number;
  onSelect: (index: number) => void;
}

export function FileTree({ files, selected, onSelect }: FileTreeProps) {
  // Rebuild the tree only when the files change.
  const tree = useMemo(() => buildTree(files), [files]);
  const allFolderPaths = useMemo(() => collectFolderPaths(tree), [tree]);
  // Folders are open by default. We track CLOSED paths so the
  // default state requires no priming.
  const [collapsed, setCollapsed] = useState<Set<string>>(() => new Set());
  const [viewMode, setViewModeState] = useState<ViewMode>(loadViewMode);

  const setViewMode = (mode: ViewMode) => {
    setViewModeState(mode);
    saveViewMode(mode);
  };

  const toggle = (path: string) =>
    setCollapsed((cur) => {
      const next = new Set(cur);
      if (next.has(path)) next.delete(path);
      else next.add(path);
      return next;
    });

  const expandAll = () => setCollapsed(new Set());
  const collapseAll = () => setCollapsed(new Set(allFolderPaths));
  const isFullyExpanded = collapsed.size === 0;

  if (files.length === 0) {
    return (
      <p className="px-2.5 py-2 text-[11px] text-muted-foreground">
        No files changed.
      </p>
    );
  }

  // Flat mode: keep files in their original diff order (the order the
  // daemon returned them — usually git's traversal order, which often
  // clusters related changes). Show the full path so the listing
  // stays unambiguous without folder context.
  const flatNodes: TreeNode[] = files.map((f, i) => {
    const path = f.new_path ?? f.old_path ?? "?";
    const name = path.split("/").pop() || path;
    return { kind: "file", name, path, index: i, file: f };
  });

  return (
    <div className="flex flex-col gap-1.5">
      <ControlBar
        viewMode={viewMode}
        onViewMode={setViewMode}
        canToggleCollapse={allFolderPaths.length > 0}
        isFullyExpanded={isFullyExpanded}
        onExpandAll={expandAll}
        onCollapseAll={collapseAll}
      />
      <ul className="flex flex-col gap-0.5">
        {viewMode === "tree"
          ? tree.map((node) => (
              <Row
                key={node.path}
                node={node}
                depth={0}
                selected={selected}
                onSelect={onSelect}
                collapsed={collapsed}
                onToggle={toggle}
              />
            ))
          : flatNodes.map((node) => (
              <Row
                // include index so duplicate basenames don't collide
                key={`${node.path}:${node.kind === "file" ? node.index : ""}`}
                node={node}
                depth={0}
                selected={selected}
                onSelect={onSelect}
                collapsed={collapsed}
                onToggle={toggle}
                showFullPath
              />
            ))}
      </ul>
    </div>
  );
}

/* ─── header bar ───────────────────────────────────────────
 * Two compact controls: view mode (tree/flat) + an expand/collapse
 * toggle that's only meaningful in tree mode. Border-b gives a soft
 * separation from the list below.
 */
interface ControlBarProps {
  viewMode: ViewMode;
  onViewMode: (mode: ViewMode) => void;
  canToggleCollapse: boolean;
  isFullyExpanded: boolean;
  onExpandAll: () => void;
  onCollapseAll: () => void;
}

function ControlBar({
  viewMode,
  onViewMode,
  canToggleCollapse,
  isFullyExpanded,
  onExpandAll,
  onCollapseAll,
}: ControlBarProps) {
  return (
    <div className="flex items-center justify-between gap-2 border-b border-border-soft pb-1.5">
      <div className="flex gap-1">
        <ModePill active={viewMode === "tree"} onClick={() => onViewMode("tree")}>
          tree
        </ModePill>
        <ModePill active={viewMode === "flat"} onClick={() => onViewMode("flat")}>
          flat
        </ModePill>
      </div>
      {viewMode === "tree" && canToggleCollapse && (
        <button
          type="button"
          onClick={isFullyExpanded ? onCollapseAll : onExpandAll}
          className="font-mono text-[11px] text-muted-foreground transition-colors hover:text-foreground"
        >
          {isFullyExpanded ? "collapse all" : "expand all"}
        </button>
      )}
    </div>
  );
}

function ModePill({
  active,
  onClick,
  children,
}: {
  active: boolean;
  onClick: () => void;
  children: React.ReactNode;
}) {
  // Matches PrDetail's PillToggle aesthetic — mono, small, soft
  // border. The inactive variant intentionally leans muted so the
  // active state reads as the selected mode without shouting.
  return (
    <button
      type="button"
      onClick={onClick}
      aria-pressed={active}
      className={
        "rounded-md border px-2 py-0.5 font-mono text-[11px] transition-colors " +
        (active
          ? "border-primary/40 bg-card text-foreground"
          : "border-border-soft bg-transparent text-muted-foreground hover:text-foreground")
      }
    >
      {children}
    </button>
  );
}

interface RowProps {
  node: TreeNode;
  depth: number;
  selected: number;
  onSelect: (index: number) => void;
  collapsed: Set<string>;
  onToggle: (path: string) => void;
  /** Flat-mode flag — show full path on file rows. Tree mode keeps
   *  just the basename since folders give context. */
  showFullPath?: boolean;
}

function Row({
  node,
  depth,
  selected,
  onSelect,
  collapsed,
  onToggle,
  showFullPath,
}: RowProps) {
  // 12px of indent per nesting level. Files get a chevron-width's
  // worth of extra padding so their status letter visually aligns
  // with folder names at the same depth.
  const indent = depth * 12;

  if (node.kind === "folder") {
    const isOpen = !collapsed.has(node.path);
    return (
      <li>
        <button
          type="button"
          onClick={() => onToggle(node.path)}
          className="flex w-full items-center gap-1 rounded-md px-2.5 py-1 text-left transition-colors hover:bg-muted/60"
          style={{ paddingLeft: indent + 6 }}
          aria-expanded={isOpen}
        >
          <Chevron open={isOpen} />
          <span className="truncate font-mono text-[12px] text-foreground">
            {node.name}
          </span>
        </button>
        {isOpen && (
          <ul className="flex flex-col gap-0.5">
            {node.children.map((child) => (
              <Row
                key={child.path}
                node={child}
                depth={depth + 1}
                selected={selected}
                onSelect={onSelect}
                collapsed={collapsed}
                onToggle={onToggle}
                showFullPath={showFullPath}
              />
            ))}
          </ul>
        )}
      </li>
    );
  }

  const isSelected = node.index === selected;
  const f = node.file;
  return (
    <li>
      <button
        type="button"
        onClick={() => onSelect(node.index)}
        title={node.path}
        className={
          "flex w-full items-center gap-2 rounded-md py-2 pr-2.5 text-left transition-colors " +
          (isSelected ? "bg-[var(--sel-bg)] text-foreground" : "hover:bg-muted/60")
        }
        // The status letter slot replaces the chevron's space at this
        // depth, so files line up visually with folder names.
        style={{ paddingLeft: indent + 6 + /* chevron */ 14 - /* status w */ 12 }}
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
          {showFullPath ? node.path : node.name}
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
  );
}

/* ─── helpers ──────────────────────────────────────────── */

function Chevron({ open }: { open: boolean }) {
  // 10×10 caret. CSS rotation lets one element handle both states
  // and animate cleanly if we later add transition-transform.
  return (
    <svg
      width="10"
      height="10"
      viewBox="0 0 10 10"
      className={"shrink-0 text-ink-faint transition-transform " + (open ? "rotate-90" : "")}
      aria-hidden="true"
    >
      <path d="M3 1.5 L7 5 L3 8.5" stroke="currentColor" strokeWidth="1.4" fill="none" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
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
