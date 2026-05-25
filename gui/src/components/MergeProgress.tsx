/**
 * MergeProgress — slide-up Sheet showing per-branch FSM steps as the
 * merge driver fires them.
 *
 * Subscribes to merge.step / merge.completed / merge.failed /
 * merge.cancelled / merge.conflict_paused / merge.resumed /
 * merge.aborted events. Each event updates a small in-memory
 * timeline.
 *
 * Layout rules (matters because the log can grow long):
 *   - SheetContent is a flex column with a fixed height.
 *   - Header is `shrink-0`.
 *   - Log is the only `flex-1 min-h-0 overflow-y-auto` region.
 *   - Footer (Clear + Close) is `shrink-0` — always reachable even
 *     when the log fills the viewport.
 *
 * Auto-close: success states close the sheet after a short delay so
 * the user isn't stuck staring at "✓ merge complete". Failures and
 * the new "paused on conflict" state stay open so the relevant CTA
 * (resolve / abort) remains in view.
 *
 * State lifecycle — IMPORTANT
 *   `events`, `completed`, `failed`, `paused`, `resuming` survive
 *   close→reopen because the component is always mounted (only the
 *   Sheet's visibility toggles). Two leak paths must be guarded:
 *     (1) Re-clicking "Merge stack" inside the 1.5s auto-close window
 *         leaves `open` already true, so the old `[open]` reset never
 *         fires and the new run inherits the previous log + completed
 *         flag → the old timer closes the drawer mid-new-run.
 *     (2) Late `merge.*` events arrive after the drawer closed,
 *         re-populating state behind the user's back.
 *   We wipe state on every false→true transition (tracked via ref)
 *   AND on close. This is belt-and-suspenders so neither leak path
 *   poisons the next run.
 */

import { useCallback, useEffect, useRef, useState } from "react";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Sheet,
  SheetClose,
  SheetContent,
  SheetDescription,
  SheetHeader,
  SheetTitle,
} from "@/components/ui/sheet";

import { useDaemon, type DaemonEvent } from "@/ipc";

interface StepEvent {
  op_id?: string;
  branch?: string;
  state?: string;
  phase?: string;
}

interface PausedState {
  op_id: string;
  branch?: string;
  pr_number?: number;
  seq?: number;
  remaining_unmerged?: number;
}

interface MergeProgressProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** True when the active merge is the recording mock (no real
   *  GitHub calls). Renders a small badge in the header so the user
   *  isn't confused when no real PR state changes. */
  useMock?: boolean;
  /** Called when the user clicks "Open conflict resolver" on the
   *  paused card. Parent navigates to the Conflict screen; we keep
   *  the sheet visibility unchanged so the user can return to it. */
  onOpenConflicts?: () => void;
}

const AUTO_CLOSE_MS = 1500;

