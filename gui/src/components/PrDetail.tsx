/**
 * PrDetail — diff + conversation for one selected branch.
 *
 * Pipeline redesign layout (matches app/pipeline.jsx > DiffViewer):
 *   ┌─────────────────────────────────────────────────────────┐
 *   │ Italic-serif PR title + mono meta line                  │
 *   │ Pill tab row: Files · N    Conversation · N             │
 *   │ Right side: vs-parent / cumulative + refresh            │
 *   ├──────────────┬─────────────────────────────────────────┤
 *   │ FileTree     │ DiffViewer (Monaco) — fills the pane     │
 *   └──────────────┴─────────────────────────────────────────┘
 *
 * vs_parent diffs against the branch's parent in the gs stack;
 * cumulative diffs against the trunk. The toggle keeps the small
 * design footprint by living next to the refresh button — the
 * design's prototype only ever drew one diff so this is our extension.
 */

import { useCallback, useEffect, useRef, useState } from "react";
import type { Layout, PanelImperativeHandle } from "react-resizable-panels";

import { Button } from "@/components/ui/button";
import { ConversationTab } from "@/components/ConversationTab";
import { DiffViewer } from "@/components/DiffViewer";
import { FileTree } from "@/components/FileTree";
import { PendingReviewBar } from "@/components/PendingReviewBar";
import { ReviewActionsButton } from "@/components/ReviewActionsButton";
import { usePendingReview } from "@/hooks/usePendingReview";
import {
  ResizableHandle,
  ResizablePanel,
  ResizablePanelGroup,
} from "@/components/ui/resizable";
import {
  useDaemon,
  type Branch,
  type DiffMode,
  type FileDiff,
  type Stack,
} from "@/ipc";

interface PrDetailProps {
  stack: Stack;
  branch: Branch;
}

type Tab = "files" | "conversation";

/** File-list minimum (% of the Review pane width). Stale persisted
 *  layouts that violate this floor get dropped on restore. */
const REVIEW_FILES_MIN_PCT = 16;

