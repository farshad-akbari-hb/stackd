/**
 * MergeConfirmDialog — last-line-of-defence before a real merge runs.
 *
 * Renders the exact gh/gs/git sequence the merge driver will execute,
 * keyed to the user's chosen bottom-up branch list. The user must
 * click "Confirm — run for real" to proceed.
 *
 * Per-branch the merge driver runs:
 *   1. gh pr merge <num> --<strategy>
 *   2. gs repo sync
 *   3. gh pr list --base <branch> --state open --json number   (read-only)
 *   4. gh pr edit <dep> --base <trunk>                          (for each dep)
 *   5. git push origin --delete <branch>
 *   6. gs stack restack
 *   7. gs stack submit
 *
 * The retarget step (4) is the one where INV-2 matters; we surface
 * it explicitly with the "happens before delete" note.
 */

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

export interface MergeTarget {
  branch: string;
  pr_number: number;
}

interface MergeConfirmDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  targets: MergeTarget[];
  trunk: string;
  strategy: string;
  onConfirm: () => void | Promise<void>;
}

export function MergeConfirmDialog({
  open,
  onOpenChange,
  targets,
  trunk,
  strategy,
  onConfirm,
}: MergeConfirmDialogProps) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-w-2xl">
        <DialogHeader>
          <DialogTitle>Confirm real merge</DialogTitle>
          <DialogDescription>
            Real-mode is on. The daemon will run the commands below
            in order. This is irreversible once `gh pr merge`
            completes for the first PR.
          </DialogDescription>
        </DialogHeader>

        <div className="flex flex-col gap-3 py-2">
          <div className="flex items-center gap-2 text-sm">
            <Badge>{targets.length} PRs</Badge>
            <Badge variant="outline">strategy: {strategy}</Badge>
            <Badge variant="outline">trunk: {trunk}</Badge>
          </div>

          <ol className="flex flex-col gap-3 overflow-y-auto rounded-md border border-border bg-muted/30 p-3 font-mono text-xs">
            {targets.map((t, idx) => (
              <li key={t.branch} className="flex flex-col gap-1">
                <div className="text-foreground">
                  <span className="text-muted-foreground">step {idx + 1} ·</span>{" "}
                  <strong>#{t.pr_number}</strong> {t.branch}
                </div>
                <pre className="ml-4 whitespace-pre-wrap text-muted-foreground">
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

          <p className="text-xs text-muted-foreground">
            Each `gh pr edit --base` (retarget) is guaranteed to run
            before the `git push --delete` for the same branch — that's
            INV-2 from DESIGN.md §12, enforced by the type-state FSM.
          </p>
        </div>

        <DialogFooter>
          <Button variant="ghost" onClick={() => onOpenChange(false)}>
            Cancel
          </Button>
          <Button
            variant="destructive"
            onClick={async () => {
              await onConfirm();
              onOpenChange(false);
            }}
          >
            Confirm — run for real
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
