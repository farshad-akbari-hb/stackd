/**
 * Raw stack-tree renderer.
 *
 * M0 Day 2 — "unstyled, proof of data flow" per IMPLEMENTATION-PLAN
 * §2. Sorts branches bottom-up by walking from trunk via the children
 * arrays, indents per depth, marks the current branch. Polished tree
 * styling lands in M1 Week 3.
 */

import type { Branch, Stack } from "@/ipc";

interface StackTreeProps {
  stack: Stack;
}

interface Node {
  branch: Branch;
  depth: number;
}

/**
 * Walk children DFS from the trunk. Bottom-up rendering is the same
 * graph in reverse — easier to flatten as DFS then reverse-render.
 */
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

export function StackTree({ stack }: StackTreeProps) {
  const flat = flatten(stack);
  // Render top of stack at the top of the list (so flip the DFS order).
  const ordered = flat.slice().reverse();

  return (
    <ul className="font-mono text-sm leading-7">
      {ordered.map(({ branch, depth }) => (
        <li
          key={branch.name}
          className="flex items-center gap-2"
          style={{ paddingLeft: `${depth * 1.25}rem` }}
        >
          <span className="text-muted-foreground select-none">
            {branch.children.length > 0 ? "├──" : "└──"}
          </span>
          <span
            className={branch.is_current ? "font-semibold text-foreground" : ""}
          >
            {branch.name}
          </span>
          {branch.is_current && (
            <span className="text-xs text-muted-foreground">◀ current</span>
          )}
        </li>
      ))}
    </ul>
  );
}
