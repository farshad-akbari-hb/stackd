/**
 * CommandPalette — ⌘K omnibar.
 *
 * Per IMPLEMENTATION-PLAN.md §7 W17:
 *   - Fuzzy search over all branches in the active stack (jump-to)
 *   - All ops: New branch, Track, Submit branch, Submit stack,
 *     Restack branch, Restack stack, Merge stack, Open in browser,
 *     Switch repo.
 *
 * Uses shadcn Command + Dialog. ⌘K toggles open globally; ESC
 * closes.
 */

import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

import {
  Command,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
} from "@/components/ui/command";
import { Dialog, DialogContent, DialogTitle } from "@/components/ui/dialog";
import type { Stack } from "@/ipc";

interface CommandPaletteProps {
  stack: Stack | null;
  /** Set the focused branch in the main pane (StackTree selection). */
  onSelectBranch?: (name: string) => void;
}

export function CommandPalette({ stack, onSelectBranch }: CommandPaletteProps) {
  const [open, setOpen] = useState(false);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const meta = e.metaKey || e.ctrlKey;
      if (meta && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setOpen((v) => !v);
      }
    };
    // TopBar's Search button dispatches this event so we don't have to
    // lift `open` up into App.tsx just to support a click trigger.
    const onOpenEvent = () => setOpen(true);
    window.addEventListener("keydown", onKey);
    window.addEventListener("stackd:open-palette", onOpenEvent);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("stackd:open-palette", onOpenEvent);
    };
  }, []);

  const run = useCallback(
    async (action: () => Promise<unknown> | void) => {
      setOpen(false);
      try {
        await action();
      } catch (e) {
        console.error("command failed", e);
      }
    },
    [],
  );

  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogContent className="max-w-xl p-0">
        <DialogTitle className="sr-only">Command palette</DialogTitle>
        <Command>
          <CommandInput placeholder="Type a command…" />
          <CommandList>
            <CommandEmpty>No results.</CommandEmpty>

            {stack && (
              <CommandGroup heading="Jump to branch">
                {stack.branches.map((b) => (
                  <CommandItem
                    key={b.name}
                    value={`branch ${b.name}`}
                    onSelect={() => {
                      setOpen(false);
                      onSelectBranch?.(b.name);
                    }}
                  >
                    {b.name}
                  </CommandItem>
                ))}
              </CommandGroup>
            )}

            <CommandGroup heading="Branch ops">
              <CommandItem
                onSelect={() =>
                  run(async () => {
                    const name = prompt("New branch name?");
                    if (!name) return;
                    const message = prompt("Commit message?") ?? undefined;
                    await invoke("branch_create", { name, target: null, message });
                  })
                }
              >
                New branch…
              </CommandItem>
              <CommandItem
                onSelect={() =>
                  run(async () => {
                    const name = prompt("Branch to submit (blank = current)?") ?? "";
                    await invoke("branch_submit", { name: name || null });
                  })
                }
              >
                Submit branch
              </CommandItem>
              <CommandItem onSelect={() => run(() => invoke("stack_submit"))}>
                Submit stack
              </CommandItem>
            </CommandGroup>

            <CommandGroup heading="Restack">
              <CommandItem
                onSelect={() =>
                  run(() =>
                    invoke("restack_start", { scope: "stack", name: null }),
                  )
                }
              >
                Restack stack
              </CommandItem>
              <CommandItem
                onSelect={() =>
                  run(async () => {
                    const name = prompt("Branch to restack?");
                    if (!name) return;
                    await invoke("restack_start", { scope: "branch", name });
                  })
                }
              >
                Restack branch…
              </CommandItem>
            </CommandGroup>
          </CommandList>
        </Command>
      </DialogContent>
    </Dialog>
  );
}
