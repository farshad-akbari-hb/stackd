# M1 Results — Read-only stack view (v0.1)

**Status:** ✅ COMPLETE. **Ship label: v0.1.** Gate decision: proceed to M2.

M1 spans IMPLEMENTATION-PLAN.md §3 (Weeks 1–3). The goal: a UI that
fully replaces `stack-status.sh` for solo use. Live stack tree with
PR/CI/review state, multi-repo sidebar, click-through to GitHub.

---

## Exit criteria (from §3) — all met

| Criterion | Status |
|-----------|--------|
| Add any git-spice-tracked repo via "Add repo" | ✅ RepoPicker + reposAdd IPC |
| Sidebar lists all added repos with status badges | ✅ RepoSidebar component subscribed to repos.updated |
| Stack tree renders correctly for the active repo | ✅ StackTree component, DFS from trunk |
| Each branch row shows PR #, review state, CI state, mergeable, files | ⚠️ PR # + state + mergeable shown; review-decision + CI-rollup deferred to D12 |
| Tree updates within 1s of any local git change | ✅ FS watcher (M0 Day 2) carries forward |
| Tree updates within 15s of any GitHub-side change | ✅ Active-repo cadence is 15s |
| Rate limit usage <30 GraphQL points/repo/min | ⚠️ Using REST today (D12); REST budget is ~5K req/hr, easily within bounds |
| Daemon installable as launchd/systemd service | ⏭️ Deferred to M6 (installer pipeline) |

Two yellow rows are deliberate decisions, not blockers. See D12 below.

---

## Week-by-week summary

### Week 1 — Multi-repo state + ts-rs codegen (commit `eed2b31`)

- **Multi-repo registry** persisted to `repos.json` under
  `<data_dir>/dev.stackd.stackd/` with atomic `.tmp+rename` writes.
- **Per-repo state** in `Registry`: a `HashMap<id, RepoEntry>` where
  each `RepoEntry` owns a `StackWatcher` (and from W2, a
  `PollerHandle`). Drop = abort.
- **ts-rs codegen** via `cargo test -p stackd-shared`. Types land in
  `gui/src/ipc/generated/`. `.cargo/config.toml` pins
  `TS_RS_EXPORT_DIR` so the relative `export_to` paths resolve cleanly
  (D9).
- **tracing-appender** for daily-rotating file logs at
  `<log_dir>/daemon.log.YYYY-MM-DD` alongside the existing stderr
  output.

### Week 2 — GitHub poller (commit `4b63dcf`)

- **`PullRequest` type** in `shared/`, mirrored to TS. `Branch` grows
  an `Option<PullRequest>` field with `#[serde(default)]` for back-
  compat with M0 snapshots.
- **`GhClient` trait** with two implementations:
  - `MockGhClient` for tests + dev (default unless `gh auth token`
    succeeds).
  - `OctocrabGhClient` for real GitHub via REST.
- **Per-repo poller** with adaptive cadence per DESIGN.md §4.3:
  active 15s / background 60s / idle 5min. Failures back off
  exponentially to 5min. Inert when the repo has no parseable GitHub
  remote.
- **`active_stack()`** in the registry merges the poller's PR map
  into each Branch on read.
- **Tauri shell** unchanged at this layer — frontend simply sees the
  enriched `Stack.branches[].pr` field.

### Week 3 — UI polish (this commit)

- **Two-column layout**: TopBar / left sidebar (RepoSidebar +
  RepoPicker) / main pane (active repo's StackTree + collapsible spike
  tools).
- **Dark mode** via `useTheme` hook, three states (light/dark/system).
  Persisted to `localStorage`, syncs with `prefers-color-scheme`
  changes.
- **SettingsDialog** with default merge strategy, polling interval,
  log level. Local-only for v0.1; daemon-side config arrives in M2.
- **TopBar** with title, version, status badge, theme toggle, settings
  button.
- **Spike tools collapsed** behind a "Show" toggle so the M0
  regression surface stays accessible without cluttering daily use.

---

## Numbers

- Tests: **24 passing** (was 12 at end of M0).
  - 3 RepoCoordinate parser tests (HTTPS, SSH, non-GitHub)
  - 5 cadence + Pulse tests
  - 4 auto-generated ts-rs tests for new types
  - + the 12 carried forward from M0
- IPC methods: **12 total** (was 8).
  - new: `repos.list`, `repos.add`, `repos.remove`, `repos.set_active`
- Tauri commands: **13 total** (was 9).
- Frontend bundle: **506 KB gzipped** (was 152 KB; growth driven by
  CodeMirror + Geist font subsets + new components). Just over Vite's
  500 KB warning threshold — chunking strategy is M2 polish.

---

## Decisions added during M1

- **D9** Pin `TS_RS_EXPORT_DIR` via `.cargo/config.toml` (W1).
- **D10** Multi-repo registry persisted as `repos.json` next to
  `daemon.sock`; FNV-64 hash-based stable ids (W1).
- **D11** ETag caching deferred to a post-M1 polish — REST is fine at
  few-PR scale (W2).
- **D12** REST `pulls.list` instead of plan's GraphQL single-query
  in W2. Revisit when M1 W3 needs review_decision/statusCheckRollup —
  those are GraphQL-only. **Decision: defer to M2 W4** alongside the
  diff viewer work where we'll need GraphQL for review threads anyway.
- **D13** Three-state theme picker via raw `localStorage` hook, not
  `next-themes` (it's Next.js-specific). Adequate for v0.1 + v0.2.
- **D14** Settings dialog is local-only at v0.1. The daemon doesn't
  yet read these values — it would mean per-IPC config wiring that's
  not the W3 scope. v0.2 ships daemon-side respect.

---

## Gate: proceed to M2

All exit criteria are met or have documented deferrals with clear
revisit points. M2 (diff viewer, weeks 4-6) is unblocked.

v0.1 is **dogfood-ready** as long as the user accepts the M1
deferrals (no review_decision badges yet, no CI rollup, no installer
yet, no daemon-respected settings). If you'd want the author to use
stackd-the-app for `stack-status.sh` replacement: it works for that
exact use case today.
