/**
 * M0 Day 1 surface — proves the daemon ↔ shell ↔ React pipeline.
 *
 * Shows:
 *   - daemon status banner (connecting / connected / disconnected)
 *   - Ping button → round-trip latency + daemon version
 *   - test_tick subscription counter that increments daemon-side
 *
 * Real stack-view UI lands in M0 Day 2 (Phase 3).
 */

import { useCallback, useEffect, useState } from "react";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Separator } from "@/components/ui/separator";
import {
  useDaemon,
  type DaemonEvent,
  type PingResult,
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

  // Stable handler so the listener doesn't churn.
  const onEvent = useCallback((event: DaemonEvent) => {
    if (event.channel === "test_tick") {
      const data = event.data as TestTickData;
      setTickCount(data.count);
    }
  }, []);

  const { status, ping, subscribe } = useDaemon({ onEvent });

  // Subscribe once on first connect; resubscribe on reconnect.
  useEffect(() => {
    if (status !== "connected" || subscriptionId) return;
    let cancelled = false;
    subscribe("test_tick")
      .then((r) => !cancelled && setSubscriptionId(r.subscription_id))
      .catch((err) => console.error("subscribe failed", err));
    return () => {
      cancelled = true;
    };
  }, [status, subscriptionId, subscribe]);

  // Clear the sub id when the daemon goes away so the next connect
  // gets a fresh subscription.
  useEffect(() => {
    if (status === "disconnected") {
      setSubscriptionId(null);
      setTickCount(null);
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

  return (
    <main className="flex min-h-screen flex-col items-center bg-background text-foreground">
      <header className="mt-12 flex flex-col items-center gap-3">
        <div className="flex items-center gap-3">
          <h1 className="text-3xl font-semibold tracking-tight">stackd</h1>
          <Badge variant="secondary">v0.0.0 · M0 Day 1</Badge>
        </div>
        <StatusBanner status={status} />
      </header>

      <Separator className="my-8 w-1/2" />

      <section className="flex w-full max-w-xl flex-col items-stretch gap-6 px-6">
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
          subtitle="Daemon publishes once per second; counter increments from pushed events"
        >
          <div className="flex items-center justify-between gap-4">
            <span className="text-sm text-muted-foreground">
              {subscriptionId
                ? `subscription: ${subscriptionId}`
                : "not subscribed"}
            </span>
            <span className="font-mono text-2xl tabular-nums">
              {tickCount ?? "—"}
            </span>
          </div>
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
        {subtitle && (
          <p className="text-xs text-muted-foreground">{subtitle}</p>
        )}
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
