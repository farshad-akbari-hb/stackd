/**
 * BranchDetail — the panel below the Pipeline timeline.
 *
 * For the trunk we show a one-line note. For a feature branch:
 *   - PR title as an italic-serif headline
 *   - mono meta line (branch · #PR · relative updated)
 *   - "Review changes →" button switching to the Review screen
 *   - optional PR body paragraph (from PullRequest.body)
 *   - two-column grid below: Files (from pr_diff) + Recent commits
 *     (from branch.commits)
 *
 * Both data sources are fetched on mount; failures fall back to a
 * one-line muted message so the rest of the panel keeps rendering.
 */

import { useEffect, useState } from "react";

import { PipelineButton } from "@/components/PipelineButton";
import { useDaemon } from "@/ipc";
import type { Branch, BranchCommit, FileDiff, Stack } from "@/ipc";

interface BranchDetailProps {
  stack: Stack;
  branch: Branch;
  onOpenReview: () => void;
}

export function BranchDetail({ stack, branch, onOpenReview }: BranchDetailProps) {
  const isTrunk = branch.name === stack.trunk;

  if (isTrunk) {
    return (
      <div className="px-7 py-6 text-sm text-muted-foreground">
        <span className="font-serif text-[18px] italic text-foreground">
          main
        </span>
        <span className="ml-3 font-mono text-[12.5px]">
          · trunk · {branch.children.length} stacked{" "}
          {branch.children.length === 1 ? "branch" : "branches"}
        </span>
      </div>
    );
  }

  const body = branch.pr?.body?.trim();
  return (
    // Design padding: 20 / 28 / 24 (top / lr / bottom).
    <div className="border-t border-border-soft px-7 pt-5 pb-6">
      <Header branch={branch} onOpenReview={onOpenReview} />
      {body && (
        // Design: margin 0 0 16, color t.muted, fontSize 14, lineHeight 1.55.
        // First line only — full body lives in the conversation tab so this
        // stays a compact summary on the Stack screen.
        <p className="mb-4 line-clamp-3 text-[14px] leading-[1.55] text-muted-foreground whitespace-pre-line">
          {body}
        </p>
      )}
      {/* Design: 2-col grid 1fr 1fr, gap 14. */}
      <div className="grid grid-cols-2 gap-3.5">
        <FileList stack={stack} branch={branch} />
        <CommitList stack={stack} branch={branch} />
      </div>
    </div>
  );
}

