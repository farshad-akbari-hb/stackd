/**
 * useDaemon — React hook over the Tauri daemon-client commands.
 *
 * Single responsibility: maintain the daemon connection status, expose
 * `ping()` + `subscribe()` callable from any component, and surface
 * the streamed `daemon://event` notifications via a callback.
 *
 * Day 1 keeps it minimal — a single hook subscribed once at the App
 * root. Per-route hooks come in M1 along with Zustand stores.
 */

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";

import type {
  DaemonEvent,
  DaemonStatus,
  DiffMode,
  FileDiff,
  MergeAbortResult,
  MergeHappyPathResult,
  MergeHistoryEntry,
  MergeRequest,
  PingResult,
  RepoList,
  RepoSummary,
  ReposSetResult,
  RestackContinueResult,
  RestackResolveResult,
  RestackState,
  Stack,
  SubscribeResult,
} from "./types";
import type { BranchCommit } from "./generated/BranchCommit";

const EVT_STATUS = "daemon://status";
const EVT_EVENT = "daemon://event";

export interface UseDaemonOptions {
  /**
   * Optional handler invoked for every pushed event. Identity is
   * compared via `useEffect` deps — wrap in `useCallback` to avoid
   * resubscribing on every render.
   */
  onEvent?: (event: DaemonEvent) => void;
}

export interface UseDaemonResult {
  status: DaemonStatus;
  ping: () => Promise<{ result: PingResult; rttMs: number }>;
  subscribe: (channel: string) => Promise<SubscribeResult>;
  stackGet: () => Promise<Stack | null>;
  reposSet: (path: string) => Promise<ReposSetResult>;
  restackState: () => Promise<RestackState>;
  restackResolve: (path: string, content: string) => Promise<RestackResolveResult>;
  restackContinue: () => Promise<RestackContinueResult>;
  mergeRunHappyPath: (req: MergeRequest) => Promise<MergeHappyPathResult>;
  mergeAbort: (opId: string) => Promise<MergeAbortResult>;
  reposList: () => Promise<RepoList>;
  reposAdd: (path: string) => Promise<RepoSummary>;
  reposRemove: (id: string) => Promise<void>;
  reposSetActive: (id: string) => Promise<void>;
  prDiff: (branch: string, against: string, mode: DiffMode) => Promise<FileDiff[]>;
  branchCommits: (branch: string, parent: string) => Promise<BranchCommit[]>;
  historyListMerges: (opts?: {
    repoId?: string;
    limit?: number;
    offset?: number;
  }) => Promise<MergeHistoryEntry[]>;
  historyPrune: (beforeIso: string) => Promise<{ deleted: number }>;
}

export function useDaemon(options: UseDaemonOptions = {}): UseDaemonResult {
  const [status, setStatus] = useState<DaemonStatus>("connecting");

  // Hold the latest onEvent in a ref so we don't tear down the Tauri
  // listener every time the parent re-renders.
  const onEventRef = useRef<UseDaemonOptions["onEvent"]>(options.onEvent);
  onEventRef.current = options.onEvent;

  useEffect(() => {
    let unlistenStatus: UnlistenFn | undefined;
    let unlistenEvent: UnlistenFn | undefined;
    let cancelled = false;

    (async () => {
      // Seed status from the current value before any pushes arrive.
      try {
        const initial = await invoke<DaemonStatus>("daemon_status");
        if (!cancelled) setStatus(initial);
      } catch {
        // Tauri not ready yet — ignore; the status event will arrive.
      }

      // React 19 Strict Mode renders effects mount→cleanup→mount. The
      // async `listen()` calls may resolve AFTER our cleanup ran with
      // `unlistenEvent` still undefined, leaving a leaked listener that
      // gets paired with a second one on the next mount → every event
      // fires onEvent twice. Cure: after each await, check `cancelled`
      // and detach immediately if we lost the race.
      const u1 = await listen<DaemonStatus>(EVT_STATUS, (e) => {
        setStatus(e.payload);
      });
      if (cancelled) {
        u1();
      } else {
        unlistenStatus = u1;
      }
      const u2 = await listen<DaemonEvent>(EVT_EVENT, (e) => {
        onEventRef.current?.(e.payload);
      });
      if (cancelled) {
        u2();
      } else {
        unlistenEvent = u2;
      }
    })();

    return () => {
      cancelled = true;
      unlistenStatus?.();
      unlistenEvent?.();
    };
  }, []);

  const ping = useCallback(async () => {
    const t0 = performance.now();
    const result = await invoke<PingResult>("daemon_ping");
    const rttMs = performance.now() - t0;
    return { result, rttMs };
  }, []);

  const subscribe = useCallback(async (channel: string) => {
    return invoke<SubscribeResult>("daemon_subscribe", { channel });
  }, []);

  const stackGet = useCallback(async () => {
    return invoke<Stack | null>("stack_get");
  }, []);

  const reposSet = useCallback(async (path: string) => {
    return invoke<ReposSetResult>("repos_set", { path });
  }, []);

  const restackState = useCallback(async () => {
    return invoke<RestackState>("restack_state");
  }, []);

  const restackResolve = useCallback(async (path: string, content: string) => {
    return invoke<RestackResolveResult>("restack_resolve", { path, content });
  }, []);

  const restackContinue = useCallback(async () => {
    return invoke<RestackContinueResult>("restack_continue");
  }, []);

  const mergeRunHappyPath = useCallback(async (req: MergeRequest) => {
    return invoke<MergeHappyPathResult>("merge_run_happy_path", {
      bottomPrNumber: req.bottom_pr_number,
      bottomBranch: req.bottom_branch,
      trunk: req.trunk,
      strategy: req.strategy,
      useMock: req.use_mock,
      mockDependents: req.mock_dependents,
    });
  }, []);

  const mergeAbort = useCallback(async (opId: string) => {
    return invoke<MergeAbortResult>("merge_abort", { opId });
  }, []);

  const reposList = useCallback(async () => invoke<RepoList>("repos_list"), []);
  const reposAdd = useCallback(
    async (path: string) => invoke<RepoSummary>("repos_add", { path }),
    [],
  );
  const reposRemove = useCallback(
    async (id: string) => {
      await invoke("repos_remove", { id });
    },
    [],
  );
  const reposSetActive = useCallback(
    async (id: string) => {
      await invoke("repos_set_active", { id });
    },
    [],
  );

  const prDiff = useCallback(
    async (branch: string, against: string, mode: DiffMode) =>
      invoke<FileDiff[]>("pr_diff", { branch, against, mode }),
    [],
  );

  const branchCommits = useCallback(
    async (branch: string, parent: string) =>
      invoke<BranchCommit[]>("branch_commits", { branch, parent }),
    [],
  );

  const historyListMerges = useCallback(
    async (opts: { repoId?: string; limit?: number; offset?: number } = {}) =>
      invoke<MergeHistoryEntry[]>("history_list_merges", {
        repoId: opts.repoId ?? null,
        limit: opts.limit ?? null,
        offset: opts.offset ?? null,
      }),
    [],
  );

  const historyPrune = useCallback(
    async (beforeIso: string) =>
      invoke<{ deleted: number }>("history_prune", { beforeIso }),
    [],
  );

  return {
    status,
    ping,
    subscribe,
    stackGet,
    reposSet,
    restackState,
    restackResolve,
    restackContinue,
    mergeRunHappyPath,
    mergeAbort,
    reposList,
    reposAdd,
    reposRemove,
    reposSetActive,
    prDiff,
    branchCommits,
    historyListMerges,
    historyPrune,
  };
}
