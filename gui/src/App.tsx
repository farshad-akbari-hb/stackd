/**
 * App shell — Pipeline redesign.
 *
 * Layout:
 *   ┌────────────────────────────────────────────────────────┐
 *   │ TopBar (Stackd · Search/⌘K)                            │
 *   ├──────────────┬─────────────────────────────────────────┤
 *   │ SidebarShell │ active screen (stack / review / …)      │
 *   │  Repository  │                                          │
 *   │  Views nav   │                                          │
 *   │  User pill   │                                          │
 *   └──────────────┴─────────────────────────────────────────┘
 *
 * Screens are picked from the sidebar. The Stack screen is the
 * default — it owns the Pipeline timeline + branch detail panel
 * (built in phase 3). Settings is a top-level screen, replacing the
 * old modal. The M0 spike strip is gone — `gs branch create` test
 * fixtures are the new regression path.
 */

import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { Layout, PanelImperativeHandle } from "react-resizable-panels";

import { BranchDetail } from "@/components/BranchDetail";
import {
  ResizableHandle,
  ResizablePanel,
  ResizablePanelGroup,
} from "@/components/ui/resizable";
import { CommandPalette } from "@/components/CommandPalette";
import { ConflictView } from "@/components/ConflictView";
import { HistoryView } from "@/components/HistoryView";
import { MergeConfirmDialog, type MergeTarget } from "@/components/MergeConfirmDialog";
import { MergeProgress } from "@/components/MergeProgress";
import { OnboardingScreen } from "@/components/OnboardingScreen";
import { PipelineTimeline } from "@/components/PipelineTimeline";
import { PrDetail } from "@/components/PrDetail";
import { RateLimitChip } from "@/components/RateLimitChip";
import { SettingsView } from "@/components/SettingsView";
import { SidebarShell, type Screen } from "@/components/SidebarShell";
import { TopBar } from "@/components/TopBar";
import { PipelineButton } from "@/components/PipelineButton";
import { useRateLimit } from "@/hooks/useRateLimit";
import { useSettings, type MergeStrategy } from "@/hooks/useSettings";
import {
  useDaemon,
  type DaemonEvent,
  type Stack,
} from "@/ipc";

/** Sidebar minimum (% of viewport width). Bumped any time you find
 *  the sidebar going below the readable threshold. The defensive
 *  clamp in `initialLayout` and the post-mount nudge effect both
 *  reference this so stale persisted layouts heal automatically. */
const SIDEBAR_MIN_PCT = 14;