export function PrDetail({ stack, branch }: PrDetailProps) {
  const { prDiff } = useDaemon();
  const [mode, setMode] = useState<DiffMode>("vs_parent");
  const [tab, setTab] = useState<Tab>("files");
  const [files, setFiles] = useState<FileDiff[] | null>(null);
  const [selected, setSelected] = useState(0);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const reviewFilesRef = useRef<PanelImperativeHandle | null>(null);

  // Pending-review buffer scoped to this PR — drafts persist across
  // mounts via localStorage. Falls back to PR number 0 when this
  // branch has no PR (no real GitHub round-trip is possible then).
  const pendingReview = usePendingReview(branch.pr?.number ?? 0);

  // Persisted [files | diff] split. Separate key from the root
  // layout so the two splits' sizes don't trample each other.
  //
  // Defensive clamp mirrors App.tsx's: a stored value smaller than
  // the current REVIEW_FILES_MIN_PCT gets the whole layout dropped.
  const initialReviewLayout = useRef<Layout | undefined>(
    (() => {
      if (typeof window === "undefined") return undefined;
      try {
        const raw = window.localStorage.getItem("stackd:layout:review");
        if (!raw) return undefined;
        const parsed = JSON.parse(raw);
        if (
          !parsed ||
          typeof parsed !== "object" ||
          Array.isArray(parsed)
        ) {
          return undefined;
        }
        const filesPct = (parsed as Layout)["review-files"];
        if (
          typeof filesPct === "number" &&
          filesPct > 0 &&
          filesPct < REVIEW_FILES_MIN_PCT
        ) {
          return undefined;
        }
        return parsed as Layout;
      } catch {
        return undefined;
      }
    })(),
  );
  const onReviewLayoutChanged = useCallback((layout: Layout) => {
    try {
      window.localStorage.setItem("stackd:layout:review", JSON.stringify(layout));
    } catch {
      // ignore
    }
  }, []);

  // Post-mount nudge mirroring App.tsx's sidebar fix: heal stale
  // persisted layouts that fell below the (now higher) minSize.
  //
  // ⚠️ v4: numeric `resize(N)` = N PIXELS. Strings default to %.
  // The template literal is load-bearing.
  useEffect(() => {
    const panel = reviewFilesRef.current;
    if (!panel) return;
    const size = panel.getSize().asPercentage;
    if (size > 0 && size < REVIEW_FILES_MIN_PCT) {
      panel.resize(`${REVIEW_FILES_MIN_PCT}%`);
    }
  }, []);

  const fetchDiff = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const against =
        mode === "vs_parent" ? branch.parent ?? stack.trunk : stack.trunk;
      const result = await prDiff(branch.name, against, mode);
      setFiles(result);
      setSelected(0);
    } catch (err) {
      setError(String(err));
      setFiles(null);
    } finally {
      setLoading(false);
    }
  }, [branch.name, branch.parent, stack.trunk, mode, prDiff]);

  useEffect(() => {
    void fetchDiff();
  }, [fetchDiff]);

  const title = branch.pr?.title ?? branch.name;
  const fileCount = files?.length ?? 0;

  return (
    <article className="flex h-full flex-col overflow-hidden">
      {/* Header — design padding: 18 / 28 / 14 */}
      <header className="border-b border-border-soft px-7 pt-[18px] pb-3.5">
        <div className="flex items-start justify-between gap-4">
          <div className="min-w-0">
            <h2 className="truncate font-serif text-[28px] italic leading-tight tracking-[-0.5px] text-foreground">
              {title}
            </h2>
            <div className="mt-1 font-mono text-[12px] text-muted-foreground">
              <span>{branch.name}</span>
              {branch.pr && (
                <>
                  {" · "}
                  <a
                    href={branch.pr.url}
                    target="_blank"
                    rel="noopener noreferrer"
                    className="hover:underline"
                  >
                    #{branch.pr.number}
                  </a>
                </>
              )}
            </div>
          </div>
          <div className="flex items-center gap-1.5">
            <PillToggle
              active={mode === "vs_parent"}
              onClick={() => setMode("vs_parent")}
            >
              vs parent
            </PillToggle>
            <PillToggle
              active={mode === "cumulative"}
              onClick={() => setMode("cumulative")}
            >
              cumulative
            </PillToggle>
            <Button
              size="sm"
              variant="ghost"
              onClick={fetchDiff}
              disabled={loading}
              className="text-muted-foreground"
            >
              {loading ? "…" : "↻"}
            </Button>
            {branch.pr && (
              <ReviewActionsButton
                owner={branch.pr.owner}
                repo={branch.pr.repo}
                prNumber={branch.pr.number}
                onSubmitted={() => {
                  // Refresh diff is irrelevant after a review; the
                  // Conversation tab refreshes its own threads on
                  // remount. No-op here keeps the header dumb.
                }}
              />
            )}
          </div>
        </div>

        {/* Tabs */}
        <div className="mt-3.5 flex gap-1">
          <TabPill active={tab === "files"} onClick={() => setTab("files")}>
            Files · {fileCount}
          </TabPill>
          <TabPill
            active={tab === "conversation"}
            onClick={() => setTab("conversation")}
          >
            Conversation
          </TabPill>
        </div>
      </header>

      {/* Body */}
      <div className="flex flex-1 overflow-hidden">
        {tab === "files" &&
          (error ? (
            <div className="flex-1 p-5 text-sm text-destructive">{error}</div>
          ) : !files ? (
            <Skeleton />
          ) : (
            <ResizablePanelGroup
              orientation="horizontal"
              defaultLayout={initialReviewLayout.current}
              onLayoutChanged={onReviewLayoutChanged}
              className="h-full w-full overflow-hidden"
            >
              <ResizablePanel
                panelRef={reviewFilesRef}
                id="review-files"
                // ⚠️ v4 unit rule (see App.tsx note): numbers = pixels,
                // strings = percent. We want percent.
                defaultSize="20%"
                minSize={`${REVIEW_FILES_MIN_PCT}%`}
                maxSize="50%"
              >
                <div className="h-full overflow-y-auto border-r border-border-soft p-3">
                  <FileTree
                    files={files}
                    selected={selected}
                    onSelect={setSelected}
                  />
                </div>
              </ResizablePanel>
              <ResizableHandle />
              <ResizablePanel id="review-diff" defaultSize="80%">
                <div className="h-full overflow-hidden">
                  {files[selected] ? (
                    <DiffViewer
                      file={files[selected]}
                      height="100%"
                      drafts={pendingReview.drafts}
                      onAddDraft={pendingReview.add}
                      onRemoveDraft={pendingReview.remove}
                    />
                  ) : (
                    <Empty />
                  )}
                </div>
              </ResizablePanel>
            </ResizablePanelGroup>
          ))}

        {tab === "conversation" && (
          <div className="flex-1 overflow-y-auto px-7 py-5">
            {branch.pr ? (
              <ConversationTab
                // Pre-Phase-B snapshots / mock fixtures may not carry
                // owner/repo. Fall back to "mock" so the existing M4
                // form keeps round-tripping against MockReviewClient
                // when STACKD_REVIEWS=mock is set.
                owner={branch.pr.owner || "mock"}
                repo={branch.pr.repo || "mock"}
                prNumber={branch.pr.number}
              />
            ) : (
              <p className="text-sm text-muted-foreground">
                No PR associated with this branch.
              </p>
            )}
          </div>
        )}
      </div>

      {/* Pending-review bar — appears only when drafts exist. Lives
       *  inside the article so it doesn't span the full window. */}
      {branch.pr && pendingReview.drafts.length > 0 && (
        <PendingReviewBar
          owner={branch.pr.owner}
          repo={branch.pr.repo}
          prNumber={branch.pr.number}
          drafts={pendingReview.drafts}
          onSubmitted={pendingReview.clear}
          onDiscardAll={pendingReview.clear}
        />
      )}
    </article>
  );
}

/* ─── helpers ─────────────────────────────────────────────── */

function TabPill({
  active,
  onClick,
  children,
}: {
  active: boolean;
  onClick: () => void;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-pressed={active}
      className={
        "rounded-md px-3 py-1.5 text-[13px] font-medium transition-colors " +
        (active
          ? "border border-border bg-card text-foreground"
          : "border border-transparent text-muted-foreground hover:text-foreground")
      }
    >
      {children}
    </button>
  );
}

function PillToggle({
  active,
  onClick,
  children,
}: {
  active: boolean;
  onClick: () => void;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-pressed={active}
      className={
        "rounded-md border px-2.5 py-1 font-mono text-[11px] transition-colors " +
        (active
          ? "border-primary/40 bg-card text-foreground"
          : "border-border-soft bg-transparent text-muted-foreground hover:text-foreground")
      }
    >
      {children}
    </button>
  );
}

function Skeleton() {
  return (
    <div className="flex flex-1 items-center justify-center p-12 text-sm text-muted-foreground">
      Loading diff…
    </div>
  );
}

function Empty() {
  return (
    <div className="flex h-full items-center justify-center text-sm text-muted-foreground">
      Select a file.
    </div>
  );
}
