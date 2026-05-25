# M2 Results — In-app diff viewer (v0.2)

**Status:** ✅ COMPLETE. **Ship label: v0.2.** Gate: proceed to M3.

M2 spans IMPLEMENTATION-PLAN.md §4 (Weeks 4-6). Goal: clicking any
branch in the stack tree opens its diff with full Monaco rendering,
file tree, and the two diff modes (vs-parent / cumulative).

## Exit criteria

| Criterion | Status |
|-----------|--------|
| Selecting a PR opens diff in main pane | ✅ Click branch → PrDetail mounts |
| File tree shows changed files with +/- counts | ✅ FileTree component |
| Monaco DiffEditor renders w/ syntax highlighting | ✅ via @monaco-editor/react |
| vs-parent / cumulative toggle | ✅ Badge buttons in PrDetail header |
| Files >1MB show placeholder | ✅ MAX_FILE_BYTES = 1_000_000 in daemon |
| Binary files show placeholder | ✅ NUL-byte detection + utf-8 fail |
| No Monaco model leak on switch | ✅ @monaco-editor/react owns lifecycle |

## Decisions added in M2

- **D15** Shell out to `git diff` / `git show` instead of gitoxide
  (W4). `gix-diff` API was still moving when we started; shelling
  out is robust + debuggable. Revisit M3 when we touch the merge
  driver — that's the natural place to swap in gitoxide.
- **D16** Monaco-editor loaded via @monaco-editor/react's CDN-based
  worker auto-loader instead of `vite-plugin-monaco-editor` (W5).
  CDN workers work fine inside Tauri's webview; switching to local-
  worker bundling is a v1.0 polish item (no app-functional reason
  to do it yet).
- **D17** Side-by-side diff via Monaco's `DiffEditor` from two full-
  file contents, not parsed unified-diff hunks (W4). Monaco computes
  its own diff client-side from `original` + `modified` — same UX,
  less code in the daemon.
- **D18** FileTree is a flat list at v0.2; folder grouping deferred
  to M5 once we add the command palette and reuse a generic tree
  widget.

## Numbers

- Tests: 30 passing (was 24 end of M1). New: 3 git-diff parser tests
  + 4 ts-rs auto-tests for FileDiff/FileStatus/DiffMode.
- IPC methods: 13 total (added pr.diff).
- New Rust LOC: ~330 (diff/git_diff.rs).
- New React LOC: ~280 (DiffViewer, FileTree, PrDetail + StackTree
  selection wiring).

## Gate: proceed to M3

All exit criteria met. M3 (merge driver — the most important
milestone for v1) is unblocked.
