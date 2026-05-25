/**
 * useMergeHistory — fetches the merge-op history for one repository.
 *
 * Single responsibility: keep a list of `MergeHistoryEntry` in sync
 * with the daemon's journal. The daemon resolves the active repo when
 * `repoPath` is empty, so callers can pass the active-stack path
 * straight through.
 *
 * Refetch triggers:
 *   - mount / repoPath change
 *   - external `bump` (e.g. after `prune`)
 *   - `merge.completed` / `merge.failed` events (caller-driven via
 *     `onMergeEvent`).
 */
import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useState } from "react";

import type { MergeHistoryEntry } from "@/ipc";

export interface UseMergeHistoryResult {
  entries: MergeHistoryEntry[];
  loading: boolean;
  error: string | null;
  /** Force a refetch (e.g. after a successful prune). */
  refresh: () => void;
  /** Drop history older than `beforeIso`. Triggers a refresh on success. */
  prune: (beforeIso: string) => Promise<number>;
}

const DEFAULT_LIMIT = 50;

export function useMergeHistory(
  /** Active stack path. When empty, the daemon falls back to its
   *  active-repo state. We still gate on a truthy value so we don't
   *  flicker an empty list before the stack loads. */
  repoPath: string | null | undefined,
  limit: number = DEFAULT_LIMIT,
): UseMergeHistoryResult {
  const [entries, setEntries] = useState<MergeHistoryEntry[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [tick, setTick] = useState(0);

  const refresh = useCallback(() => setTick((t) => t + 1), []);

  const prune = useCallback(
    async (beforeIso: string) => {
      const result = await invoke<{ deleted: number }>("history_prune", {
        beforeIso,
      });
      refresh();
      return result.deleted;
    },
    [refresh],
  );

  useEffect(() => {
    if (!repoPath) {
      setEntries([]);
      return;
    }
    let cancelled = false;
    setLoading(true);
    setError(null);
    void (async () => {
      try {
        const rows = await invoke<MergeHistoryEntry[]>("history_list_merges", {
          // null → daemon resolves the active repo, which is what we
          // want when the App also has `stack.repo_path` active.
          repoId: null,
          limit,
          offset: null,
        });
        if (!cancelled) setEntries(rows);
      } catch (err) {
        if (!cancelled) setError(String(err));
      } finally {
        if (!cancelled) setLoading(false);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [repoPath, limit, tick]);

  return { entries, loading, error, refresh, prune };
}
