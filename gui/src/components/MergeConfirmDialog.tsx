/**
 * MergeConfirmDialog — Pipeline redesign.
 *
 * Editorial confirmation before a real merge fires. Owns its own
 * strategy + scope state so the user can override the global default
 * per run.
 *
 * Visual structure:
 *   ┌─ DialogHeader ───────────────────────────────────────┐
 *   │ "Merge {N} PR(s)?" — italic-serif headline          │
 *   │ one-line irreversibility note (muted)                │
 *   ├─ summary badges ─────────────────────────────────────┤
 *   │ trunk · "N of M selected"                            │
 *   ├─ Strategy picker ────────────────────────────────────┤
 *   │ [ Squash ] [ Merge ] [ Rebase ]                      │
 *   ├─ Scope picker ───────────────────────────────────────┤
 *   │ [1] [2] [3]  ← bottom-up prefix; invalid states     │
 *   │              unrepresentable.                         │
 *   ├─ "Will merge in this order" preview ─────────────────┤
 *   ├─ "Show exact commands" toggle (collapsed by default)─┤
 *   └─ Cancel / Merge button (accent, not destructive)     │
 *
 * INV-2 (retarget-before-delete) footnote stays — it earns the
 * dialog its trust.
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
import { PipelineButton } from "@/components/PipelineButton";
import type { MergeStrategy } from "@/hooks/useSettings";

export interface MergeTarget {
  branch: string;
  pr_number: number;
}

const STRATEGIES: MergeStrategy[] = ["squash", "merge", "rebase"];

interface MergeConfirmDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  targets: MergeTarget[];
  trunk: string;
  defaultStrategy: MergeStrategy;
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
  const [count, setCount] = useState(total);
  const [strategy, setStrategy] = useState<MergeStrategy>(defaultStrategy);
  const [showCommands, setShowCommands] = useState(false);
  const [running, setRunning] = useState(false);

  useEffect(() => {
    if (open) {
      setCount(total || 1);
      setStrategy(defaultStrategy);
      setShowCommands(false);
      setRunning(false);
    }
  }, [open, total, defaultStrategy]);

  const selected = targets.slice(0, Math.min(count, total));
  const title =
    selected.length === 1
      ? "Merge this PR?"
      : selected.length === total
        ? "Merge the entire stack?"
        : `Merge ${selected.length} of ${total} PRs?`;
  const confirmLabel = running
    ? "Merging…"
    : selected.length === 1
      ? `Merge PR #${selected[0]?.pr_number}`
      : `Merge ${selected.length} PRs`;

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="w-[520px] max-w-[520px] gap-5 rounded-xl border-border bg-card p-7">
        <DialogHeader className="gap-2">
          <DialogTitle className="font-serif text-[32px] leading-tight italic tracking-[-0.5px] text-foreground">
            {title}
          </DialogTitle>
          <DialogDescription className="text-[13.5px] leading-relaxed text-muted-foreground">
            The daemon will run the exact sequence below in order. Once{" "}
            <code className="font-mono text-foreground">gh pr merge</code>{" "}
            lands for the first PR, this cannot be undone.
          </DialogDescription>
        </DialogHeader>

        <div className="flex flex-col gap-5">
          {/* Summary */}
          <div className="flex flex-wrap items-center gap-2">
            <Badge variant="secondary" className="font-mono text-[11px]">
              trunk · {trunk}
            </Badge>
            <Badge className="font-mono text-[11px]">
              {selected.length} of {total} PR{total === 1 ? "" : "s"}
            </Badge>
          </div>

          <Separator className="bg-border-soft" />

          <Field
            label="Strategy"
            hint="Overrides your default for this run only."
          >
            <ButtonRow
              options={STRATEGIES.map((s) => ({ value: s, label: cap(s) }))}
              value={strategy}
              onChange={setStrategy}
            />
          </Field>

          <Field
            label="How many PRs"
            hint="Bottom-up — the picker covers the bottom N of the stack."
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

          <Separator className="bg-border-soft" />

          {/* Targeted list */}
          <div className="flex flex-col gap-2">
            <SectionLabel>Will merge in this order</SectionLabel>
            <ol className="flex flex-col gap-1.5">
              {selected.map((t, i) => (
                <li
                  key={t.branch}
                  className="flex items-center gap-3 rounded-md border border-border-soft bg-secondary px-3 py-2"
                >
                  <span className="font-mono text-[10px] text-ink-faint">
                    {i + 1}.
                  </span>
                  <Badge
                    variant="outline"
                    className="font-mono text-[10px] text-muted-foreground"
                  >
                    #{t.pr_number}
                  </Badge>
                  <span className="truncate font-mono text-[12.5px] text-foreground">
                    {t.branch}
                  </span>
                </li>
              ))}
              {selected.length === 0 && (
                <li className="rounded-md border border-dashed border-border-soft px-3 py-3 text-center text-[12px] text-muted-foreground">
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
              className="self-start text-muted-foreground"
              aria-expanded={showCommands}
            >
              {showCommands ? "Hide exact commands" : "Show exact commands"}
            </Button>
            {showCommands && (
              <ol className="max-h-64 overflow-y-auto rounded-md border border-border-soft bg-secondary p-3 font-mono text-[12px]">
                {selected.map((t, idx) => (
                  <li
                    key={t.branch}
                    className="flex flex-col gap-1 py-2 first:pt-0 last:pb-0 [&+li]:border-t [&+li]:border-border-soft [&+li]:pt-3 [&+li]:mt-1"
                  >
                    <div className="text-foreground">
                      <span className="text-muted-foreground">
                        step {idx + 1} ·
                      </span>{" "}
                      <strong>#{t.pr_number}</strong> {t.branch}
                    </div>
                    <pre className="ml-3 leading-relaxed text-muted-foreground whitespace-pre-wrap">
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

          <p className="text-[11px] leading-relaxed text-ink-faint">
            Each <code className="font-mono">gh pr edit --base</code>{" "}
            (retarget) is guaranteed to run before the corresponding{" "}
            <code className="font-mono">git push --delete</code> — INV-2 from
            DESIGN.md §12, enforced by the type-state FSM.
          </p>
        </div>

        <DialogFooter className="gap-2">
          <PipelineButton
            density="dialog"
            variant="outline"
            onClick={() => onOpenChange(false)}
            disabled={running}
            className="text-muted-foreground"
          >
            Cancel
          </PipelineButton>
          <PipelineButton
            density="dialog"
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
          </PipelineButton>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/* ─── helpers ─────────────────────────────────────────────── */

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
      <SectionLabel>{label}</SectionLabel>
      {children}
      {hint && <span className="text-[11px] text-ink-faint">{hint}</span>}
    </div>
  );
}

function SectionLabel({ children }: { children: React.ReactNode }) {
  return (
    <span className="font-mono text-[10px] tracking-[0.04em] text-ink-faint uppercase">
      {children}
    </span>
  );
}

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
