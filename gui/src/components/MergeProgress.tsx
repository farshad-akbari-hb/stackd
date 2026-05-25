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
 */

import { useCallback, useEffect, useState } from "react";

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
}

const AUTO_CLOSE_MS = 1500;

export function MergeProgress({ open, onOpenChange }: MergeProgressProps) {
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

  // Wipe the log when the sheet closes so a subsequent merge starts
  // from a clean slate. Without this, a second merge appends to the
  // first run's log.
  useEffect(() => {
    if (!open) {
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
      <SheetContent side="bottom" className="flex h-[60vh] flex-col">
        <SheetHeader className="shrink-0">
          <SheetTitle>Merge progress</SheetTitle>
          <SheetDescription>
            Live FSM steps from the daemon. Closes automatically when the
            merge completes.
          </SheetDescription>
        </SheetHeader>

        <div className="mt-4 flex min-h-0 flex-1 flex-col gap-1.5 overflow-y-auto rounded-md border border-border bg-muted/20 p-3 text-sm">
          {events.length === 0 && !completed && !failed && (
            <p className="text-muted-foreground">Waiting for merge events…</p>
          )}
          {events.map((e, i) => (
            <div key={i} className="flex items-center gap-2 font-mono text-xs">
              <Badge variant="outline" className="font-mono text-[0.7rem]">
                {e.state ?? e.phase ?? "?"}
              </Badge>
              <span className="truncate">{e.branch ?? "(stack)"}</span>
            </div>
          ))}
          {completed && (
            <p className="mt-2 font-medium text-emerald-600 dark:text-emerald-400">
              ✓ merge complete (op {completed})
            </p>
          )}
          {failed && (
            <p className="mt-2 font-medium text-destructive">✗ {failed}</p>
          )}
        </div>

        <div className="mt-3 flex shrink-0 items-center justify-between gap-2">
          <Button size="sm" variant="ghost" onClick={reset}>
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
