# M0 Results — Foundation

**Status:** ✅ COMPLETE. Gate decision: **proceed to M1**.

M0's purpose per IMPLEMENTATION-PLAN.md §2 was to prove the
architecture is buildable and the riskiest UI (3-way merge) is
tractable, before committing to the remaining 19 weeks. Every Day's
exit criterion was met; the riskiest item (Monaco merge editor)
correctly triggered the documented rescope to CodeMirror.

---

## Exit criteria checklist (from IMPLEMENTATION-PLAN.md §2)

- [x] `pnpm tauri dev` opens a window rendering a shadcn `<Button>`
  — *Day 0; verified once and again every subsequent day.*
- [x] `cargo run -p stackd-daemon` boots, listens on Unix socket
  — *Day 1; `/Users/<u>/Library/Application Support/dev.stackd.stackd/daemon.sock`.*
- [x] GUI ↔ daemon round-trip ~10ms — *Day 1; verified ms-range RTT via the Ping
  button against the live daemon.*
- [x] Daemon-pushed events arrive at the GUI within 1s — *Day 1
  `test_tick` and Day 2 `stack.updated` both verified.*
- [x] Killing the daemon shows "Disconnected" then reconnects on restart
  — *Day 1; client reconnected + resubscribed within 3s of daemon
  restart.*
- [x] A 3-way merge UI renders a real fixture conflict, user can
  resolve and save back — *Day 4; CodeMirror MergeView fed by daemon's
  `restack.state` (stages :1/:2/:3); `restack.resolve` writes + `git
  add`; `restack.continue` runs `gs rebase continue` to exit code 0.*

All six pass. No exit criterion rescoped.

---

## Day-by-day

| Day | Commit | What landed | What surprised |
|-----|--------|-------------|----------------|
| 0 | `1b4cdf2` | Tauri 2.11 + React 19 + Vite 7 + Tailwind v4 + shadcn (nova/radix preset) + Cargo + pnpm workspaces + 3-branch fixture tarball. | Tauri template already on R19; Tailwind v4 dropped, shadcn auto-detected and configured it; `radix-nova` preset got renamed to `nova` with `--base radix`. |
| 1 | `72e9da7` | NDJSON-over-Unix-socket daemon IPC (hand-rolled, not jsonrpsee); Tauri-side `DaemonClient` with backoff reconnect; React `useDaemon()` + Ping + tick counter. | `tokio::spawn` inside Tauri's `setup` callback panics ("no reactor running"); must use `tauri::async_runtime::spawn`. |
| 2 | `b8b4a7b` | `shared::stack::{Stack, Branch}` types; daemon `gs log short --all --json` adapter; `notify-debouncer-mini` watching `.git/refs/heads/` + `.git/HEAD`; raw stack tree UI. | `gs` is a shell alias of `git-spice` on this machine — scripts must call `git-spice` directly. `gs log` subcommand groups are `short`/`long`, not `--all` as a top-level. `notify` emits on a `std::sync::mpsc`; bridged into tokio via `spawn_blocking`. |
| 3 | `3b01498` | 3-way merge spike. **Monaco merge editor via `@codingame/monaco-vscode-api` punted** — no standalone merge-editor service-override exists; full workbench would mean 13+ service overrides + 4 workers. **CodeMirror `@codemirror/merge` adopted** — renders against fixture files, accept/reject hunks work. | Two-pane MergeView only — git's stage-1/2/3 model maps cleanly by putting BASE in a separate read-only pane above. CodeMirror MergeView defaults to `height: auto` and collapses to 0px without an explicit container height. |
| 4 | `8c67735` | `tests/fixtures/induce-conflict.sh` produces a real `.git/rebase-merge/` state on the fixture; daemon `restack` module exposes `restack.state` / `restack.resolve` / `restack.continue`; ConflictView reads live stage content (with fixture fallback when idle). | The daemon's cached `Stack` lags slightly behind a `gs rebase continue` because the FS watcher's 200ms debounce starts after the rebase's final ref write. Acceptable for M0; will be revisited in M1. |
| 5 | `cd3777b` | Single-PR merge orchestrator with `GhAdapter` / `GsAdapter` traits. Real impls shell out, recording mocks for tests. **INV-1 and INV-2 from DESIGN.md §12 now have automated tests.** "Merge bottom PR" UI with default mock-mode shows captured call sequence. | `gh pr merge` with `--delete-branch` would have been a footgun (GH auto-closes dependents at delete time); INV-1's grep test catches any future regression. The deliberate ordering (retarget → delete) is checked in INV-2. |
| 6 | (this commit) | `M0-RESULTS.md` + `README.md` skeleton. | — |

