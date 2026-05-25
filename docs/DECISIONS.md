# M0 Decisions Log

A working log of decisions made during M0. Folds into `M0-RESULTS.md`
at Day 6 (per IMPLEMENTATION-PLAN.md §2 Day 6).

Each entry is dated, names the alternatives considered, gives the
chosen path, and what triggers a revisit.

---

## D1. NDJSON over Unix socket (M0 Day 1)

**Decision:** Hand-rolled JSON-RPC-2.0-shaped framing over Unix socket
instead of `jsonrpsee`.

**Why:**
- `jsonrpsee`'s bundled transports are HTTP / WebSocket. Wiring it to
  a Unix socket requires writing a custom transport adapter against
  its `tower::Service` abstraction — non-trivial, no docs.
- ~200 LOC of `serde_json` + `tokio::io::AsyncBufReadExt` gives us
  request/response + notification fan-out with full control over
  framing and easy `nc -U` debuggability.
- Subscription semantics are simple enough we don't need jsonrpsee's
  machinery yet.

**Cost:** we re-implement reconnect / id correlation / notification
routing. ~250 LOC across `daemon/src/ipc/{protocol,connection,server,
methods,events}.rs` + `gui/src-tauri/src/daemon_client.rs`. Tested
manually via `nc -U`.

**Revisit:** M1 Week 1. If we start to want bidirectional streaming
beyond simple subscriptions (e.g. uploading file content to the
daemon mid-call), evaluate `jsonrpsee` again.

---

## D2. `tauri::async_runtime::spawn` from `setup` (M0 Day 1)

**Decision:** Inside Tauri's `setup` callback, spawn long-lived async
tasks with `tauri::async_runtime::spawn`, never `tokio::spawn`.

**Why:** the `setup` callback runs on the main thread before Tauri's
own tokio reactor is established as the "current" runtime. Calling
`tokio::spawn` there panics with `there is no reactor running`.
Reproduced and fixed in-place.

**Revisit:** never — this is just a documented gotcha.

---

## D3. CodeMirror merge view, not Monaco (M0 Day 3)

**Decision:** `@codemirror/merge` for v1's 3-way merge UI. Monaco's
merge editor is **out of scope for v1**.

**Why we didn't use Monaco merge:**
- Monaco's merge editor lives at `vs/workbench/contrib/mergeEditor/`
  inside VS Code's workbench.
- `@codingame/monaco-vscode-api` exposes ~30 service-overrides, but
  there is **no standalone merge-editor service-override** package.
- Wiring up `getWorkbenchServiceOverride()` requires bringing in 13+
  service-override packages, 4 web workers, and an
  `IWorkbenchConstructionOptions` config — and there's no guarantee
  the merge contribution is reachable without the full sidebar UI.
- §10 risk-register row "M0 3-way merge UI tractability" rates this
  as High likelihood / High impact. Day 3 + 4 of M0 are budgeted for
  the spike; pivoting on Day 3 keeps M0 on schedule.

**Why CodeMirror works:**
- `@codemirror/merge` 6.12.1 ships a `MergeView` class that takes
  `{a, b, parent}` and renders side-by-side diff with chunk
  accept/reject. Documented, simple, ~190 KB of JS gzipped (incl.
  `@codemirror/view` + `@codemirror/state`).
- Two-pane isn't strictly three-way, but git's stage-1/2/3 model maps
  cleanly: BASE goes in a read-only pane above; OURS vs THEIRS goes
  in the MergeView.
- Confirmed renders against `tests/fixtures/conflict/{base,ours,
  theirs}.txt`. "Use ours" / "Use theirs" / "Save resolution"
  buttons all functional.

**Cost:** lower polish than VS Code's merge editor (e.g. no per-line
"accept incoming" gutter buttons baked in; we add them ourselves).
Acceptable trade for shipping on schedule.

**Revisit:** v1.5. Re-evaluate Monaco merge if `@codingame/monaco-
vscode-api` adds a focused merge-editor service-override, or if a
new community package wraps just the merge editor.

---

## D4. shadcn preset = `nova` + base = `radix` (M0 Day 0)

**Decision:** initialise shadcn with `--preset nova --base radix`.

**Why:** the IMPLEMENTATION-PLAN named `radix-nova` (default style +
Slate base + CSS vars), but shadcn 4.8 renamed presets. `nova` with
`radix` base is the closest equivalent today and remains the
recommended default.

**Revisit:** never — purely cosmetic.

---

## D5. Tauri crate name kept as `gui` (M0 Day 0)

**Decision:** the Tauri crate scaffolded by `create-tauri-app` is
named `gui` (not `stackd-gui`). Cargo workspace addresses members by
path so this is harmless.

**Revisit:** the polish phase before v1.0 release — rename to
`stackd-gui` along with the bin name. Touch list is tracked.

---

## D6. Tailwind v4 (M0 Day 0)

**Decision:** Tailwind v4 (`tailwindcss@4.3`, `@tailwindcss/vite`) —
the plan said "Tailwind 3.4+", and v4 dropped recently. `shadcn init`
auto-detected v4 and configured `@theme inline` blocks in
`index.css`.

**Cost:** v4 changes config from JS to CSS. shadcn handled the
migration cleanly. Documenting so future contributors aren't
surprised.

**Revisit:** never — purely a versioning bump.
