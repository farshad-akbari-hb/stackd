# Resolving restack conflicts

When `gs branch restack` (or `gs stack restack`, including the one
the stack-merge driver runs after each PR merges) runs into a
conflict, stackd surfaces the three-way state (BASE / OURS / THEIRS)
inside the GUI.

## What you see

1. The active repo's `.git/rebase-merge/` is populated (mid-rebase
   state).
2. stackd's "Restack conflict" card (the Conflict screen) shows:
   - Each conflicted file in tabs along the top
   - A read-only BASE pane at the top (collapsible)
   - The two-pane CodeMirror MergeView below — OURS (editable, left)
     and THEIRS (read-only, right)
3. If the conflict came from a parked stack-merge, an amber banner
   appears above the editor: "Part of a stack-merge. Resolving the
   conflicts and clicking Continue restack will resume the parent
   merge automatically." The merge-progress sheet also stays open
   with its own amber "paused" card and an **Open conflict resolver**
   button you can use to jump back here from any screen.

## How to resolve

For each conflicted file:

1. Pick a side ("Use ours" / "Use theirs") or hand-edit the OURS pane.
2. Click "Save resolution." stackd writes the file + `git add`s it.
3. The remaining-conflicts counter decrements.

Once **all** conflicts are resolved, click "Continue restack." The
daemon runs `gs rebase continue`. If the next commit in the rebase
also conflicts, you'll see another round of conflicted files —
repeat. When the rebase finishes cleanly **and** a stack-merge op is
parked for the repo, the daemon spawns the resume automatically: the
remaining branches in the stack continue through their full
merge/sync/retarget/delete/restack/submit cycle.

## Automatic conflict reuse (rerere)

The first time the daemon starts a stack-merge in a repo it enables
git's `rerere` ("reuse recorded resolution") feature with
`autoupdate`:

```bash
git config --local rerere.enabled true
git config --local rerere.autoupdate true
```

This matters for squash-merged stacks. The same squash-context
conflict on append-style files (STATUS.md, CHANGELOG, lockfiles)
often re-appears on every branch above the merged one. With rerere
on, your first manual resolution is recorded under `.git/rr-cache/`
and replayed (and `git add`-ed) automatically the next time the
identical hunk-and-conflict pair appears. You typically only need to
resolve by hand for the first branch; the rest pass through silently.

To disable for this repo:

```bash
git config --unset rerere.enabled
git config --unset rerere.autoupdate
```

## Inducing one for testing

`tests/fixtures/induce-conflict.sh` extracts the three-branch
fixture and engineers a stage-1/2/3 conflict on `shared.txt`. Run
it, point the daemon at the resulting directory (`STACKD_REPO=...`),
and the Restack conflict card lights up.

## Aborting

Two paths now, depending on context:

- **A stack-merge op is parked at this conflict** (you see the
  amber banner). Open the merge-progress sheet and click
  **Abort merge**. The daemon runs `git-spice rebase abort` if a
  rebase is still in flight, then marks the merge op as `aborted`
  in the journal and fires `merge.aborted`. Both the sheet and the
  Conflict view drop back to their idle state.
- **Standalone restack** (no parent merge). The in-app abort
  button is part of the merge-progress sheet, so for a pure
  user-initiated restack you still drop to the terminal:

  ```bash
  gs branch restack --abort
  ```

  stackd's FS watcher will catch the cleanup and reset the card.