function Header({
  branch,
  onOpenReview,
}: {
  branch: Branch;
  onOpenReview: () => void;
}) {
  const title = branch.pr?.title ?? branch.name;
  const updated = branch.pr?.last_updated;
  const updatedText = updated ? relativeTime(updated) : null;
  // Design: header marginBottom 10, gap 16, alignItems baseline.
  return (
    <div className="mb-2.5 flex items-baseline justify-between gap-4">
      <div className="min-w-0">
        <h3 className="font-serif text-[28px] italic leading-tight tracking-[-0.3px] text-foreground">
          {title}
        </h3>
        <div className="mt-1 truncate font-mono text-[12px] text-muted-foreground">
          <span>{branch.name}</span>
          {branch.pr && <> · #{branch.pr.number}</>}
          {updatedText && <> · {updatedText}</>}
        </div>
      </div>
      <PipelineButton density="wide" onClick={onOpenReview}>
        Review changes →
      </PipelineButton>
    </div>
  );
}

/* ── Files ──────────────────────────────────────────────── */

function FileList({ stack, branch }: { stack: Stack; branch: Branch }) {
  const { prDiff } = useDaemon();
  const [files, setFiles] = useState<FileDiff[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  // Re-fetch when the branch changes. Parent (when set) is preferred so
  // the diff is just this branch's changes; falls back to trunk.
  useEffect(() => {
    let cancelled = false;
    const against = branch.parent ?? stack.trunk;
    setFiles(null);
    setError(null);
    void (async () => {
      try {
        const fs = await prDiff(branch.name, against, "vs_parent");
        if (!cancelled) setFiles(fs);
      } catch (e) {
        if (!cancelled) setError(String(e));
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [branch.name, branch.parent, stack.trunk, prDiff]);

  return (
    <div>
      <SectionLabel>Files</SectionLabel>
      {error && (
        <p className="text-[13px] text-destructive">{error}</p>
      )}
      {!error && files === null && (
        <p className="font-mono text-[12px] text-muted-foreground">loading…</p>
      )}
      {files && files.length === 0 && (
        <p className="text-[13px] text-muted-foreground">No file changes.</p>
      )}
      {files && files.length > 0 && (
        <ul className="flex flex-col">
          {files.map((f) => {
            const path = f.new_path ?? f.old_path ?? "?";
            return (
              <li
                key={path}
                // Design: padding 6 0, gap 10.
                className="flex items-center gap-2.5 border-b border-border-soft py-1.5 font-mono text-[12.5px] last:border-b-0"
              >
                <span
                  className={
                    "w-3.5 shrink-0 font-semibold " + statusColor(f.status)
                  }
                >
                  {statusLetter(f.status)}
                </span>
                <span className="min-w-0 flex-1 truncate text-foreground">
                  {path}
                </span>
                {f.additions > 0 && (
                  <span className="text-success">+{f.additions}</span>
                )}
                {f.deletions > 0 && (
                  <span className="text-destructive">−{f.deletions}</span>
                )}
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}

/* ── Commits ────────────────────────────────────────────── */

function CommitList({ stack, branch }: { stack: Stack; branch: Branch }) {
  const { branchCommits } = useDaemon();
  const [commits, setCommits] = useState<BranchCommit[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    const parent = branch.parent ?? stack.trunk;
    setCommits(null);
    setError(null);
    void (async () => {
      try {
        const cs = await branchCommits(branch.name, parent);
        if (!cancelled) setCommits(cs);
      } catch (e) {
        if (!cancelled) setError(String(e));
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [branch.name, branch.parent, stack.trunk, branchCommits]);

  return (
    <div>
      <SectionLabel>Recent commits</SectionLabel>
      {error && <p className="text-[13px] text-destructive">{error}</p>}
      {!error && commits === null && (
        <p className="font-mono text-[12px] text-muted-foreground">loading…</p>
      )}
      {commits && commits.length === 0 && (
        <p className="text-[13px] text-muted-foreground">No commits ahead of parent.</p>
      )}
      {commits && commits.length > 0 && (
        <ul className="flex flex-col">
          {commits.map((c) => (
            <li
              key={c.sha}
              // Design: padding 6 0, gap (baseline) 10.
              className="flex items-baseline gap-2.5 py-1.5 text-[13px]"
            >
              <span className="shrink-0 font-mono text-[11px] text-primary">
                {c.sha}
              </span>
              <span className="min-w-0 flex-1 truncate text-foreground">
                {c.message}
              </span>
              <span className="shrink-0 text-[11px] text-ink-faint">
                {relativeTime(c.time)}
              </span>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

function SectionLabel({ children }: { children: React.ReactNode }) {
  return (
    <div className="mb-2 font-mono text-[11px] tracking-[0.04em] text-ink-faint uppercase">
      {children}
    </div>
  );
}

function statusLetter(s: FileDiff["status"]): string {
  if (s === "ADDED") return "A";
  if (s === "MODIFIED") return "M";
  if (s === "DELETED") return "D";
  if (s === "RENAMED") return "R";
  if (s === "COPIED") return "C";
  return "·";
}

function statusColor(s: FileDiff["status"]): string {
  if (s === "ADDED") return "text-success";
  if (s === "DELETED") return "text-destructive";
  return "text-warning";
}

/** "5m ago" / "3h ago" / "2d ago" — keeps the meta line compact.
 *  Operates on an ISO-8601 string straight from the daemon's PR poller. */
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
