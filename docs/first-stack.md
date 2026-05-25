# Your first stack

A walk-through from "empty repo" to "stackd renders the tree."

## 1. Set up a git-spice repo

```bash
mkdir my-feature && cd my-feature
git init -b main
echo "# my-feature" > README.md
git add README.md
git commit -m "Initial commit"
gs repo init --trunk main --remote origin   # or --remote=none for local
```

## 2. Build a stack

```bash
echo "step 1" > a.txt
git add a.txt
gs branch create feature/step-1 -m "step 1"

echo "step 2" > b.txt
git add b.txt
gs branch create feature/step-2 -m "step 2"

echo "step 3" > c.txt
git add c.txt
gs branch create feature/step-3 -m "step 3"
```

`gs log short` should now show:

```
    ┏━■ feature/step-3 ◀
  ┏━┻□ feature/step-2
┏━┻□ feature/step-1
main
```

## 3. Add the repo to stackd

Open stackd → sidebar → paste the absolute path to `my-feature` →
"Set repo." The stack tree appears in the main pane within a second.

## 4. Submit + merge

Once the branches are pushed (`gs stack submit`), the stackd
sidebar polls GitHub every 15 seconds for PR state. Click a branch
to see its diff in side-by-side mode. Toggle "vs parent" /
"cumulative" via the badges in the diff header.

When the stack is ready, click "Merge stack" (mock mode default).
The MergeProgress panel slides up with live FSM events from the
daemon.
