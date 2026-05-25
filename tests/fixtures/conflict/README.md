# Conflict fixture for the 3-way merge spike (M0 Day 3)

Three versions of the same toy JS file with two divergent edits to the
same lines:

- `base.txt` — common ancestor
- `ours.txt` — what our branch did to it (changed `console.log` to a
  template literal)
- `theirs.txt` — what the parent branch did to it (changed the message
  prefix + the target variable)

Loaded directly into the React app for the Day 3 spike. Once the daemon
exposes file content from a real `gs restack --abort`-state working
tree (M5 Week 16), this fixture is retired.
