/**
 * MergeConfirmDialog — last-line-of-defence before a real merge runs.
 *
 * Layout (top → bottom):
 *   ┌─ DialogHeader ──────────────────────────────────────┐
 *   │ Title + one-line irreversibility note              │
 *   ├─ Summary row ──────────────────────────────────────┤
 *   │ trunk · "merging N of M PRs"                       │
 *   ├─ Strategy picker ──────────────────────────────────┤
 *   │ [ Squash ] [ Merge ] [ Rebase ]                    │
 *   ├─ Scope picker ─────────────────────────────────────┤
 *   │ "Merge the bottom N PR(s) from this stack"         │
 *   │ [1] [2] [3]                                        │
 *   ├─ Targeted branches (live preview) ─────────────────┤
 *   │ #1 feat/foo · #2 feat/bar                          │
 *   ├─ Collapsible "Show exact commands" ────────────────┤
 *   │ per-PR gh/gs/git sequence                          │
 *   ├─ INV-2 footnote (muted) ───────────────────────────┤
 *   └─ Footer: [ Cancel ] [ Merge N PR(s) — run for real ]
 *
 * Invariants enforced in the UI:
 *   - Scope is a contiguous bottom-up *prefix* of the stack
 *     (encoded as a single integer N ∈ [1, M], so invalid
 *      selections are unrepresentable).
 *   - Strategy is one of squash | merge | rebase; the dialog
 *     opens at the user's default but does not persist changes.
 *
 * The retarget step is the one where INV-2 matters; we surface
 * it explicitly with the "happens before delete" note.
 */

import { useEffect, useState } from "react";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Separator } from "@/components/ui/separator";
import type { MergeStrategy } from "@/hooks/useSettings";

export interface MergeTarget {
  branch: string;
  pr_number: number;
}

const STRATEGIES: MergeStrategy[] = ["squash", "merge", "rebase"];

interface MergeConfirmDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** Full bottom-up order of mergeable targets in the active stack. */
  targets: MergeTarget[];
  trunk: string;
  /** Initial strategy (from user's global settings). The user can
   *  override per-merge without changing the persisted default. */
  defaultStrategy: MergeStrategy;
  /** Called with the actual subset + strategy the user confirmed. */
  onConfirm: (
    selected: MergeTarget[],
    strategy: MergeStrategy,
  ) => void | Promise<void>;
}

