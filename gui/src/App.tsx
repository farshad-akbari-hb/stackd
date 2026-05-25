/**
 * App shell — M1 W3 polish.
 *
 * Layout:
 *   ┌────────────────────────────────────────────────────────┐
 *   │ TopBar (title, version, status, theme, settings)       │
 *   ├──────────────┬─────────────────────────────────────────┤
 *   │ RepoSidebar  │ MainPane (active repo's stack + tools)  │
 *   │ + RepoPicker │                                          │
 *   └──────────────┴─────────────────────────────────────────┘
 *
 * The spike demos (Ping, Tick, ConflictView, MergeBottomPr) are
 * kept under a "Spike tools" collapsible at the bottom of the main
 * pane — useful for regression-checking M0 functionality while M2+
 * builds out.
 */

import { useCallback, useEffect, useState } from "react";

import { Button } from "@/components/ui/button";
import { invoke } from "@tauri-apps/api/core";

import { CommandPalette } from "@/components/CommandPalette";
import { ConflictView } from "@/components/ConflictView";
import { MergeBottomPr } from "@/components/MergeBottomPr";
import { MergeConfirmDialog, type MergeTarget } from "@/components/MergeConfirmDialog";
import { MergeProgress } from "@/components/MergeProgress";
import { OnboardingScreen } from "@/components/OnboardingScreen";
import { PrDetail } from "@/components/PrDetail";
import { RepoPicker } from "@/components/RepoPicker";
import { RepoSidebar } from "@/components/RepoSidebar";
import { StackTree } from "@/components/StackTree";
import { TopBar } from "@/components/TopBar";
import { useSettings } from "@/hooks/useSettings";
import {
  useDaemon,
  type DaemonEvent,
  type PingResult,
  type Stack,
} from "@/ipc";
import type { MergeStrategy } from "@/hooks/useSettings";

const APP_VERSION = "v1.0.0";

interface PingState {
  result: PingResult;
  rttMs: number;
}

