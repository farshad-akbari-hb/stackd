/**
 * MergeProgress — slide-up Sheet showing per-branch FSM steps as the
 * merge driver fires them.
 *
 * Subscribes to merge.step / merge.completed / merge.failed /
 * merge.cancelled events. Each event updates a small in-memory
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
 * the user isn't stuck staring at "✓ merge complete". Failures stay
 * open so the error remains visible until dismissed.
 *
 * State lifecycle — IMPORTANT
 *   `events`, `completed`, and `failed` survive close→reopen because
 *   the component is always mounted (only the Sheet's visibility
 *   toggles). Two leak paths must be guarded:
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

interface MergeProgressProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** True when the active merge is the recording mock (no real
   *  GitHub calls). Renders a small badge in the header so the user
   *  isn't confused when no real PR state changes. */
  useMock?: boolean;
}

const AUTO_CLOSE_MS = 1500;

export function MergeProgress({
  open,
  onOpenChange,
  useMock = false,
}: MergeProgressProps) {
  const [events, setEvents] = useState<StepEvent[]>([]);
  const [completed, setCompleted] = useState<string | null>(null);
  const [failed, setFailed] = useState<string | null>(null);

  const onEvent = useCallback((evt: DaemonEvent) => {
    if (evt.channel === "merge.step") {
      setEvents((e) => [...e, evt.data as StepEvent]);
    } else if (evt.channel === "merge.completed") {
      const d = evt.data as { op_id?: string };
      setCompleted(d.op_id ?? "ok");
    } else if (evt.channel === "merge.failed") {
      const d = evt.data as { op_id?: string; error?: string };
      setFailed(d.error ?? d.op_id ?? "unknown");
    } else if (evt.channel === "merge.cancelled") {
      setFailed("cancelled");
    }
  }, []);

  const { subscribe, status } = useDaemon({ onEvent });

  useEffect(() => {
    if (status !== "connected") return;
    void subscribe("merge.step").catch(() => {});
    void subscribe("merge.completed").catch(() => {});
    void subscribe("merge.failed").catch(() => {});
    void subscribe("merge.cancelled").catch(() => {});
  }, [status, subscribe]);

  // Auto-close on success. Failures stay open so the user can read
  // the error before dismissing manually.
  useEffect(() => {
    if (!open || !completed || failed) return;
    const id = window.setTimeout(() => onOpenChange(false), AUTO_CLOSE_MS);
    return () => window.clearTimeout(id);
  }, [open, completed, failed, onOpenChange]);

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
    }
  }, [open]);

  const reset = () => {
    setEvents([]);
    setCompleted(null);
    setFailed(null);
  };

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
          {events.length === 0 && !completed && !failed && (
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