---

## Architecture confidence after M0

| Subsystem | Confidence | Notes |
|-----------|-----------|-------|
| Tauri 2 shell | High | App opens, IPC commands work, events propagate, no native crashes encountered. |
| Daemon ↔ shell IPC | High | NDJSON is simple, debuggable with `nc -U`, no flaky reconnect cases. jsonrpsee migration not urgent. |
| `git-spice` adapter | High | JSON output is stable enough; tested against gs 0.28.0. |
| FS watcher | Medium-High | `notify` works; debounce is correct; the 200ms window is good but the *post-rebase* read lag (Day 4) suggests refresh-on-IPC-state-change should also be considered for M1. |
| 3-way merge UI | Medium | CodeMirror MergeView works but lower polish than VS Code's merge editor. Per-line gutter accept/reject buttons we'll add ourselves in M5. |
| Merge orchestrator | Medium | Sequence + INV-1/INV-2 are right; M3 brings the FSM, journal, lock label, recovery. Real-mode adapters are wired but untested against actual GitHub PRs by design. |

No subsystem currently rates "Low" or "Blocked".

---

## Decisions log (consolidated from `docs/M0-DECISIONS.md`)

| ID | Decision | Revisit |
|----|----------|---------|
| D1 | NDJSON over Unix socket instead of jsonrpsee | M1 Week 1 |
| D2 | `tauri::async_runtime::spawn` from `setup` (never `tokio::spawn`) | n/a |
| D3 | CodeMirror merge, not Monaco merge | v1.5 |
| D4 | shadcn preset `nova` + base `radix` (not the plan's `radix-nova`) | n/a |
| D5 | Tauri crate name kept as `gui` | pre-v1.0 polish |
| D6 | Tailwind v4 (not v3) | n/a |
| D7 | `STACKD_REPO=` env var as the active-repo bootstrap; full repo registry deferred to M1 | M1 Week 1 |
| D8 | Day 5 happy-path tests with mocks; real GitHub integration deferred to M3 | M3 Weeks 7-10 |

---

## Numbers

- 6 daemon unit tests + 1 shared crate test, all green.
- 2 automated invariant tests (INV-1, INV-2) out of 8 from DESIGN.md §12. Remaining 6 come online as their subsystems do (M3 Weeks 8-10 for INV-3 through INV-7; INV-8 lands with the merge driver in M3 too).
- Stub-mode merge driver covers the full happy-path call sequence in ~95 LOC.
- IPC methods exposed: `ping`, `subscribe`, `stack.get`, `repos.set`, `restack.state`, `restack.resolve`, `restack.continue`, `merge.run_happy_path`. 8 total.
- Tauri commands: `daemon_status`, `daemon_ping`, `daemon_subscribe`, `stack_get`, `repos_set`, `restack_state`, `restack_resolve`, `restack_continue`, `merge_run_happy_path`. 9 total.
- Frontend bundle 152 KB gzipped (was 73 KB after Day 1, grew with CodeMirror).

---

## Gate decision: proceed to M1

All M0 exit criteria pass. None of the cross-cutting risks in
IMPLEMENTATION-PLAN.md §10 fired. The Monaco-merge tractability risk
(rated High likelihood / High impact) was correctly handled by the
in-flight pivot to CodeMirror with no schedule slip.

M1 begins on schedule. First focus: daemon module-layout build-out
(repos registry, repo_state, GitHub poller) per §3 Week 1, and TS-RS
codegen replacing the hand-maintained `gui/src/ipc/types.ts`.