function App() {
  const [stack, setStack] = useState<Stack | null>(null);
  const [stackError, setStackError] = useState<string | null>(null);
  const [lastRefreshAt, setLastRefreshAt] = useState<number | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const [spikeOpen, setSpikeOpen] = useState(false);
  const [selectedBranch, setSelectedBranch] = useState<string | null>(null);
  const [mergeOpen, setMergeOpen] = useState(false);
  const [merging, setMerging] = useState(false);
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [pendingTargets, setPendingTargets] = useState<MergeTarget[]>([]);
  const { settings } = useSettings();
  const [onboardingDismissed, setOnboardingDismissed] = useState(() => {
    if (typeof window === "undefined") return false;
    return window.localStorage.getItem("stackd:onboarding-dismissed") === "1";
  });

  const onEvent = useCallback((event: DaemonEvent) => {
    if (
      event.channel === "stack.updated" ||
      event.channel === "repos.updated" ||
      event.channel === "prs.updated"
    ) {
      void refreshStack();
    }
  }, []);

  const { status, stackGet, subscribe, reposAdd } = useDaemon({ onEvent });

  const refreshStack = useCallback(async () => {
    setRefreshing(true);
    try {
      setStack(await stackGet());
      setStackError(null);
      setLastRefreshAt(Date.now());
    } catch (err) {
      setStackError(String(err));
    } finally {
      setRefreshing(false);
    }
  }, [stackGet]);

  useEffect(() => {
    if (status !== "connected") return;
    void refreshStack();
    void subscribe("stack.updated").catch(() => {});
    void subscribe("repos.updated").catch(() => {});
    void subscribe("prs.updated").catch(() => {});
  }, [status, refreshStack, subscribe]);

  const onAddRepo = useCallback(
    async (path: string) => {
      await reposAdd(path);
      await refreshStack();
    },
    [reposAdd, refreshStack],
  );

  /** Walk the active stack bottom-up, collecting (branch, pr_number)
   *  pairs in merge order. Skips branches without an associated PR. */
  const buildMergeTargets = useCallback((): MergeTarget[] => {
    if (!stack) return [];
    const ordered: MergeTarget[] = [];
    const visit = (name: string) => {
      const b = stack.branches.find((x) => x.name === name);
      if (!b) return;
      if (b.pr) ordered.push({ branch: b.name, pr_number: b.pr.number });
      for (const child of b.children) visit(child);
    };
    const trunk = stack.branches.find((b) => b.name === stack.trunk);
    if (trunk) {
      for (const c of trunk.children) visit(c);
    }
    return ordered;
  }, [stack]);

  /** Actually fire the IPC. Used by both the mock-mode immediate path
   *  and the real-mode "Confirm" callback in MergeConfirmDialog. Strategy
   *  is passed in (not read from settings) so the confirm dialog can
   *  override the global default per run. */
  const runMerge = useCallback(
    async (
      targets: MergeTarget[],
      useMock: boolean,
      strategy: MergeStrategy,
    ) => {
      if (!stack || targets.length === 0) return;
      setMerging(true);
      setMergeOpen(true);
      try {
        await invoke("merge_start_stack", {
          branches: targets,
          trunk: stack.trunk,
          strategy,
          useMock,
          mockDependents: [],
        });
      } catch (e) {
        console.error("merge failed", e);
      } finally {
        setMerging(false);
      }
    },
    [stack],
  );

  const onMergeStack = useCallback(() => {
    const targets = buildMergeTargets();
    if (targets.length === 0) {
      alert("No PRs in this stack to merge.");
      return;
    }
    if (settings.enableRealMerges) {
      // Real mode: stage the targets, open the confirm dialog. The
      // dialog returns the final (subset, strategy) on confirm.
      setPendingTargets(targets);
      setConfirmOpen(true);
    } else {
      // Mock mode: skip the dialog. The recording mock makes this
      // safe to do without a guard. Use the global default strategy.
      void runMerge(targets, true, settings.mergeStrategy);
    }
  }, [buildMergeTargets, settings.enableRealMerges, settings.mergeStrategy, runMerge]);

  const showOnboarding = !onboardingDismissed && status === "connected" && !stack;

  const dismissOnboarding = useCallback(() => {
    setOnboardingDismissed(true);
    window.localStorage.setItem("stackd:onboarding-dismissed", "1");
  }, []);

  if (showOnboarding) {
    return (
      <div className="flex h-screen flex-col bg-background text-foreground">
        <TopBar status={status} version={APP_VERSION} />
        <OnboardingScreen onAddRepo={onAddRepo} onDismiss={dismissOnboarding} />
      </div>
    );
  }

  return (
    <div className="flex h-screen flex-col bg-background text-foreground">
      <TopBar status={status} version={APP_VERSION} />
      <div className="grid flex-1 grid-cols-[18rem_1fr] overflow-hidden">
        <aside className="flex flex-col gap-3 overflow-y-auto border-r border-border p-3">
          <section className="flex flex-col gap-2">
            <h2 className="text-xs font-semibold uppercase text-muted-foreground">
              Repositories
            </h2>
            <RepoSidebar />
          </section>
          <RepoPicker onSelect={onAddRepo} disabled={status !== "connected"} />
        </aside>

        <main className="flex flex-col gap-6 overflow-y-auto p-6">
          <Card
            title="Stack"
            subtitle={stackSubtitle(stack, lastRefreshAt)}
            action={
              stack && (
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={refreshStack}
                  disabled={refreshing || status !== "connected"}
                  title="Force re-fetch from daemon (also bumps the GitHub poller cadence to 15s)"
                >
                  {refreshing ? "Refreshing…" : "Refresh"}
                </Button>
              )
            }
          >
            {stackError ? (
              <p className="text-sm text-destructive">{stackError}</p>
            ) : stack ? (
              <div className="flex flex-col gap-3">
                <StackTree
                  stack={stack}
                  selectedBranch={selectedBranch}
                  onSelectBranch={setSelectedBranch}
                />
                <Button
                  onClick={onMergeStack}
                  disabled={merging}
                  size="sm"
                  variant={settings.enableRealMerges ? "destructive" : "default"}
                >
                  {merging
                    ? "Merging…"
                    : settings.enableRealMerges
                      ? "Merge stack (REAL — confirm next)"
                      : "Merge stack (mock mode)"}
                </Button>
              </div>
            ) : (
              <p className="text-sm text-muted-foreground">
                No active repo yet. Add one in the sidebar.
              </p>
            )}
          </Card>
          <MergeProgress open={mergeOpen} onOpenChange={setMergeOpen} />
          <MergeConfirmDialog
            open={confirmOpen}
            onOpenChange={setConfirmOpen}
            targets={pendingTargets}
            trunk={stack?.trunk ?? "main"}
            defaultStrategy={settings.mergeStrategy}
            onConfirm={(subset, strategy) => runMerge(subset, false, strategy)}
          />
          <CommandPalette stack={stack} onSelectBranch={setSelectedBranch} />

          {stack && selectedBranch && (
            <div className="min-h-[60vh]">
              {(() => {
                const b = stack.branches.find((x) => x.name === selectedBranch);
                return b ? <PrDetail stack={stack} branch={b} /> : null;
              })()}
            </div>
          )}

          <SpikeSection open={spikeOpen} onToggle={() => setSpikeOpen(!spikeOpen)} />
        </main>
      </div>
    </div>
  );
}

