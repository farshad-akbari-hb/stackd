/**
 * M0 Day 2 surface — proves the FS watch → stack refresh → push event
 * → React update pipeline. Adds a RepoPicker and StackTree on top of
 * the Day 1 Ping/Tick cards (those stay so we keep the M0 Day 1 exit
 * criterion regressable).
 */

import { useCallback, useEffect, useState } from "react";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Separator } from "@/components/ui/separator";
import { ConflictView } from "@/components/ConflictView";
import { MergeBottomPr } from "@/components/MergeBottomPr";
import { RepoPicker } from "@/components/RepoPicker";
import { RepoSidebar } from "@/components/RepoSidebar";
import { StackTree } from "@/components/StackTree";
import {
  useDaemon,
  type DaemonEvent,
  type PingResult,
  type Stack,
  type TestTickData,
} from "@/ipc";

interface PingState {
  result: PingResult;
  rttMs: number;
  at: number;
}

function App() {
  const [tickCount, setTickCount] = useState<number | null>(null);
  const [lastPing, setLastPing] = useState<PingState | null>(null);
  const [pingError, setPingError] = useState<string | null>(null);
  const [subscriptionId, setSubscriptionId] = useState<string | null>(null);

  const [stack, setStack] = useState<Stack | null>(null);
  const [stackError, setStackError] = useState<string | null>(null);
  const [stackSubId, setStackSubId] = useState<string | null>(null);

  const onEvent = useCallback((event: DaemonEvent) => {
    if (event.channel === "test_tick") {
      const data = event.data as TestTickData;
      setTickCount(data.count);
    } else if (event.channel === "stack.updated" || event.channel === "repos.updated") {
      // Don't trust the event payload as full state — re-fetch.
      void refreshStack();
    }
  }, []);

  const { status, ping, subscribe, stackGet, reposAdd } = useDaemon({ onEvent });

  const refreshStack = useCallback(async () => {
    try {
      const s = await stackGet();
      setStack(s);
      setStackError(null);
    } catch (err) {
      setStackError(String(err));
    }
  }, [stackGet]);

  // Subscribe to test_tick once per connection.
  useEffect(() => {
    if (status !== "connected" || subscriptionId) return;
    let cancelled = false;
    subscribe("test_tick")
      .then((r) => !cancelled && setSubscriptionId(r.subscription_id))
      .catch((err) => console.error("subscribe test_tick failed", err));
    return () => {
      cancelled = true;
    };
  }, [status, subscriptionId, subscribe]);

  // Subscribe to stack.updated once per connection + seed the cache.
  useEffect(() => {
    if (status !== "connected" || stackSubId) return;
    let cancelled = false;
    subscribe("stack.updated")
      .then((r) => {
        if (!cancelled) setStackSubId(r.subscription_id);
        return refreshStack();
      })
      .catch((err) => console.error("subscribe stack.updated failed", err));
    return () => {
      cancelled = true;
    };
  }, [status, stackSubId, subscribe, refreshStack]);

  useEffect(() => {
    if (status === "disconnected") {
      setSubscriptionId(null);
      setTickCount(null);
      setStackSubId(null);
      setStack(null);
    }
  }, [status]);

  const onPing = useCallback(async () => {
    setPingError(null);
    try {
      const r = await ping();
      setLastPing({ ...r, at: Date.now() });
    } catch (err) {
      setPingError(String(err));
    }
  }, [ping]);

  const onSelectRepo = useCallback(
    async (path: string) => {
      await reposAdd(path);
      await refreshStack();
    },
    [reposAdd, refreshStack],
  );

  return (
    <main className="flex min-h-screen flex-col items-center bg-background text-foreground">
      <header className="mt-10 flex flex-col items-center gap-3">
        <div className="flex items-center gap-3">
          <h1 className="text-3xl font-semibold tracking-tight">stackd</h1>
          <Badge variant="secondary">v0.0.0 · M1 W2</Badge>
        </div>
        <StatusBanner status={status} />
      </header>

      <Separator className="my-6 w-1/2" />

      <section className="flex w-full max-w-2xl flex-col items-stretch gap-6 px-6 pb-12">
        <Card title="Repositories" subtitle="Registered repos. Click to activate; × to remove.">
          <div className="flex flex-col gap-3">
            <RepoSidebar />
            <RepoPicker onSelect={onSelectRepo} disabled={status !== "connected"} />
          </div>
        </Card>

        <Card
          title="Stack"
          subtitle={
            stack
              ? `${stack.branches.length} branches · trunk ${stack.trunk}`
              : "no active repo yet"
          }
        >
          {stackError ? (
            <p className="text-sm text-destructive">{stackError}</p>
          ) : stack ? (
            <StackTree stack={stack} />
          ) : (
            <p className="text-sm text-muted-foreground">
              Set a repo above (or start the daemon with STACKD_REPO) to see the tree.
            </p>
          )}
        </Card>

        <Card title="Ping" subtitle="Round-trip request/response to the daemon">
          <div className="flex items-center justify-between gap-4">
            <Button onClick={onPing} disabled={status !== "connected"}>
              Send ping
            </Button>
            <PingReadout lastPing={lastPing} error={pingError} />
          </div>
        </Card>

        <Card
          title="test_tick subscription"
          subtitle="Daemon publishes once per second"
        >
          <div className="flex items-center justify-between gap-4">
            <span className="text-sm text-muted-foreground">
              {subscriptionId ? `subscription: ${subscriptionId}` : "not subscribed"}
            </span>
            <span className="font-mono text-2xl tabular-nums">{tickCount ?? "—"}</span>
          </div>
        </Card>

        <Card
          title="Restack conflict"
          subtitle="M0 Day 4 — live restack state from the daemon; fixture content when idle"
        >
          <ConflictView />
        </Card>

        <Card
          title="Merge bottom PR"
          subtitle="M0 Day 5 — happy-path orchestrator; default mock mode records call sequence"
        >
          <MergeBottomPr />
        </Card>
      </section>
    </main>
  );
}

function StatusBanner({ status }: { status: ReturnType<typeof useDaemon>["status"] }) {
  if (status === "connected") {
    return <Badge>Connected to daemon</Badge>;
  }
  if (status === "connecting") {
    return <Badge variant="secondary">Connecting…</Badge>;
  }
  return <Badge variant="destructive">Disconnected — retrying</Badge>;
}

interface CardProps {
  title: string;
  subtitle?: string;
  children: React.ReactNode;
}

function Card({ title, subtitle, children }: CardProps) {
  return (
    <article className="flex flex-col gap-3 rounded-lg border border-border bg-card p-5">
      <header className="flex flex-col gap-1">
        <h2 className="text-sm font-medium">{title}</h2>
        {subtitle && <p className="text-xs text-muted-foreground">{subtitle}</p>}
      </header>
      {children}
    </article>
  );
}

function PingReadout({
  lastPing,
  error,
}: {
  lastPing: PingState | null;
  error: string | null;
}) {
  if (error) {
    return <span className="text-sm text-destructive">{error}</span>;
  }
  if (!lastPing) {
    return <span className="text-sm text-muted-foreground">no ping yet</span>;
  }
  return (
    <div className="flex flex-col items-end text-sm">
      <span className="font-mono tabular-nums">{lastPing.rttMs.toFixed(2)} ms</span>
      <span className="text-xs text-muted-foreground">
        daemon v{lastPing.result.daemon_version}
      </span>
    </div>
  );
}

export default App;
