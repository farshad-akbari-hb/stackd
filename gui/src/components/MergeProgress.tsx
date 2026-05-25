/**
 * MergeProgress — slide-up Sheet showing per-branch FSM steps as the
 * merge driver fires them.
 *
 * Subscribes to merge.step / merge.completed / merge.failed /
 * merge.cancelled events. Each event updates a small in-memory
 * timeline.
 *
 * v0.5: progress is text-based ("feature/a → merging"). Real per-PR
 * checkboxes + ETA come in M3 W9 polish (we have the wire format;
 * just need the visuals).
 */

import { useCallback, useEffect, useState } from "react";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Sheet,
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

  const reset = () => {
    setEvents([]);
    setCompleted(null);
    setFailed(null);
  };

  return (
    <Sheet open={open} onOpenChange={onOpenChange}>
      <SheetContent side="bottom" className="h-[40vh]">
        <SheetHeader>
          <SheetTitle>Merge progress</SheetTitle>
          <SheetDescription>
            Live FSM steps from the daemon. Closes automatically on done/failed.
          </SheetDescription>
        </SheetHeader>
        <div className="mt-4 flex flex-col gap-2 overflow-y-auto text-sm">
          {events.length === 0 && !completed && !failed && (
            <p className="text-muted-foreground">Waiting for merge events…</p>
          )}
          {events.map((e, i) => (
            <div key={i} className="flex items-center gap-2 font-mono text-xs">
              <Badge variant="outline">{e.state ?? e.phase ?? "?"}</Badge>
              <span>{e.branch ?? "(stack)"}</span>
            </div>
          ))}
          {completed && (
            <p className="font-medium text-emerald-600 dark:text-emerald-400">
              ✓ merge complete (op {completed})
            </p>
          )}
          {failed && (
            <p className="font-medium text-destructive">✗ {failed}</p>
          )}
        </div>
        <div className="mt-4">
          <Button size="sm" variant="outline" onClick={reset}>
            Clear log
          </Button>
        </div>
      </SheetContent>
    </Sheet>
  );
}
