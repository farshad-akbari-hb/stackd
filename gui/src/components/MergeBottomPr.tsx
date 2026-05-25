/**
 * MergeBottomPr — Day 5 spike harness.
 *
 * Lets the user pick a bottom PR number + branch and trigger the
 * happy-path orchestrator. Defaults to mock-mode so no real GitHub
 * calls happen — flip the toggle for real-mode once you point the
 * daemon at a repo with an actual remote.
 *
 * The mock-mode result shows the captured call log so the M0
 * exit-criterion "verify dependent PR's base was correctly retargeted
 * to main and no auto-close occurred" can be eyeballed.
 */

import { useCallback, useState } from "react";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";

import { useDaemon, type MergeHappyPathResult, type MockCall } from "@/ipc";

interface FormState {
  bottomPrNumber: number;
  bottomBranch: string;
  trunk: string;
  strategy: "squash" | "merge" | "rebase";
  useMock: boolean;
  mockDependents: string;
}

const INITIAL: FormState = {
  bottomPrNumber: 100,
  bottomBranch: "feature/a",
  trunk: "main",
  strategy: "squash",
  useMock: true,
  mockDependents: "101,102",
};

export function MergeBottomPr() {
  const { mergeRunHappyPath } = useDaemon();
  const [form, setForm] = useState<FormState>(INITIAL);
  const [result, setResult] = useState<MergeHappyPathResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const parseDependents = useCallback((raw: string): number[] => {
    return raw
      .split(",")
      .map((s) => s.trim())
      .filter((s) => s.length > 0)
      .map((s) => Number(s))
      .filter((n) => Number.isFinite(n));
  }, []);

  const onMerge = useCallback(async () => {
    setBusy(true);
    setError(null);
    setResult(null);
    try {
      const r = await mergeRunHappyPath({
        bottom_pr_number: form.bottomPrNumber,
        bottom_branch: form.bottomBranch,
        trunk: form.trunk,
        strategy: form.strategy,
        use_mock: form.useMock,
        mock_dependents: parseDependents(form.mockDependents),
      });
      setResult(r);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }, [form, mergeRunHappyPath, parseDependents]);

  return (
    <div className="flex flex-col gap-4">
      <div className="grid grid-cols-2 gap-3">
        <Labeled label="Bottom PR #">
          <Input
            type="number"
            value={form.bottomPrNumber}
            onChange={(e) => setForm({ ...form, bottomPrNumber: Number(e.target.value) || 0 })}
          />
        </Labeled>
        <Labeled label="Bottom branch">
          <Input
            value={form.bottomBranch}
            onChange={(e) => setForm({ ...form, bottomBranch: e.target.value })}
          />
        </Labeled>
        <Labeled label="Trunk">
          <Input
            value={form.trunk}
            onChange={(e) => setForm({ ...form, trunk: e.target.value })}
          />
        </Labeled>
        <Labeled label="Mock dependents (comma-separated)">
          <Input
            value={form.mockDependents}
            disabled={!form.useMock}
            onChange={(e) => setForm({ ...form, mockDependents: e.target.value })}
          />
        </Labeled>
      </div>

      <div className="flex items-center justify-between gap-3">
        <label className="flex items-center gap-2 text-sm">
          <input
            type="checkbox"
            checked={form.useMock}
            onChange={(e) => setForm({ ...form, useMock: e.target.checked })}
          />
          Use mock (no real gh/gs calls)
        </label>
        <Button onClick={onMerge} disabled={busy}>
          {busy ? "Merging…" : "Merge bottom PR"}
        </Button>
      </div>

      {error && <p className="text-sm text-destructive">{error}</p>}

      {result && (
        <div className="flex flex-col gap-2 rounded-md border border-border bg-muted/20 p-3">
          <div className="flex items-center gap-2">
            <Badge>{result.mode}</Badge>
            <span className="text-sm">
              merged PR <strong>{result.report.merged_pr}</strong> ·{" "}
              {result.report.retargeted_prs.length} retargeted ·{" "}
              deleted <code className="text-xs">{result.report.deleted_branch}</code>
            </span>
          </div>
          {result.mode === "mock" && (
            <CallLog calls={result.calls} />
          )}
        </div>
      )}
    </div>
  );
}

function Labeled({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div className="flex flex-col gap-1">
      <span className="text-xs text-muted-foreground">{label}</span>
      {children}
    </div>
  );
}

function CallLog({ calls }: { calls: MockCall[] }) {
  return (
    <details>
      <summary className="cursor-pointer text-xs text-muted-foreground">
        Captured call sequence ({calls.length})
      </summary>
      <ol className="mt-2 list-decimal pl-5 font-mono text-xs">
        {calls.map((c, i) => (
          <li key={i}>{formatCall(c)}</li>
        ))}
      </ol>
    </details>
  );
}

function formatCall(call: MockCall): string {
  if (typeof call === "string") return call;
  const [key] = Object.keys(call);
  const payload = (call as Record<string, unknown>)[key];
  return `${key} ${JSON.stringify(payload)}`;
}
