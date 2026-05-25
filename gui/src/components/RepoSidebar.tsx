/**
 * RepoSidebar — list of registered repos, Pipeline-redesign card style.
 *
 * Each row is a card: status dot (green/amber/red per daemon connection)
 * + display name in mono + meta line "N branches · synced". Active card
 * has the brand-soft halo + accent border. Hover-only remove button so
 * the sidebar stays calm.
 *
 * Subscribes to `repos.updated`; refetches on push.
 */

import { useCallback, useEffect, useState } from "react";

import {
  useDaemon,
  type DaemonEvent,
  type RepoList,
  type RepoSummary,
} from "@/ipc";

export function RepoSidebar() {
  const onEvent = useCallback((event: DaemonEvent) => {
    if (event.channel === "repos.updated") {
      void refresh();
    }
  }, []);

  const { status, reposList, reposRemove, reposSetActive, subscribe } =
    useDaemon({ onEvent });
  const [list, setList] = useState<RepoList>({ repos: [], active_id: null });
  const [busy, setBusy] = useState(false);

  const refresh = useCallback(async () => {
    try {
      setList(await reposList());
    } catch (err) {
      console.warn("repos.list failed", err);
    }
  }, [reposList]);

  useEffect(() => {
    if (status !== "connected") return;
    void refresh();
    void subscribe("repos.updated").catch(() => {});
  }, [status, refresh, subscribe]);

  const onActivate = useCallback(
    async (id: string) => {
      setBusy(true);
      try {
        await reposSetActive(id);
        await refresh();
      } finally {
        setBusy(false);
      }
    },
    [reposSetActive, refresh],
  );

  const onRemove = useCallback(
    async (id: string) => {
      setBusy(true);
      try {
        await reposRemove(id);
        await refresh();
      } finally {
        setBusy(false);
      }
    },
    [reposRemove, refresh],
  );

  if (list.repos.length === 0) {
    return (
      <p className="text-[11px] leading-relaxed text-muted-foreground">
        No repos registered yet.
      </p>
    );
  }

  return (
    <ul className="flex flex-col gap-2">
      {list.repos.map((r) => (
        <RepoRow
          key={r.id}
          repo={r}
          active={list.active_id === r.id}
          onActivate={() => onActivate(r.id)}
          onRemove={() => onRemove(r.id)}
          disabled={busy}
        />
      ))}
    </ul>
  );
}

interface RepoRowProps {
  repo: RepoSummary;
  active: boolean;
  onActivate: () => void;
  onRemove: () => void;
  disabled: boolean;
}

function RepoRow({ repo, active, onActivate, onRemove, disabled }: RepoRowProps) {
  const branchCount = repo.stack?.branches.length ?? 0;
  return (
    <li
      className={
        "group relative rounded-lg border bg-card transition-colors " +
        (active
          ? "border-primary/40 shadow-[0_0_0_3px_var(--brand-soft)]"
          : "border-border-soft hover:border-border")
      }
    >
      <button
        type="button"
        onClick={onActivate}
        disabled={disabled || active}
        className="flex w-full flex-col items-start gap-1 px-3 py-2.5 text-left disabled:cursor-default"
      >
        <div className="flex w-full items-center gap-2">
          <span className="size-1.5 rounded-full bg-success" />
          <span className="truncate font-mono text-[13px] font-medium text-foreground">
            {repo.display_name}
          </span>
        </div>
        <span className="text-[11px] text-muted-foreground">
          {branchCount} {branchCount === 1 ? "branch" : "branches"} · synced
        </span>
      </button>
      <button
        type="button"
        onClick={onRemove}
        disabled={disabled}
        aria-label="Remove repo"
        className="absolute top-1.5 right-1.5 hidden size-5 items-center justify-center rounded text-muted-foreground hover:bg-muted hover:text-foreground group-hover:flex"
      >
        ×
      </button>
    </li>
  );
}
