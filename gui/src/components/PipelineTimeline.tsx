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

import type { Branch, ChecksCounts, Stack } from "@/ipc";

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
    // overflow-x-auto kicks in once the cumulative min-widths overflow
    // the viewport. Until then `flex-1` lets cards stretch to fill the
    // available space — small stacks look airy, deep stacks scroll
    // sideways without squishing the per-card content.
    <div className="overflow-x-auto py-5">
      {/* The inner row owns both the connector line and the card grid
        * so the line scrolls with the cards (otherwise it'd snap to
        * the viewport edges and disconnect from off-screen cards). */}
      <div className="relative flex min-w-min items-stretch px-6">
        {/* horizontal connector line — design spec: 2px */}
        <div
          className="absolute left-6 right-6 top-1/2 h-0.5 -translate-y-1/2 bg-border"
          aria-hidden="true"
        />
        {stops.map((b) => {
          const isTrunk = b.name === stack.trunk;
          const isCurrent = b.name === selectedBranch;
          return (
            // `relative z-10` lifts the card wrapper into a positive
            // stacking layer so it paints OVER the connector line.
            // The line uses `position: absolute + translate` and
            // therefore lives in the "positioned descendants" paint
            // step, which would otherwise win against static flex
            // children — that's why the line was bleeding through
            // the card faces in the latest screenshot.
            <div
              key={b.name}
              className="relative z-10 flex min-w-[200px] flex-1 justify-center"
            >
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
          // Design spec: padding 14px / 14px / 12px (top, lr, bottom).
          "rounded-[10px] bg-card px-3.5 pt-3.5 pb-3 transition-all duration-150 " +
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
          <div className="mt-2 truncate text-[12px] leading-[1.45] text-muted-foreground">
            {branch.pr.title}
          </div>
        )}
        {showSecondary && isTrunk && (
          <div className="mt-2 font-mono text-[12px] text-ink-faint">trunk</div>
        )}
        {showSecondary && !isTrunk && branch.pr && (
          <ChecksRow
            checks={branch.pr.checks}
            ciState={branch.pr.ci_state}
            updatedIso={branch.pr.last_updated}
          />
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

/* ── PR check counts + relative-updated line ─────────────────
 * Matches the design source's three-colored count pattern
 * (●N pass · ●N fail · ●N pending) with the relative time on
 * the right. Counts come from the daemon's per-PR
 * `/check-runs` fetch (see daemon/src/github/client.rs
 * fetch_checks). When every count is zero, falls back to the
 * single-state ci_state chip — that covers PRs without CI
 * configured and the period before the first poll completes.
 */
function ChecksRow({
  checks,
  ciState,
  updatedIso,
}: {
  checks: ChecksCounts;
  ciState: CiState;
  updatedIso: string;
}) {
  const total = checks.pass + checks.fail + checks.pending;
  const fallback = chipFor(ciState);
  return (
    <div className="mt-2.5 flex items-center gap-2 font-mono text-[10px] text-muted-foreground">
      {total > 0 ? (
        <>
          {checks.pass > 0 && (
            <Count color="bg-success" value={checks.pass} />
          )}
          {checks.fail > 0 && (
            <Count color="bg-destructive" value={checks.fail} />
          )}
          {checks.pending > 0 && (
            <Count color="bg-warning" value={checks.pending} />
          )}
        </>
      ) : (
        fallback && (
          <span className="inline-flex items-center gap-1">
            <span
              className={"size-[5px] rounded-full " + fallback.dot}
              aria-hidden="true"
            />
            {fallback.label}
          </span>
        )
      )}
      <span className="ml-auto text-ink-faint">{relativeShort(updatedIso)}</span>
    </div>
  );
}

function Count({ color, value }: { color: string; value: number }) {
  return (
    <span className="inline-flex items-center gap-1">
      <span className={"size-[5px] rounded-full " + color} aria-hidden="true" />
      {value}
    </span>
  );
}

function chipFor(ci: CiState): { dot: string; label: string } | null {
  if (ci === "SUCCESS") return { dot: "bg-success", label: "checks pass" };
  if (ci === "FAILURE") return { dot: "bg-destructive", label: "failing" };
  if (ci === "PENDING") return { dot: "bg-warning", label: "running" };
  return null;
}

function relativeShort(iso: string): string {
  const then = Date.parse(iso);
  if (Number.isNaN(then)) return "";
  const dSec = Math.max(0, Math.round((Date.now() - then) / 1000));
  if (dSec < 60) return `${dSec}s`;
  const dMin = Math.round(dSec / 60);
  if (dMin < 60) return `${dMin}m`;
  const dHr = Math.round(dMin / 60);
  if (dHr < 24) return `${dHr}h`;
  return `${Math.round(dHr / 24)}d`;
}
