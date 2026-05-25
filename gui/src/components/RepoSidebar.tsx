/**
 * RepoSidebar — list of registered repos with click-to-activate.
 *
 * Subscribes to the daemon's `repos.updated` channel and refetches on
 * any change. Add via the existing RepoPicker (kept on the active-
 * repo card). Remove with the X button next to each row.
 */

import { useCallback, useEffect, useState } from "react";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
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
      <p className="text-xs text-muted-foreground">
        No repos registered. Add one below.
      </p>
    );
  }

  return (
    <ul className="flex flex-col gap-1">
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
  return (
    <li
      className={
        "flex items-center justify-between gap-2 rounded-md border border-transparent px-2 py-1 hover:border-border " +
        (active ? "bg-muted/50" : "")
      }
    >
      <button
        className="flex flex-1 items-center gap-2 text-left"
        onClick={onActivate}
        disabled={disabled || active}
      >
        <span className={"text-sm " + (active ? "font-semibold" : "")}>
          {repo.display_name}
        </span>
        {active && <Badge variant="secondary">active</Badge>}
        {repo.stack && (
          <span className="text-xs text-muted-foreground">
            {repo.stack.branches.length} branches
          </span>
        )}
      </button>
      <Button
        variant="ghost"
        size="sm"
        onClick={onRemove}
        disabled={disabled}
        aria-label="Remove repo"
      >
        ×
      </Button>
    </li>
  );
}