export function MergeProgress({
  open,
  onOpenChange,
  useMock = false,
  onOpenConflicts,
}: MergeProgressProps) {
  const [events, setEvents] = useState<StepEvent[]>([]);
  const [completed, setCompleted] = useState<string | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  const [paused, setPaused] = useState<PausedState | null>(null);
  const [resuming, setResuming] = useState(false);
  const [aborting, setAborting] = useState(false);

  const onEvent = useCallback((evt: DaemonEvent) => {
    if (evt.channel === "merge.step") {
      setEvents((e) => [...e, evt.data as StepEvent]);
    } else if (evt.channel === "merge.completed") {
      const d = evt.data as { op_id?: string };
      setCompleted(d.op_id ?? "ok");
      setPaused(null);
      setResuming(false);
    } else if (evt.channel === "merge.failed") {
      const d = evt.data as { op_id?: string; error?: string };
      setFailed(d.error ?? d.op_id ?? "unknown");
      setPaused(null);
      setResuming(false);
    } else if (evt.channel === "merge.cancelled") {
      setFailed("cancelled");
      setPaused(null);
    } else if (evt.channel === "merge.conflict_paused") {
      // Conflict surfaced. Clear any prior resuming flag because the
      // continue produced a fresh pause, not a resume.
      setResuming(false);
      setPaused(evt.data as PausedState);
    } else if (evt.channel === "merge.resumed") {
      // Daemon fired the resume after a successful restack.continue.
      // Move the paused card aside and show a resuming indicator; the
      // following merge.step events flow back into the timeline.
      setPaused(null);
      setResuming(true);
    } else if (evt.channel === "merge.aborted") {
      setPaused(null);
      setResuming(false);
      setFailed("aborted");
    }
  }, []);

  const { subscribe, status, mergeAbort } = useDaemon({ onEvent });

  useEffect(() => {
    if (status !== "connected") return;
    void subscribe("merge.step").catch(() => {});
    void subscribe("merge.completed").catch(() => {});
    void subscribe("merge.failed").catch(() => {});
    void subscribe("merge.cancelled").catch(() => {});
    void subscribe("merge.conflict_paused").catch(() => {});
    void subscribe("merge.resumed").catch(() => {});
    void subscribe("merge.aborted").catch(() => {});
  }, [status, subscribe]);

  // Auto-close on success. Failures, the paused-on-conflict card,
  // and "resuming…" all stay open so the user can see what's
  // happening and act on it.
  useEffect(() => {
    if (!open || !completed || failed || paused || resuming) return;
    const id = window.setTimeout(() => onOpenChange(false), AUTO_CLOSE_MS);
    return () => window.clearTimeout(id);
  }, [open, completed, failed, paused, resuming, onOpenChange]);

  // Wipe the log on BOTH transitions so a subsequent merge starts
  // from a clean slate, regardless of how the previous run ended.
  //
  //   • true→false (close): the obvious case — clears state for next
  //     time the drawer is needed.
  //   • false→true (open): defensive — catches late `merge.*` events
  //     that arrived while closed, and the case where the user
  //     re-clicks "Merge stack" inside the 1.5s auto-close window
  //     (when `open` was already true so close-reset never fired).
  //     Without this branch, the old run's `completed` flag triggers
  //     the auto-close effect immediately, flashing old log content
  //     and closing the drawer mid-new-run.
  const prevOpenRef = useRef(open);
  useEffect(() => {
    const wasOpen = prevOpenRef.current;
    prevOpenRef.current = open;
    if (!open || (open && !wasOpen)) {
      setEvents([]);
      setCompleted(null);
      setFailed(null);
      setPaused(null);
      setResuming(false);
      setAborting(false);
    }
  }, [open]);

  const reset = () => {
    setEvents([]);
    setCompleted(null);
    setFailed(null);
    setPaused(null);
    setResuming(false);
    setAborting(false);
  };

  const onAbort = useCallback(async () => {
    if (!paused) return;
    setAborting(true);
    try {
      await mergeAbort(paused.op_id);
      // Daemon emits merge.aborted which clears `paused` for us.
    } catch (err) {
      console.error("merge_abort failed", err);
      setFailed(`abort failed: ${String(err)}`);
    } finally {
      setAborting(false);
    }
  }, [paused, mergeAbort]);

  return (
    <Sheet open={open} onOpenChange={onOpenChange}>
      <SheetContent
        side="bottom"
        className="flex h-[60vh] flex-col bg-card px-6 py-5"
      >
        <SheetHeader className="shrink-0 gap-1">
          <div className="flex items-center gap-2">
            <SheetTitle className="font-serif text-[22px] italic leading-tight text-foreground">
              Merge progress
            </SheetTitle>
            {useMock && (
              <Badge
                variant="outline"
                className="border-border-soft font-mono text-[10px] text-muted-foreground"
                title="Routed through the recording mock — no real gh / gs / git calls. Toggle in Settings to enable real merges."
              >
                mock mode
              </Badge>
            )}
          </div>
          <SheetDescription className="text-[12.5px] text-muted-foreground">
            {useMock
              ? "Recording-mock run — your PRs and branches won't change. Live FSM steps from the daemon."
              : "Live FSM steps from the daemon. The sheet closes automatically when the merge completes."}
          </SheetDescription>
        </SheetHeader>

        <div className="mt-4 flex min-h-0 flex-1 flex-col gap-1.5 overflow-y-auto rounded-md border border-border-soft bg-secondary p-3">
          {events.length === 0 && !completed && !failed && !paused && !resuming && (
            <p className="text-[13px] text-muted-foreground">
              Waiting for merge events…
            </p>
          )}
          {events.map((e, i) => (
            <div
              key={i}
              className="flex items-center gap-2.5 font-mono text-[12px]"
            >
              <Badge
                variant="outline"
                className="border-border-soft font-mono text-[10px] text-muted-foreground"
              >
                {e.state ?? e.phase ?? "?"}
              </Badge>
              <span className="truncate text-foreground">
                {e.branch ?? "(stack)"}
              </span>
            </div>
          ))}

          {/* Paused-on-conflict card. Amber styling so it reads as
              actionable but not as an error. The two buttons cover
              the only paths forward from here. */}
          {paused && (
            <div
              className="mt-2 flex flex-col gap-2 rounded-md border border-amber-500/40 bg-amber-500/10 p-3"
              role="alert"
            >
              <div className="flex items-center gap-2">
                <Badge className="border-amber-500/50 bg-amber-500/15 font-mono text-[10px] text-amber-700 dark:text-amber-300">
                  paused
                </Badge>
                <span className="truncate font-mono text-[12.5px] text-foreground">
                  {paused.branch ?? "(restack)"}
                </span>
              </div>
              <p className="text-[12.5px] leading-snug text-muted-foreground">
                The restack hit a conflict. Resolve the conflicting files,
                then the merge will continue automatically.
                {paused.remaining_unmerged != null
                  ? ` ${paused.remaining_unmerged} file(s) still need resolution.`
                  : ""}
              </p>
              <div className="flex flex-wrap items-center gap-2">
                <Button
                  size="sm"
                  variant="default"
                  disabled={!onOpenConflicts}
                  onClick={() => onOpenConflicts?.()}
                >
                  Open conflict resolver
                </Button>
                <Button
                  size="sm"
                  variant="outline"
                  disabled={aborting}
                  onClick={onAbort}
                >
                  {aborting ? "Aborting…" : "Abort merge"}
                </Button>
              </div>
            </div>
          )}

          {resuming && !paused && (
            <p className="mt-2 font-mono text-[12.5px] font-medium text-muted-foreground">
              ↻ resuming merge after conflict resolution…
            </p>
          )}

          {completed && (
            <p className="mt-2 font-mono text-[12.5px] font-medium text-success">
              ✓ merge complete (op {completed})
            </p>
          )}
          {failed && (
            <p className="mt-2 font-mono text-[12.5px] font-medium text-destructive">
              ✗ {failed}
            </p>
          )}
        </div>

        <div className="mt-4 flex shrink-0 items-center justify-between gap-2">
          <Button
            size="sm"
            variant="ghost"
            onClick={reset}
            className="text-muted-foreground"
          >
            Clear log
          </Button>
          <SheetClose asChild>
            <Button size="sm" variant="outline">
              Close
            </Button>
          </SheetClose>
        </div>
      </SheetContent>
    </Sheet>
  );
}