export function MergeConfirmDialog({
  open,
  onOpenChange,
  targets,
  trunk,
  defaultStrategy,
  onConfirm,
}: MergeConfirmDialogProps) {
  const total = targets.length;
  // Default: merge the whole stack (matches old behaviour).
  const [count, setCount] = useState(total);
  const [strategy, setStrategy] = useState<MergeStrategy>(defaultStrategy);
  const [showCommands, setShowCommands] = useState(false);
  const [running, setRunning] = useState(false);

  // Reset whenever the dialog re-opens or the upstream stack changes.
  useEffect(() => {
    if (open) {
      setCount(total || 1);
      setStrategy(defaultStrategy);
      setShowCommands(false);
      setRunning(false);
    }
  }, [open, total, defaultStrategy]);

  const selected = targets.slice(0, Math.min(count, total));
  const confirmLabel = running
    ? "Merging…"
    : selected.length === 1
      ? `Merge PR #${selected[0]?.pr_number} — run for real`
      : `Merge ${selected.length} PRs — run for real`;

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-w-2xl">
        <DialogHeader>
          <DialogTitle>Confirm real merge</DialogTitle>
          <DialogDescription>
            Real-mode is on. The daemon will run the exact sequence below
            in order. Once <code className="font-mono text-xs">gh pr merge</code>{" "}
            lands for the first PR, this cannot be undone.
          </DialogDescription>
        </DialogHeader>

        <div className="flex flex-col gap-4">
          {/* Summary */}
          <div className="flex flex-wrap items-center gap-2">
            <Badge variant="secondary">
              trunk · <span className="font-mono ml-1">{trunk}</span>
            </Badge>
            <Badge>
              {selected.length} of {total} PR{total === 1 ? "" : "s"}
            </Badge>
          </div>

          <Separator />

          {/* Strategy picker */}
          <Field
            label="Merge strategy"
            hint="Overrides your default for this run only."
          >
            <ButtonRow
              options={STRATEGIES.map((s) => ({ value: s, label: cap(s) }))}
              value={strategy}
              onChange={setStrategy}
            />
          </Field>

          {/* Scope picker */}
          <Field
            label="How many PRs"
            hint="Stacked merges must run bottom-up — the picker covers the bottom N of the stack."
          >
            <ButtonRow
              options={range(1, total).map((n) => ({
                value: n,
                label: String(n),
              }))}
              value={count}
              onChange={setCount}
            />
          </Field>

          <Separator />

          {/* Targeted list */}
          <div className="flex flex-col gap-1.5">
            <span className="text-xs font-medium text-muted-foreground">
              Will merge in this order
            </span>
            <ol className="flex flex-col gap-1">
              {selected.map((t, i) => (
                <li
                  key={t.branch}
                  className="flex items-center gap-2 rounded-md border border-border bg-muted/30 px-2.5 py-1.5"
                >
                  <span className="font-mono text-[0.7rem] text-muted-foreground">
                    {i + 1}.
                  </span>
                  <Badge variant="outline" className="font-mono text-[0.7rem]">
                    #{t.pr_number}
                  </Badge>
                  <span className="truncate font-mono text-xs">{t.branch}</span>
                </li>
              ))}
              {selected.length === 0 && (
                <li className="rounded-md border border-dashed border-border px-2.5 py-3 text-center text-xs text-muted-foreground">
                  No PRs selected.
                </li>
              )}
            </ol>
          </div>

          {/* Commands toggle */}
          <div className="flex flex-col gap-2">
            <Button
              size="sm"
              variant="ghost"
              onClick={() => setShowCommands((v) => !v)}
              className="self-start"
              aria-expanded={showCommands}
            >
              {showCommands ? "Hide exact commands" : "Show exact commands"}
            </Button>
            {showCommands && (
              <ol className="max-h-64 overflow-y-auto rounded-md border border-border bg-muted/20 p-3 font-mono text-xs">
                {selected.map((t, idx) => (
                  <li
                    key={t.branch}
                    className="flex flex-col gap-1 py-1.5 first:pt-0 last:pb-0 [&+li]:border-t [&+li]:border-border/50 [&+li]:pt-2.5 [&+li]:mt-1"
                  >
                    <div className="text-foreground">
                      <span className="text-muted-foreground">
                        step {idx + 1} ·
                      </span>{" "}
                      <strong>#{t.pr_number}</strong> {t.branch}
                    </div>
                    <pre className="ml-3 whitespace-pre-wrap leading-relaxed text-muted-foreground">
{`gh pr merge ${t.pr_number} --${strategy}
gs repo sync
gh pr list --base ${t.branch} --state open --json number
gh pr edit <dep> --base ${trunk}       # for each dependent
git push origin --delete ${t.branch}    # AFTER all retargets land
gs stack restack
gs stack submit`}
                    </pre>
                  </li>
                ))}
              </ol>
            )}
          </div>

          <p className="text-[0.7rem] leading-relaxed text-muted-foreground">
            Each <code className="font-mono">gh pr edit --base</code> (retarget)
            is guaranteed to run before the corresponding{" "}
            <code className="font-mono">git push --delete</code> — INV-2 from
            DESIGN.md §12, enforced by the type-state FSM.
          </p>
        </div>

        <DialogFooter>
          <Button
            variant="ghost"
            onClick={() => onOpenChange(false)}
            disabled={running}
          >
            Cancel
          </Button>
          <Button
            variant="destructive"
            disabled={running || selected.length === 0}
            onClick={async () => {
              setRunning(true);
              try {
                await onConfirm(selected, strategy);
                onOpenChange(false);
              } finally {
                setRunning(false);
              }
            }}
          >
            {confirmLabel}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/* ─── helpers ─────────────────────────────────────────────── */

/** Label + hint + control wrapper. Pulled out so the two pickers
 *  read identically. */
function Field({
  label,
  hint,
  children,
}: {
  label: string;
  hint?: string;
  children: React.ReactNode;
}) {
  return (
    <div className="flex flex-col gap-1.5">
      <span className="text-xs font-medium">{label}</span>
      {children}
      {hint && (
        <span className="text-[0.7rem] text-muted-foreground">{hint}</span>
      )}
    </div>
  );
}

/** Tiny generic button-row toggle. Active = default; inactive = outline.
 *  Used for both the strategy and the scope pickers. */
function ButtonRow<T extends string | number>({
  options,
  value,
  onChange,
}: {
  options: { value: T; label: string }[];
  value: T;
  onChange: (v: T) => void;
}) {
  return (
    <div className="flex flex-wrap gap-1.5">
      {options.map((opt) => {
        const active = opt.value === value;
        return (
          <Button
            key={String(opt.value)}
            size="sm"
            variant={active ? "default" : "outline"}
            aria-pressed={active}
            onClick={() => onChange(opt.value)}
          >
            {opt.label}
          </Button>
        );
      })}
    </div>
  );
}

function cap(s: string): string {
  return s.charAt(0).toUpperCase() + s.slice(1);
}

function range(lo: number, hi: number): number[] {
  if (hi < lo) return [];
  return Array.from({ length: hi - lo + 1 }, (_, i) => lo + i);
}
