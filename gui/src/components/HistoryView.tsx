/**
 * HistoryView — merged-stacked-PR history for the active repository.
 *
 * Each row is one merge-stack invocation (the daemon's `merge_op`).
 * Expanding a row reveals the PRs that landed inside it, in stack
 * order. The data comes from the journal via `history.list_merges` —
 * see `daemon/src/journal/store.rs::list_merge_history`.
 *
 * The view auto-refreshes on `merge.completed` / `merge.failed`
 * events so a freshly-merged stack appears without a manual reload.
 *
 * Empty / loading states intentionally avoid layout shift: the
 * "Stacks merged into trunk show here once the daemon records them."
 * subhead stays put across states.
 */

import { useEffect, useMemo, useState } from "react";

import { useDaemon, type DaemonEvent, type MergeHistoryEntry, type Stack } from "@/ipc";
import { useMergeHistory } from "@/hooks/useMergeHistory";

interface HistoryViewProps {
  stack: Stack | null;
}

export function HistoryView({ stack }: HistoryViewProps) {
  const { entries, loading, error, refresh } = useMergeHistory(stack?.repo_path);

  // Subscribe to merge lifecycle so the list updates without polling.
  const { subscribe } = useDaemon({
    onEvent: (event: DaemonEvent) => {
      if (event.channel === "merge.completed" || event.channel === "merge.failed") {
        refresh();
      }
    },
  });

  useEffect(() => {
    void subscribe("merge.completed").catch(() => {});
    void subscribe("merge.failed").catch(() => {});
  }, [subscribe]);

  return (
    <div className="h-full overflow-y-auto px-7 py-6">
      <h2 className="text-[26px] tracking-[-0.3px] text-foreground">History</h2>
      <p className="mt-1.5 max-w-xl text-[13px] text-muted-foreground">
        Stacks merged into trunk show here once the daemon records them.
      </p>

      <HistoryBody
        entries={entries}
        loading={loading}
        error={error}
        hasRepo={Boolean(stack?.repo_path)}
      />
    </div>
  );
}

function HistoryBody({
  entries,
  loading,
  error,
  hasRepo,
}: {
  entries: MergeHistoryEntry[];
  loading: boolean;
  error: string | null;
  hasRepo: boolean;
}) {
  if (error) {
    return (
      <p className="mt-8 text-[13px] text-destructive">
        Failed to load history: {error}
      </p>
    );
  }
  if (!hasRepo) {
    return (
      <p className="mt-8 text-[13px] text-muted-foreground">
        No active repo yet. Add one in the sidebar.
      </p>
    );
  }
  if (loading && entries.length === 0) {
    return (
      <p className="mt-8 text-[13px] text-muted-foreground">Loading…</p>
    );
  }
  if (entries.length === 0) {
    return (
      <p className="mt-8 text-[13px] text-muted-foreground">
        No merges yet for this repository.
      </p>
    );
  }
  return (
    <ul className="mt-6 divide-y divide-border-soft border-t border-border-soft">
      {entries.map((entry) => (
        <MergeOpRow key={entry.id} entry={entry} />
      ))}
    </ul>
  );
}

function MergeOpRow({ entry }: { entry: MergeHistoryEntry }) {
  const [open, setOpen] = useState(false);
  const finishedRel = useMemo(
    () => (entry.finished_at ? relativeTime(entry.finished_at) : "—"),
    [entry.finished_at],
  );

  return (
    <li>
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        className="flex w-full items-baseline gap-3 py-3.5 text-left"
        aria-expanded={open}
      >
        <span
          className="mt-[3px] inline-block w-3 font-mono text-[10px] text-muted-foreground"
          aria-hidden
        >
          {open ? "▾" : "▸"}
        </span>
        <span className="flex-1 truncate text-[14px] text-foreground">
          Merged {entry.prs.length} {entry.prs.length === 1 ? "PR" : "PRs"} into{" "}
          <span className="font-mono text-[12px] text-primary">{entry.trunk}</span>
        </span>
        <StateBadge state={entry.state} />
        <span className="w-16 text-right font-mono text-[11px] uppercase text-ink-faint">
          {entry.strategy}
        </span>
        <span className="w-20 text-right text-[12px] text-ink-faint">
          {finishedRel}
        </span>
      </button>

      {open && (
        <div className="pb-3.5 pl-6 pr-2">
          {entry.last_error && (
            <p className="mb-2 text-[12px] text-destructive">
              {entry.last_error}
            </p>
          )}
          {entry.prs.length === 0 ? (
            <p className="text-[12px] text-muted-foreground">
              No PRs reached the done state in this op.
            </p>
          ) : (
            <ul className="divide-y divide-border-soft border-t border-border-soft">
              {entry.prs.map((pr) => (
                <li
                  key={pr.seq}
                  className="grid grid-cols-[60px_1fr_140px_90px] items-baseline gap-3 py-2"
                >
                  <span className="font-mono text-[12px] text-primary">
                    {pr.pr_number == null ? "—" : `#${pr.pr_number}`}
                  </span>
                  <span className="truncate font-mono text-[12px] text-foreground">
                    {pr.branch}
                  </span>
                  <span className="truncate text-[11px] text-ink-faint">
                    seq {pr.seq}
                  </span>
                  <span className="text-right text-[11px] text-ink-faint">
                    {pr.finished_at ? relativeTime(pr.finished_at) : ""}
                  </span>
                </li>
              ))}
            </ul>
          )}
        </div>
      )}
    </li>
  );
}

function StateBadge({ state }: { state: string }) {
  const tone =
    state === "done"
      ? "bg-emerald-500/15 text-emerald-600 dark:text-emerald-400"
      : state === "failed"
        ? "bg-destructive/15 text-destructive"
        : "bg-muted text-muted-foreground";
  return (
    <span
      className={`rounded px-1.5 py-0.5 font-mono text-[10px] uppercase ${tone}`}
    >
      {state}
    </span>
  );
}

function relativeTime(iso: string): string {
  const then = Date.parse(iso);
  if (Number.isNaN(then)) return iso;
  const dSec = Math.max(0, Math.round((Date.now() - then) / 1000));
  if (dSec < 60) return `${dSec}s ago`;
  const dMin = Math.round(dSec / 60);
  if (dMin < 60) return `${dMin}m ago`;
  const dHr = Math.round(dMin / 60);
  if (dHr < 24) return `${dHr}h ago`;
  const dDay = Math.round(dHr / 24);
  return `${dDay}d ago`;
}
