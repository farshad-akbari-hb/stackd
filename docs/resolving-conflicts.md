# Resolving restack conflicts

When `gs branch restack` runs into a conflict, stackd surfaces the
three-way state (BASE / OURS / THEIRS) inside the GUI.

## What you see

1. The active repo's `.git/rebase-merge/` is populated (mid-rebase
   state).
2. stackd's "Restack conflict" card (in the spike-tools panel, or
   the main pane in v1.0+) shows:
   - Each conflicted file in tabs along the top
   - A read-only BASE pane at the top (collapsible)
   - The two-pane CodeMirror MergeView below — OURS (editable, left)
     and THEIRS (read-only, right)

## How to resolve

For each conflicted file:

1. Pick a side ("Use ours" / "Use theirs") or hand-edit the OURS pane.
2. Click "Save resolution." stackd writes the file + `git add`s it.
3. The remaining-conflicts counter decrements.

Once **all** conflicts are resolved, click "Continue restack." The
daemon runs `gs rebase continue`. If the next commit in the rebase
also conflicts, you'll see another round of conflicted files —
repeat.

## Inducing one for testing

`tests/fixtures/induce-conflict.sh` extracts the three-branch
fixture and engineers a stage-1/2/3 conflict on `shared.txt`. Run
it, point the daemon at the resulting directory (`STACKD_REPO=...`),
and the Restack conflict card lights up.

## Aborting

There's no in-app abort button at v1.0 (D31). Drop to the terminal:

```bash
gs branch restack --abort
```

stackd's FS watcher will catch the cleanup and reset the card.
