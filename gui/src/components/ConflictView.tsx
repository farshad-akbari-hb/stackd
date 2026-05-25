/**
 * ConflictView — restack conflict resolver (Pipeline redesign).
 *
 * Editorial header (italic-serif "Restack conflict" + mono meta) with
 * the CodeMirror 3-way MergeView as the body. File-switcher pills
 * along the right; one-line status footer; collapsible last-continue
 * output for debugging.
 *
 * Behaviour unchanged from M3; this is purely visual. Falls back to
 * fixture content when the daemon reports `idle` (no active restack)
 * so the spike-mode demo still works.
 */

import { useCallback, useEffect, useState } from "react";

import { Button } from "@/components/ui/button";
import { PipelineButton } from "@/components/PipelineButton";

import { MergeView, type ThreeWaySources } from "@/components/MergeView";
import { useDaemon, type DaemonEvent, type RestackState } from "@/ipc";

import baseTxt from "../../../tests/fixtures/conflict/base.txt?raw";
import oursTxt from "../../../tests/fixtures/conflict/ours.txt?raw";
import theirsTxt from "../../../tests/fixtures/conflict/theirs.txt?raw";

const FIXTURE_SOURCES: ThreeWaySources = {
  base: baseTxt,
  ours: oursTxt,
  theirs: theirsTxt,
};

export function ConflictView() {
  // Track whether a stack-merge op is parked at this conflict. When
  // set, we show a banner explaining that resolving + continuing here
  // will resume the parent merge automatically. Cleared on resume /
  // abort / completion.
  const [parkedMergeOp, setParkedMergeOp] = useState<string | null>(null);

  const onRestackEvent = useCallback((event: DaemonEvent) => {
    if (event.channel === "restack.state") {
      void refresh();
    } else if (event.channel === "merge.conflict_paused") {
      const d = event.data as { op_id?: string };
      if (d.op_id) setParkedMergeOp(d.op_id);
    } else if (
      event.channel === "merge.resumed" ||
      event.channel === "merge.aborted" ||
      event.channel === "merge.completed" ||
      event.channel === "merge.failed"
    ) {
      setParkedMergeOp(null);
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

  useEffect(() => {
    void refresh();
    void subscribe("restack.state").catch(() => {});
    // Watch the merge-side channels too so the banner reflects
    // whether a stack-merge op is parked at this conflict.
    void subscribe("merge.conflict_paused").catch(() => {});
    void subscribe("merge.resumed").catch(() => {});
    void subscribe("merge.aborted").catch(() => {});
    void subscribe("merge.completed").catch(() => {});
    void subscribe("merge.failed").catch(() => {});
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

  const sources: ThreeWaySources =
    state?.kind === "conflict" && state.files.length > 0
      ? {
          base: state.files[activeIndex].base ?? "",
          ours: state.files[activeIndex].ours ?? "",
          theirs: state.files[activeIndex].theirs ?? "",
        }
      : FIXTURE_SOURCES;

  const conflictCount = state?.kind === "conflict" ? state.files.length : 0;
  const subtitle =
    state?.kind === "conflict"
      ? `${conflictCount} unresolved file${conflictCount === 1 ? "" : "s"}`
      : state?.kind === "idle"
        ? "no conflict in flight · showing fixture content"
        : "loading…";

  return (
    <div className="flex h-full flex-col gap-5">
      <header className="flex items-start justify-between gap-4">
        <div className="min-w-0">
          <h2 className="font-serif text-[26px] italic leading-tight text-foreground">
            Restack conflict
          </h2>
          <p className="mt-1 font-mono text-[12px] text-muted-foreground">
            {subtitle}
          </p>
        </div>
        {state?.kind === "conflict" && state.files.length > 1 && (
          <div className="flex flex-wrap gap-1.5">
            {state.files.map((f, i) => (
              <Button
                key={f.path}
                size="sm"
                variant={i === activeIndex ? "default" : "outline"}
                onClick={() => setActiveIndex(i)}
                className="font-mono text-[11px]"
              >
                {f.path}
              </Button>
            ))}
          </div>
        )}
      </header>

      {parkedMergeOp && (
        <div
          className="rounded-md border border-amber-500/40 bg-amber-500/10 px-4 py-2.5 text-[13px] leading-snug"
          role="status"
        >
          <strong className="font-medium text-foreground">
            Part of a stack-merge.
          </strong>{" "}
          <span className="text-muted-foreground">
            Resolving the conflicts and clicking{" "}
            <span className="font-mono text-[12px]">Continue restack</span>{" "}
            will resume the parent merge automatically. To abandon the
            whole stack-merge, use{" "}
            <span className="font-mono text-[12px]">Abort merge</span> in
            the merge-progress sheet.
          </span>
        </div>
      )}

      {error && <p className="text-[13px] text-destructive">{error}</p>}

      <div className="rounded-lg border border-border bg-card p-1.5">
        <MergeView sources={sources} onSave={onSave} />
      </div>

      <footer className="flex items-center justify-between gap-3">
        <span className="text-[12px] text-muted-foreground">
          {state?.kind === "conflict"
            ? `editing ${state.files[activeIndex]?.path ?? ""}`
            : "use the editor above to stage a resolution"}
        </span>
        <PipelineButton
          density="dialog"
          onClick={onContinue}
          disabled={busy || state?.kind !== "conflict"}
        >
          Continue restack
        </PipelineButton>
      </footer>

      {continueOutput && (
        <details className="rounded-md border border-border-soft bg-secondary p-3">
          <summary className="cursor-pointer text-[12px] text-muted-foreground">
            Last continue output
          </summary>
          <pre className="mt-2 overflow-auto whitespace-pre-wrap font-mono text-[12px] text-foreground">
            {continueOutput}
          </pre>
        </details>
      )}
    </div>
  );
}
