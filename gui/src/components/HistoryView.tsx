/**
 * HistoryView — recent activity for the active stack.
 *
 * Design intent: a flat table — sha · message · branch · time —
 * scanning like a `git log` against the trunk. We don't yet have a
 * per-branch commit log IPC; this view surfaces the next best thing
 * from data the daemon already exposes: each branch's open PR with
 * its title, head ref, and `last_updated` from the GitHub poller.
 *
 * When a daemon-side journal/log IPC arrives, the table swaps to
 * real commits without UI changes; the column shape is already the
 * design's target.
 */

import { useMemo } from "react";

import type { Stack } from "@/ipc";

interface HistoryViewProps {
  stack: Stack | null;
}

interface Row {
  sha: string;        // "#NN" — we don't have commit SHAs, so render PR number
  message: string;
  branch: string;
  updatedIso: string | null;
}

export function HistoryView({ stack }: HistoryViewProps) {
  const rows = useMemo<Row[]>(() => {
    if (!stack) return [];
    return stack.branches
      .filter((b) => b.name !== stack.trunk && b.pr)
      .map((b) => ({
        sha: `#${b.pr!.number}`,
        message: b.pr!.title,
        branch: b.name,
        updatedIso: b.pr!.last_updated,
      }))
      .sort((a, b) => {
        const ta = a.updatedIso ? Date.parse(a.updatedIso) : 0;
        const tb = b.updatedIso ? Date.parse(b.updatedIso) : 0;
        return tb - ta;
      });
  }, [stack]);

  return (
    <div className="h-full overflow-y-auto px-7 py-6">
      <h2 className="text-[26px] tracking-[-0.3px] text-foreground">History</h2>
      <p className="mt-1.5 max-w-xl text-[13px] text-muted-foreground">
        Recent pull-request activity on the active stack. Full per-branch
        commit log will arrive once the daemon exposes it.
      </p>

      {rows.length === 0 ? (
        <p className="mt-8 text-[13px] text-muted-foreground">
          No activity to show yet — open a stack first.
        </p>
      ) : (
        <div className="mt-6 border-t border-border-soft">
          {rows.map((r, i) => (
            <div
              key={i}
              className="grid grid-cols-[100px_1fr_200px_90px] items-baseline gap-[18px] border-b border-border-soft py-3.5"
            >
              <span className="font-mono text-[12px] text-primary">
                {r.sha}
              </span>
              <span className="truncate text-[14px] text-foreground">
                {r.message}
              </span>
              <span className="truncate font-mono text-[12px] text-muted-foreground">
                {r.branch}
              </span>
              <span className="text-right text-[12px] text-ink-faint">
                {r.updatedIso ? relativeTime(r.updatedIso) : ""}
              </span>
            </div>
          ))}
        </div>
      )}
    </div>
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
