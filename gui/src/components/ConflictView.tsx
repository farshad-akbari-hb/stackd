/**
 * ConflictView — M0 Day 3 spike harness.
 *
 * Loads the three fixture files baked into the bundle via Vite's
 * ?raw imports and feeds them to MergeView. "Save resolution" just
 * stashes the result in local state for now (the daemon doesn't
 * yet have a `restack.resolve` IPC method — that arrives in M5
 * Week 16). The point of the spike is to prove the editor can
 * render + accept hunks.
 */

import { useCallback, useState } from "react";

import { Badge } from "@/components/ui/badge";

import { MergeView, type ThreeWaySources } from "@/components/MergeView";

// Vite's ?raw query gives us the file contents as strings at build time.
import baseTxt from "../../../tests/fixtures/conflict/base.txt?raw";
import oursTxt from "../../../tests/fixtures/conflict/ours.txt?raw";
import theirsTxt from "../../../tests/fixtures/conflict/theirs.txt?raw";

const FIXTURE: ThreeWaySources = {
  base: baseTxt,
  ours: oursTxt,
  theirs: theirsTxt,
};

export function ConflictView() {
  const [savedResolution, setSavedResolution] = useState<string | null>(null);

  const onSave = useCallback(async (resolved: string) => {
    setSavedResolution(resolved);
    // Real wiring to daemon.restack.resolve lands in M5.
    console.log("[spike] resolved content:", resolved);
  }, []);

  return (
    <div className="flex flex-col gap-4">
      <header className="flex items-center justify-between">
        <div className="flex items-center gap-2">
          <h3 className="text-sm font-semibold">Conflict spike</h3>
          <Badge variant="secondary">@codemirror/merge</Badge>
        </div>
        {savedResolution !== null && (
          <Badge>{savedResolution.split("\n").length} lines saved</Badge>
        )}
      </header>
      <MergeView sources={FIXTURE} onSave={onSave} />
      {savedResolution !== null && (
        <details className="rounded-md border border-border bg-muted/20 p-3">
          <summary className="cursor-pointer text-xs text-muted-foreground">
            Saved resolution (preview)
          </summary>
          <pre className="mt-2 overflow-auto whitespace-pre-wrap font-mono text-xs">
            {savedResolution}
          </pre>
        </details>
      )}
    </div>
  );
}
