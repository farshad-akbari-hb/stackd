/**
 * PipelineTimeline — horizontal stack visualization.
 *
 * Branches laid out left→right as cards on a single rail:
 *   main ── feat/foo ── feat/bar ── feat/baz
 *
 * Selected card has the accent border + brand-soft halo + an italic
 * "current" label below — matches the Pipeline design source
 * (redesign-stackd/project/app/pipeline.jsx > PipelineTimeline).
 *
 * Status dot maps from PR.ci_state:
 *   SUCCESS → success    PENDING → warning
 *   FAILURE → destructive NONE   → muted
 *   trunk   → muted
 *
 * `branchFont` switches name typography between mono ('Geist Mono')
 * and serif italic ('Instrument Serif'). The setting lands in
 * Settings during phase 7 — for now defaults to mono.
 */

import type { Branch, Stack } from "@/ipc";

/* ── ordering ────────────────────────────────────────────────
 * Stack is a tree with a single trunk; in the common stacked-PR
 * case each branch has exactly one child. Build the linear path
 * from trunk through first-child at each step. Forks (rare for
 * stacks) get pruned — we keep the eldest-first branch. */
function linearOrder(stack: Stack): Branch[] {
  const byName = new Map(stack.branches.map((b) => [b.name, b]));
  const trunk = byName.get(stack.trunk);
  if (!trunk) return stack.branches;
  const ordered: Branch[] = [trunk];
  let cur = trunk;
  while (cur.children.length > 0) {
    const next = byName.get(cur.children[0]);
    if (!next) break;
    ordered.push(next);
    cur = next;
  }
  return ordered;
}

type CiState = NonNullable<Branch["pr"]>["ci_state"];

function dotClass(branch: Branch, isTrunk: boolean): string {
  if (isTrunk || !branch.pr) return "bg-muted-foreground";
  const ci: CiState = branch.pr.ci_state;
  if (ci === "SUCCESS") return "bg-success";
  if (ci === "PENDING") return "bg-warning";
  if (ci === "FAILURE") return "bg-destructive";
  return "bg-muted-foreground";
}

export interface PipelineTimelineProps {
  stack: Stack;
  selectedBranch: string | null;
  onSelectBranch: (name: string) => void;
  /** mono = Geist Mono, serif = Instrument Serif italic. Default mono. */
  branchFont?: "mono" | "serif";
  /** Render secondary meta line (PR title) under each name. Default true. */
  showSecondary?: boolean;
}

export function PipelineTimeline({
  stack,
  selectedBranch,
  onSelectBranch,
  branchFont = "mono",
  showSecondary = true,
}: PipelineTimelineProps) {
  const stops = linearOrder(stack);

  return (
    <div className="relative py-5">
      {/* horizontal connector line */}
      <div
        className="absolute left-6 right-6 top-1/2 h-px -translate-y-1/2 bg-border"
        aria-hidden="true"
      />
      <div
        className="relative grid gap-0 px-6"
        style={{
          gridTemplateColumns: `repeat(${stops.length}, minmax(0, 1fr))`,
        }}
      >
        {stops.map((b) => {
          const isTrunk = b.name === stack.trunk;
          const isCurrent = b.name === selectedBranch;
          return (
            <div key={b.name} className="flex justify-center">
              <BranchCard
                branch={b}
                isTrunk={isTrunk}
                isCurrent={isCurrent}
                branchFont={branchFont}
                showSecondary={showSecondary}
                onClick={() => onSelectBranch(b.name)}
              />
            </div>
          );
        })}
      </div>
    </div>
  );
}

interface BranchCardProps {
  branch: Branch;
  isTrunk: boolean;
  isCurrent: boolean;
  branchFont: "mono" | "serif";
  showSecondary: boolean;
  onClick: () => void;
}

function BranchCard({
  branch,
  isTrunk,
  isCurrent,
  branchFont,
  showSecondary,
  onClick,
}: BranchCardProps) {
  const displayName = isTrunk
    ? "main"
    : branch.name.replace(/^feat\//, "").replace(/^fix\//, "");

  return (
    <button
      type="button"
      onClick={onClick}
      className="block w-full max-w-[240px] cursor-pointer text-left"
    >
      <div
        className={
          "rounded-[10px] bg-card px-3.5 py-3 transition-shadow " +
          (isCurrent
            ? "border border-primary shadow-[0_0_0_3px_var(--brand-soft)]"
            : "border border-border")
        }
      >
        <div className="flex items-center gap-2">
          <span
            className={"size-2 shrink-0 rounded-full " + dotClass(branch, isTrunk)}
          />
          <span
            className={
              "min-w-0 flex-1 truncate font-medium text-foreground " +
              (branchFont === "serif"
                ? "font-serif text-[18px] italic"
                : "font-mono text-[13px]")
            }
          >
            {displayName}
          </span>
          {branch.pr && (
            <span className="font-mono text-[11px] text-muted-foreground">
              #{branch.pr.number}
            </span>
          )}
        </div>
        {showSecondary && !isTrunk && branch.pr?.title && (
          <div className="mt-2 truncate text-[12px] leading-snug text-muted-foreground">
            {branch.pr.title}
          </div>
        )}
        {showSecondary && isTrunk && (
          <div className="mt-2 font-mono text-[12px] text-ink-faint">trunk</div>
        )}
      </div>
      {isCurrent && (
        <div className="mt-2 text-center font-serif text-[13px] italic text-primary">
          current
        </div>
      )}
    </button>
  );
}