function App() {
  const [stack, setStack] = useState<Stack | null>(null);
  const [stackError, setStackError] = useState<string | null>(null);
  const [lastRefreshAt, setLastRefreshAt] = useState<number | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const [screen, setScreen] = useState<Screen>("stack");
  const [selectedBranch, setSelectedBranch] = useState<string | null>(null);
  const [mergeOpen, setMergeOpen] = useState(false);
  const [merging, setMerging] = useState(false);
  // Snapshot of the current run's mock flag. Captured when runMerge
  // fires so toggling the Settings switch mid-merge doesn't change the
  // drawer's badge for the in-flight run.
  const [mergeUseMock, setMergeUseMock] = useState(false);
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [pendingTargets, setPendingTargets] = useState<MergeTarget[]>([]);
  const [restacking, setRestacking] = useState(false);
  const [sidebarCollapsed, setSidebarCollapsed] = useState(false);
  const sidebarRef = useRef<PanelImperativeHandle | null>(null);
  // Persisted layout for the [sidebar | main] split.
  // react-resizable-panels v4 represents Layout as `{ [id]: number }`
  // (flex-grow values per panel id). Persist + restore manually since
  // v4 doesn't have v3's `autoSaveId`.
  //
  // Defensive clamp: when we bump SIDEBAR_MIN_PCT in code, any stored
  // layout below it would otherwise stick (v4 doesn't re-clamp on
  // restore against the current minSize). Drop the whole stored
  // layout in that case so the panel defaults take over. 0 is the
  // collapsed state and is preserved.
  const initialLayout = useRef<Layout | undefined>(
    (() => {
      if (typeof window === "undefined") return undefined;
      try {
        const raw = window.localStorage.getItem("stackd:layout:root");
        if (!raw) return undefined;
        const parsed = JSON.parse(raw);
        if (
          !parsed ||
          typeof parsed !== "object" ||
          Array.isArray(parsed)
        ) {
          return undefined;
        }
        const sidebarPct = (parsed as Layout).sidebar;
        if (
          typeof sidebarPct === "number" &&
          sidebarPct > 0 &&
          sidebarPct < SIDEBAR_MIN_PCT
        ) {
          return undefined;
        }
        return parsed as Layout;
      } catch {
        return undefined;
      }
    })(),
  );
  const onLayoutChanged = useCallback((layout: Layout) => {
    try {
      window.localStorage.setItem("stackd:layout:root", JSON.stringify(layout));
    } catch {
      // ignore — best-effort persistence
    }
  }, []);
  const { settings } = useSettings();
  const [onboardingDismissed, setOnboardingDismissed] = useState(() => {
    if (typeof window === "undefined") return false;
    return window.localStorage.getItem("stackd:onboarding-dismissed") === "1";
  });

  const { report: rateLimit, ingest: ingestRateLimit } = useRateLimit();

  const onEvent = useCallback(
    (event: DaemonEvent) => {
      if (
        event.channel === "stack.updated" ||
        event.channel === "repos.updated" ||
        event.channel === "prs.updated"
      ) {
        void refreshStack();
        return;
      }
      if (event.channel === "rate_limit.updated") {
        ingestRateLimit(event.data);
      }
    },
    [ingestRateLimit],
  );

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
    void subscribe("rate_limit.updated").catch(() => {});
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
    if (trunk) for (const c of trunk.children) visit(c);
    return ordered;
  }, [stack]);

  const runMerge = useCallback(
    async (
      targets: MergeTarget[],
      useMock: boolean,
      strategy: MergeStrategy,
    ) => {
      if (!stack || targets.length === 0) return;
      setMerging(true);
      setMergeUseMock(useMock);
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

  /** Stack-wide restack (matches the toolbar's Restack button). On
   *  conflict the daemon emits restack.state; ConflictView picks it up
   *  via its own subscription. */
  const onRestack = useCallback(async () => {
    setRestacking(true);
    try {
      await invoke("restack_start", { scope: "stack", name: null });
    } catch (e) {
      console.error("restack failed", e);
    } finally {
      setRestacking(false);
    }
  }, []);

  const onMergeStack = useCallback(() => {
    const targets = buildMergeTargets();
    if (targets.length === 0) {
      alert("No PRs in this stack to merge.");
      return;
    }
    if (settings.enableRealMerges) {
      setPendingTargets(targets);
      setConfirmOpen(true);
    } else {
      void runMerge(targets, true, settings.mergeStrategy);
    }
  }, [buildMergeTargets, settings.enableRealMerges, settings.mergeStrategy, runMerge]);

  const showOnboarding = !onboardingDismissed && status === "connected" && !stack;
  const dismissOnboarding = useCallback(() => {
    setOnboardingDismissed(true);
    window.localStorage.setItem("stackd:onboarding-dismissed", "1");
    // Route to Stack after the user finishes (or skips) onboarding so
    // the newly added repo's pipeline is visible immediately. Also
    // handles the sidebar's "Add repository" entry: completing the
    // form returns the user to the main view instead of stranding
    // them on the Add screen.
    setScreen("stack");
  }, []);

  // TopBar's collapse button dispatches this event; we drive the
  // ResizablePanel's imperative API from here so the topbar stays
  // ignorant of the layout it's controlling.
  useEffect(() => {
    const toggle = () => {
      const panel = sidebarRef.current;
      if (!panel) return;
      if (panel.isCollapsed()) panel.expand();
      else panel.collapse();
    };
    window.addEventListener("stackd:toggle-sidebar", toggle);
    return () => window.removeEventListener("stackd:toggle-sidebar", toggle);
  }, []);

  // Post-mount nudge: if a stale persisted layout slipped past the
  // defensive clamp (or react-resizable-panels v4 doesn't re-clamp
  // on restore against the live minSize), force the sidebar up to
  // SIDEBAR_MIN_PCT. 0 = explicitly collapsed; leave that alone.
  //
  // ⚠️ v4 unit rule: numeric `resize(N)` = N PIXELS. Strings without
  // an explicit unit default to PERCENT. We want percent, so the
  // template literal is load-bearing — don't "simplify" to a number.
  useEffect(() => {
    const panel = sidebarRef.current;
    if (!panel) return;
    const size = panel.getSize().asPercentage;
    if (size > 0 && size < SIDEBAR_MIN_PCT) {
      panel.resize(`${SIDEBAR_MIN_PCT}%`);
    }
  }, []);

  // Keep the selected branch in sync with the active stack:
  //   - first load → pick the first non-trunk branch
  //   - repo switched (current selection no longer in the new stack)
  //     → reset to the new stack's first non-trunk branch
  // Otherwise the BranchDetail panel renders empty and no card
  // shows the "current" halo.
  useEffect(() => {
    if (!stack) return;
    const stillValid =
      selectedBranch !== null &&
      stack.branches.some((b) => b.name === selectedBranch);
    if (stillValid) return;
    const nextTip = stack.branches.find((b) => b.name !== stack.trunk);
    setSelectedBranch(nextTip?.name ?? null);
  }, [stack, selectedBranch]);

  if (showOnboarding) {
    return (
      <div className="flex h-screen flex-col bg-background text-foreground">
        <TopBar />
        <OnboardingScreen onAddRepo={onAddRepo} onDismiss={dismissOnboarding} />
      </div>
    );
  }

  return (
    <div className="flex h-screen flex-col bg-background text-foreground">
      <TopBar
        sidebarCollapsed={sidebarCollapsed}
        rightSlot={<RateLimitChip report={rateLimit} />}
      />
      <ResizablePanelGroup
        orientation="horizontal"
        defaultLayout={initialLayout.current}
        onLayoutChanged={onLayoutChanged}
        className="flex-1 overflow-hidden"
      >
        <ResizablePanel
          panelRef={sidebarRef}
          id="sidebar"
          // ⚠️ react-resizable-panels v4 unit rule (from dist .d.ts):
          //   numeric N    → N PIXELS
          //   string "N"   → N percent
          //   string "N%"  → N percent (explicit, our convention)
          // Passing 14 here resized the sidebar to 14 PIXELS, which is
          // the bug we kept "fixing" — see SIDEBAR_MIN_PCT comment.
          defaultSize={`${SIDEBAR_MIN_PCT}%`}
          minSize={`${SIDEBAR_MIN_PCT}%`}
          maxSize="30%"
          collapsible
          collapsedSize="0%"
          // v4 has no onCollapse/onExpand events — derive from
          // onResize. asPercentage hits 0 exactly when collapsed.
          onResize={(s) => setSidebarCollapsed(s.asPercentage === 0)}
        >
          <SidebarShell screen={screen} onScreen={setScreen} status={status} />
        </ResizablePanel>
        <ResizableHandle />
        <ResizablePanel id="main" defaultSize="86%">
          <main className="h-full overflow-hidden">
          {screen === "stack" && (
            <StackScreen
              stack={stack}
              stackError={stackError}
              lastRefreshAt={lastRefreshAt}
              refreshing={refreshing}
              connected={status === "connected"}
              merging={merging}
              mergeOpen={mergeOpen}
              restacking={restacking}
              realMerges={settings.enableRealMerges}
              selectedBranch={selectedBranch}
              onSelectBranch={setSelectedBranch}
              onRefresh={refreshStack}
              onRestack={onRestack}
              onMergeStack={onMergeStack}
              onOpenReview={() => setScreen("review")}
              branchFont={settings.branchFont}
              showSecondary={settings.showSecondary}
            />
          )}
          {screen === "review" && (
            <ReviewScreen
              stack={stack}
              selectedBranch={selectedBranch}
              onPickBranch={() => setScreen("stack")}
            />
          )}
          {screen === "history" && <HistoryView stack={stack} />}
          {screen === "conflict" && (
            <div className="h-full overflow-y-auto p-7">
              <ConflictView />
            </div>
          )}
          {screen === "settings" && <SettingsView />}
          {screen === "empty" && (
            <OnboardingScreen
              onAddRepo={onAddRepo}
              onDismiss={dismissOnboarding}
            />
          )}
          </main>
        </ResizablePanel>
      </ResizablePanelGroup>

      <MergeProgress
        open={mergeOpen}
        onOpenChange={setMergeOpen}
        useMock={mergeUseMock}
        onOpenConflicts={() => setScreen("conflict")}
      />
      <MergeConfirmDialog
        open={confirmOpen}
        onOpenChange={setConfirmOpen}
        targets={pendingTargets}
        trunk={stack?.trunk ?? "main"}
        defaultStrategy={settings.mergeStrategy}
        onConfirm={(subset, strategy) => runMerge(subset, false, strategy)}
      />
      <CommandPalette stack={stack} onSelectBranch={setSelectedBranch} />
    </div>
  );
}

/* ─── Stack screen — Pipeline timeline + BranchDetail. ───── */
function StackScreen({
  stack,
  stackError,
  lastRefreshAt,
  refreshing,
  connected,
  merging,
  mergeOpen,
  restacking,
  realMerges,
  selectedBranch,
  onSelectBranch,
  onRefresh,
  onRestack,
  onMergeStack,
  onOpenReview,
  branchFont,
  showSecondary,
}: {
  stack: Stack | null;
  stackError: string | null;
  lastRefreshAt: number | null;
  refreshing: boolean;
  connected: boolean;
  merging: boolean;
  /** True while the MergeProgress drawer is still on screen (including
   *  the 1.5s auto-close tail). Used to keep the Merge stack button
   *  disabled until the previous run is fully off screen, otherwise a
   *  re-click during the tail leaks the old log into the new run. */
  mergeOpen: boolean;
  restacking: boolean;
  realMerges: boolean;
  selectedBranch: string | null;
  onSelectBranch: (name: string) => void;
  onRefresh: () => void;
  onRestack: () => void;
  onMergeStack: () => void;
  onOpenReview: () => void;
  branchFont: "mono" | "serif";
  showSecondary: boolean;
}) {
  return (
    // [&>*]:shrink-0 stops the flex children (header, pipeline,
    // branchdetail) from being squashed when their combined height
    // exceeds the viewport. Without it the pipeline collapses to a
    // sliver and the user sees only the branch detail, with no
    // pipeline cards at all on tall PR detail pages.
    <div className="flex h-full flex-col overflow-y-auto [&>*]:shrink-0">
      {/* Title row */}
      <div className="flex items-end justify-between gap-4 px-8 pt-6 pb-2">
        <div>
          <div className="font-mono text-[11px] tracking-[0.04em] text-muted-foreground uppercase">
            {stack
              ? `${stack.branches.filter((b) => b.name !== stack.trunk).length} branches · trunk ${stack.trunk}`
              : "no stack yet"}
            {lastRefreshAt && (
              <> · refreshed {formatRelative(lastRefreshAt)}</>
            )}
          </div>
          <h1 className="mt-1.5 text-[36px] leading-[1.1] tracking-[-0.6px] text-foreground">
            {stack ? humanizeStackTitle(stack) : "No stack selected"}
          </h1>
        </div>
        <div className="flex items-center gap-2">
          <PipelineButton
            variant="outline"
            onClick={onRefresh}
            disabled={refreshing || !connected}
          >
            {refreshing ? "Syncing…" : "Sync"}
          </PipelineButton>
          {stack && (
            <PipelineButton
              variant="outline"
              onClick={onRestack}
              disabled={restacking || !connected}
              title="Rebase every branch in the stack onto its parent. Conflicts open the Conflict screen."
            >
              {restacking ? "Restacking…" : "Restack"}
            </PipelineButton>
          )}
          {stack && (
            <PipelineButton
              density="wide"
              onClick={onMergeStack}
              // `mergeOpen` covers the 1.5s auto-close tail: the
              // `merging` flag flips back to false the instant the
              // daemon invoke resolves, so without this the user can
              // re-click while the previous drawer is still on screen.
              // That race is exactly the "shows old log then closes"
              // bug the user reported.
              disabled={merging || mergeOpen}
              title={
                realMerges
                  ? "Real merges enabled. A confirmation dialog will appear."
                  : "Mock mode — no GitHub calls. Toggle in Settings to merge for real."
              }
            >
              {merging ? "Merging…" : "Merge stack"}
            </PipelineButton>
          )}
        </div>
      </div>

      {/* Pipeline timeline + branch detail. */}
      {stackError ? (
        <p className="px-8 pb-8 text-sm text-destructive">{stackError}</p>
      ) : stack ? (
        <>
          <PipelineTimeline
            stack={stack}
            selectedBranch={selectedBranch}
            onSelectBranch={onSelectBranch}
            branchFont={branchFont}
            showSecondary={showSecondary}
          />
          {selectedBranch && (
            <SelectedBranchDetail
              stack={stack}
              selectedBranch={selectedBranch}
              onOpenReview={onOpenReview}
            />
          )}
        </>
      ) : (
        <p className="px-8 pb-8 text-sm text-muted-foreground">
          No active repo yet. Add one in the sidebar.
        </p>
      )}
    </div>
  );
}

function SelectedBranchDetail({
  stack,
  selectedBranch,
  onOpenReview,
}: {
  stack: Stack;
  selectedBranch: string;
  onOpenReview: () => void;
}) {
  const branch = stack.branches.find((b) => b.name === selectedBranch);
  if (!branch) return null;
  return (
    <BranchDetail stack={stack} branch={branch} onOpenReview={onOpenReview} />
  );
}

/* ─── Review screen ─────────────────────────────────────────
 * Wraps PrDetail. Empty-states when no branch is selected. */
function ReviewScreen({
  stack,
  selectedBranch,
  onPickBranch,
}: {
  stack: Stack | null;
  selectedBranch: string | null;
  onPickBranch: () => void;
}) {
  const branch = stack?.branches.find((b) => b.name === selectedBranch);
  if (!stack || !branch) {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-3 px-8 text-center">
        <h2 className="text-2xl text-foreground">Select a branch.</h2>
        <p className="max-w-md text-sm text-muted-foreground">
          Pick a branch from the Stack screen to review its files,
          conversation, and CI checks here.
        </p>
        <PipelineButton variant="outline" onClick={onPickBranch}>
          Open Stack
        </PipelineButton>
      </div>
    );
  }
  return <PrDetail stack={stack} branch={branch} />;
}

/** Heuristic: take the longest common prefix of the non-trunk branch
 *  names, drop trailing punctuation. Falls back to repo identity if
 *  nothing's shared. Decorative — the data is in the overline. */
function humanizeStackTitle(stack: Stack): string {
  const names = stack.branches
    .filter((b) => b.name !== stack.trunk)
    .map((b) => b.name.replace(/^feat\//, "").replace(/^fix\//, ""));
  if (names.length === 0) return stack.trunk;
  if (names.length === 1) return names[0];
  // longest common prefix
  let i = 0;
  while (i < names[0].length && names.every((n) => n[i] === names[0][i])) i++;
  const prefix = names[0]
    .slice(0, i)
    .replace(/[-_/]+$/, "")
    .trim();
  return prefix || names[0];
}

/** "just now" / "12s ago" / "3m ago" — keeps the overline compact. */
function formatRelative(t: number): string {
  const dSec = Math.max(0, Math.round((Date.now() - t) / 1000));
  if (dSec < 5) return "just now";
  if (dSec < 60) return `${dSec}s ago`;
  const dMin = Math.round(dSec / 60);
  if (dMin < 60) return `${dMin}m ago`;
  return `${Math.round(dMin / 60)}h ago`;
}

export default App;