function stackSubtitle(stack: Stack | null, lastRefreshAt: number | null): string {
  if (!stack) return "no stack yet";
  const base = `${stack.branches.length} branches · trunk ${stack.trunk}`;
  if (lastRefreshAt === null) return base;
  return `${base} · refreshed ${formatRelative(lastRefreshAt)}`;
}

/** "just now" / "12s ago" / "3m ago" — keeps the subtitle compact. */
function formatRelative(t: number): string {
  const dSec = Math.max(0, Math.round((Date.now() - t) / 1000));
  if (dSec < 5) return "just now";
  if (dSec < 60) return `${dSec}s ago`;
  const dMin = Math.round(dSec / 60);
  if (dMin < 60) return `${dMin}m ago`;
  return `${Math.round(dMin / 60)}h ago`;
}

interface CardProps {
  title: string;
  subtitle?: string;
  /** Optional right-aligned controls shown in the header row. */
  action?: React.ReactNode;
  children: React.ReactNode;
}

function Card({ title, subtitle, action, children }: CardProps) {
  return (
    <article className="flex flex-col gap-3 rounded-lg border border-border bg-card p-5">
      <header className="flex items-start justify-between gap-3">
        <div className="flex flex-col gap-1">
          <h2 className="text-sm font-medium">{title}</h2>
          {subtitle && <p className="text-xs text-muted-foreground">{subtitle}</p>}
        </div>
        {action}
      </header>
      {children}
    </article>
  );
}

function SpikeSection({ open, onToggle }: { open: boolean; onToggle: () => void }) {
  return (
    <section className="flex flex-col gap-3 rounded-lg border border-dashed border-border bg-muted/20 p-4">
      <header className="flex items-center justify-between">
        <div>
          <h2 className="text-sm font-medium">M0 spike tools</h2>
          <p className="text-xs text-muted-foreground">
            Regression-only — Ping, test_tick, ConflictView, MergeBottomPr.
          </p>
        </div>
        <Button size="sm" variant="ghost" onClick={onToggle}>
          {open ? "Hide" : "Show"}
        </Button>
      </header>
      {open && (
        <div className="flex flex-col gap-6">
          <SpikePing />
          <Card title="Restack conflict" subtitle="From M0 Day 4">
            <ConflictView />
          </Card>
          <Card title="Merge bottom PR" subtitle="From M0 Day 5 (mock-mode default)">
            <MergeBottomPr />
          </Card>
        </div>
      )}
    </section>
  );
}

function SpikePing() {
  const { ping, status } = useDaemon();
  const [last, setLast] = useState<PingState | null>(null);
  const [err, setErr] = useState<string | null>(null);

  return (
    <Card title="Daemon ping" subtitle="Round-trip + version (M0 Day 1)">
      <div className="flex items-center justify-between gap-4">
        <Button
          size="sm"
          disabled={status !== "connected"}
          onClick={async () => {
            try {
              setErr(null);
              setLast(await ping());
            } catch (e) {
              setErr(String(e));
            }
          }}
        >
          Send ping
        </Button>
        {err && <span className="text-xs text-destructive">{err}</span>}
        {last && (
          <span className="font-mono text-xs">
            {last.rttMs.toFixed(2)}ms · daemon {last.result.daemon_version}
          </span>
        )}
      </div>
    </Card>
  );
}

export default App;
