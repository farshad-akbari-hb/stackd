/**
 * ConflictView — pulls real conflict state from the daemon and feeds
 * it into MergeView. On "Save resolution" it calls restack.resolve;
 * on "Continue restack" (shown when zero conflicts remain) it calls
 * restack.continue.
 *
 * This replaces the static fixture-based component from Day 3.
 * (The Day 3 fixture files are still bundled — re-used by the spike
 * smoke test below when the daemon reports `idle`.)
 */

import { useCallback, useEffect, useState } from "react";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";

import { MergeView, type ThreeWaySources } from "@/components/MergeView";
import { useDaemon, type DaemonEvent, type RestackState } from "@/ipc";

// Day 3 fixture content — used as a fallback when there is no active
// repo or no conflict in flight. The user can still play with the UI.
import baseTxt from "../../../tests/fixtures/conflict/base.txt?raw";
import oursTxt from "../../../tests/fixtures/conflict/ours.txt?raw";
import theirsTxt from "../../../tests/fixtures/conflict/theirs.txt?raw";

const FIXTURE_SOURCES: ThreeWaySources = {
  base: baseTxt,
  ours: oursTxt,
  theirs: theirsTxt,
};

export function ConflictView() {
  const onRestackEvent = useCallback((event: DaemonEvent) => {
    if (event.channel === "restack.state") {
      void refresh();
    }
  }, []);

  const { restackState, restackResolve, restackContinue, subscribe } = useDaemon({
    onEvent: onRestackEvent,
  });

  const [state, setState] = useState<RestackState | null>(null);
  const [activeIndex, setActiveIndex] = useState(0);
  const [continueOutput, setContinueOutput] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      const s = await restackState();
      setState(s);
      setError(null);
      if (s.kind === "conflict" && activeIndex >= s.files.length) {
        setActiveIndex(0);
      }
    } catch (err) {
      setError(String(err));
    }
  }, [restackState, activeIndex]);

  // Seed + subscribe to restack.state events.
  useEffect(() => {
    void refresh();
    void subscribe("restack.state").catch(() => {});
  }, [refresh, subscribe]);

  const onSave = useCallback(
    async (resolved: string) => {
      if (state?.kind !== "conflict") return;
      const file = state.files[activeIndex];
      setBusy(true);
      try {
        await restackResolve(file.path, resolved);
        await refresh();
      } catch (err) {
        setError(String(err));
      } finally {
        setBusy(false);
      }
    },
    [state, activeIndex, restackResolve, refresh],
  );

  const onContinue = useCallback(async () => {
    setBusy(true);
    setContinueOutput(null);
    try {
      const r = await restackContinue();
      setContinueOutput(
        `exit ${r.exit_code}${r.stderr ? "\n\n" + r.stderr : ""}`,
      );
      await refresh();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }, [restackContinue, refresh]);

  // Decide which sources to feed into MergeView.
  const sources: ThreeWaySources =
    state?.kind === "conflict" && state.files.length > 0
      ? {
          base: state.files[activeIndex].base ?? "",
          ours: state.files[activeIndex].ours ?? "",
          theirs: state.files[activeIndex].theirs ?? "",
        }
      : FIXTURE_SOURCES;

  const conflictCount = state?.kind === "conflict" ? state.files.length : 0;

  return (
    <div className="flex flex-col gap-4">
      <header className="flex items-center justify-between">
        <div className="flex items-center gap-2">
          <h3 className="text-sm font-semibold">Restack conflict</h3>
          <StatusBadge state={state} />
        </div>
        {state?.kind === "conflict" && (
          <div className="flex items-center gap-1">
            {state.files.map((f, i) => (
              <Button
                key={f.path}
                size="sm"
                variant={i === activeIndex ? "default" : "outline"}
                onClick={() => setActiveIndex(i)}
              >
                {f.path}
              </Button>
            ))}
          </div>
        )}
      </header>

      {error && <p className="text-sm text-destructive">{error}</p>}

      <MergeView sources={sources} onSave={onSave} />

      <footer className="flex items-center justify-between gap-3">
        <span className="text-xs text-muted-foreground">
          {state?.kind === "conflict"
            ? `${conflictCount} unresolved file${conflictCount === 1 ? "" : "s"} · editing ${
                state.files[activeIndex]?.path ?? ""
              }`
            : state?.kind === "idle"
              ? "No conflict in flight — showing fixture content for spike testing."
              : "Loading…"}
        </span>
        <Button
          size="sm"
          onClick={onContinue}
          disabled={busy || state?.kind !== "conflict"}
        >
          Continue restack
        </Button>
      </footer>

      {continueOutput && (
        <details className="rounded-md border border-border bg-muted/20 p-3">
          <summary className="cursor-pointer text-xs text-muted-foreground">
            Last continue output
          </summary>
          <pre className="mt-2 overflow-auto whitespace-pre-wrap font-mono text-xs">
            {continueOutput}
          </pre>
        </details>
      )}
    </div>
  );
}

function StatusBadge({ state }: { state: RestackState | null }) {
  if (!state) return <Badge variant="secondary">unknown</Badge>;
  if (state.kind === "idle") return <Badge variant="secondary">idle</Badge>;
  if (state.kind === "conflict")
    return <Badge variant="destructive">{state.files.length} conflict(s)</Badge>;
  return <Badge variant="destructive">error</Badge>;
}
