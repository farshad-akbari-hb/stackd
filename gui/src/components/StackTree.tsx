/**
 * Stack-tree renderer with PR badges.
 *
 * M1 W2: shows each branch's PullRequest (if any) next to the name —
 * #number, state, mergeable. Polish (clickable rows, CI rollup, review
 * decision colors) lands in W3 once the GraphQL fetch is wired.
 */

import { Badge } from "@/components/ui/badge";
import type { Branch, PrState, Stack } from "@/ipc";

interface StackTreeProps {
  stack: Stack;
  selectedBranch?: string | null;
  onSelectBranch?: (name: string) => void;
}

interface Node {
  branch: Branch;
  depth: number;
}

function flatten(stack: Stack): Node[] {
  const byName = new Map(stack.branches.map((b) => [b.name, b]));
  const out: Node[] = [];
  const visit = (name: string, depth: number) => {
    const b = byName.get(name);
    if (!b) return;
    out.push({ branch: b, depth });
    for (const child of b.children) {
      visit(child, depth + 1);
    }
  };
  visit(stack.trunk, 0);
  return out;
}

export function StackTree({ stack, selectedBranch, onSelectBranch }: StackTreeProps) {
  const ordered = flatten(stack).slice().reverse();
  return (
    <ul className="flex flex-col gap-1 font-mono text-sm leading-7">
      {ordered.map(({ branch, depth }) => {
        const isSelected = selectedBranch === branch.name;
        return (
          <li
            key={branch.name}
            className="flex items-center gap-2"
            style={{ paddingLeft: `${depth * 1.25}rem` }}
          >
            <span className="text-muted-foreground select-none">
              {branch.children.length > 0 ? "├──" : "└──"}
            </span>
            <button
              onClick={() => onSelectBranch?.(branch.name)}
              className={
                "flex flex-1 items-center gap-2 rounded px-1 hover:bg-muted/50 " +
                (isSelected ? "bg-muted" : "") +
                (branch.is_current ? " font-semibold text-foreground" : "")
              }
              disabled={!onSelectBranch}
            >
              <span>{branch.name}</span>
              {branch.is_current && (
                <span className="text-xs text-muted-foreground">◀ current</span>
              )}
              {branch.pr && <PrBadges pr={branch.pr} />}
            </button>
          </li>
        );
      })}
    </ul>
  );
}

function PrBadges({ pr }: { pr: NonNullable<Branch["pr"]> }) {
  return (
    <>
      <a
        href={pr.url}
        target="_blank"
        rel="noopener noreferrer"
        className="text-xs text-muted-foreground hover:underline"
      >
        #{pr.number}
      </a>
      <PrStateBadge state={pr.state} />
      {pr.mergeable === "CONFLICTING" && (
        <Badge variant="destructive">conflict</Badge>
      )}
    </>
  );
}

function PrStateBadge({ state }: { state: PrState }) {
  if (state === "DRAFT") return <Badge variant="outline">draft</Badge>;
  if (state === "OPEN") return <Badge>open</Badge>;
  if (state === "MERGED") return <Badge variant="secondary">merged</Badge>;
  return <Badge variant="secondary">closed</Badge>;
}
