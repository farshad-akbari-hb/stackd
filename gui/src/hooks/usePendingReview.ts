/**
 * usePendingReview — local draft buffer for inline-review comments.
 *
 * The buffer lives in localStorage under
 *   `stackd:pending-review:{prNumber}`
 * so a tab reload or app restart doesn't blow away in-progress
 * feedback. One buffer per PR; drafts on PR #1 don't leak into PR #2.
 *
 * Drafts are keyed by `{side}:{path}:{line}` — uniquely identifies a
 * position in the diff. A second comment on the same line on the same
 * side replaces the first one (the user's editing, not appending).
 *
 * The buffer is *not* the source of truth for posted comments — once
 * `submit_review` succeeds, `clear()` empties it and the threads
 * appear on the next ConversationTab refresh.
 */

import { useCallback, useEffect, useState } from "react";

import type { DraftComment } from "@/ipc";

interface PendingReviewApi {
  drafts: DraftComment[];
  add: (draft: DraftComment) => void;
  remove: (key: DraftKey) => void;
  clear: () => void;
  getFor: (key: DraftKey) => DraftComment | undefined;
}

export interface DraftKey {
  path: string;
  line: number;
  side: string;
}

function storageKey(prNumber: number): string {
  return `stackd:pending-review:${prNumber}`;
}

function loadDrafts(prNumber: number): DraftComment[] {
  if (typeof window === "undefined") return [];
  try {
    const raw = window.localStorage.getItem(storageKey(prNumber));
    if (!raw) return [];
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    // Defensive: filter to entries that actually look like DraftComment.
    return parsed.filter(
      (d): d is DraftComment =>
        typeof d === "object" &&
        d !== null &&
        typeof (d as DraftComment).path === "string" &&
        typeof (d as DraftComment).line === "number" &&
        typeof (d as DraftComment).side === "string" &&
        typeof (d as DraftComment).body === "string",
    );
  } catch {
    return [];
  }
}

function saveDrafts(prNumber: number, drafts: DraftComment[]) {
  try {
    if (drafts.length === 0) {
      window.localStorage.removeItem(storageKey(prNumber));
    } else {
      window.localStorage.setItem(storageKey(prNumber), JSON.stringify(drafts));
    }
  } catch {
    // best-effort
  }
}

function sameKey(a: DraftKey, b: DraftKey): boolean {
  return a.side === b.side && a.path === b.path && a.line === b.line;
}

export function usePendingReview(prNumber: number): PendingReviewApi {
  // Initialize lazily from localStorage so a remount on the same PR
  // restores the user's drafts.
  const [drafts, setDrafts] = useState<DraftComment[]>(() =>
    loadDrafts(prNumber),
  );

  // Re-load whenever the PR changes (user navigated to a different PR).
  // We intentionally don't merge: each PR has its own buffer.
  useEffect(() => {
    setDrafts(loadDrafts(prNumber));
  }, [prNumber]);

  // Persist on every change. Empty array → remove the key entirely so
  // localStorage doesn't accumulate dead PR entries.
  useEffect(() => {
    saveDrafts(prNumber, drafts);
  }, [prNumber, drafts]);

  const add = useCallback((draft: DraftComment) => {
    setDrafts((cur) => {
      const next = cur.filter((d) => !sameKey(d, draft));
      next.push(draft);
      return next;
    });
  }, []);

  const remove = useCallback((key: DraftKey) => {
    setDrafts((cur) => cur.filter((d) => !sameKey(d, key)));
  }, []);

  const clear = useCallback(() => {
    setDrafts([]);
  }, []);

  const getFor = useCallback(
    (key: DraftKey) => drafts.find((d) => sameKey(d, key)),
    [drafts],
  );

  return { drafts, add, remove, clear, getFor };
}
