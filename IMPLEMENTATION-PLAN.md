# stackd — v1 Implementation Plan

Full week-by-week build plan, M0 through M6. Reads as a working document:
treat each week's task list as a checklist, not a contract.

> See `DESIGN.md` for architecture, `TECH-STACK.md` for tooling. This doc is
> the "how we get there" companion.

---

## 0. v1 definition of done

stackd v1 ships when **all** of the following are true:

1. A user with `git-spice` + `gh` installed can `brew install stackd`
   (or download a signed installer), open a git-spice-tracked repo, and
   see a live tree of their stack.
2. They can click any PR in the tree and view its diff (with two modes:
   "vs parent" and "cumulative vs main"), with syntax highlighting and
   inline comment threads pulled from GitHub.
3. They can post a review (approve / request-changes / comment) from
   inside the app, with inline line comments.
4. They can press one button to drive the entire stack to merged state.
   The driver is journaled, resumable, and provably cannot corrupt
   GitHub state (INV-1 and INV-2 from DESIGN.md §12 have passing tests).
5. They can create branches, restack the stack, and resolve restack
   conflicts inside the app via a 3-way merge UI, then continue.
6. The app runs as a daemon + GUI pair on macOS, Linux, and Windows,
   with code-signed binaries and auto-update wired up.
7. At least three teammates besides the author use it daily without
   reverting to the bash scripts.

Anything not in the above is **not** v1.

---

## 1. Milestone map

| ID  | Name                          | Weeks   | Cum. weeks | Ship label   | Exit criteria headline                                              |
|-----|-------------------------------|---------|------------|--------------|---------------------------------------------------------------------|
| M0  | Foundation                    | Week 0  | 1          | (internal)   | Tauri+daemon+IPC alive; Day-5 spike check passes                    |
| M1  | Read-only stack view          | 1–3     | 4          | v0.1         | Replaces `stack-status.sh` for the author                           |
| M2  | In-app diff viewer            | 4–6     | 7          | v0.2         | PR diffs render in-app w/ both modes; read-only                     |
| M3  | Merge driver                  | 7–10    | 11         | v0.5         | Replaces `stacked-merge.sh` end-to-end; safety invariants tested    |
| M4  | Reviews & comments            | 11–13   | 14         | v0.7         | Approve / request changes / inline comments from inside the app     |
| M5  | git-spice GUI + restack       | 14–17   | 18         | v0.9         | Branch ops + restack-with-conflicts UI working                      |
| M6  | Polish & release              | 18–19   | 20         | **v1.0**     | Signed, installable on three OSes; 3+ teammate users                |

**Total:** 19 working weeks (Week 0 + 19 working). With 30% buffer for
slippage and reviews: ~6 calendar months at 40 hrs/wk.

### Ship cadence

Each milestone produces a tagged release. v0.1 and v0.5 in particular
are real shipping points: dogfood them with teammates before continuing.
Feedback from v0.5 should inform M4–M5 priorities.

---

## 2. M0 — Foundation (Week 0)

**Goal:** prove the architecture is buildable and the riskiest UI
(3-way merge) is tractable, before committing to the remaining 19
weeks.

**Exit criteria (all must pass to proceed to M1):**

- `pnpm tauri dev` opens a window rendering a shadcn `<Button>`.
- `cargo run -p stackd-daemon` boots, listens on Unix socket.
- GUI ↔ daemon round-trip: `ping` from React → daemon → response → React
  state update, in ~10ms.
- Daemon-pushed events arrive at the GUI within 1s of the trigger.
- Killing the daemon shows a "Disconnected" banner; restarting it
  reconnects automatically.
- A 3-way merge UI renders a real fixture conflict and the user can
  resolve, accept, save back to disk.

If any of those fail by EOW, see §10 for the rescope decision protocol.

### Week 0 — day by day

**Day 0 (half day) — repo & scaffolding**

- Create private GitHub repo `farshadakbarin/stackd`.
- `pnpm create tauri-app` → React + Vite + TypeScript.
- Upgrade React to 19, install Tailwind + initialize shadcn.
- `pnpm dlx shadcn@latest add button badge tabs tooltip dialog
  dropdown-menu sheet command separator scroll-area resizable`.
- Set up cargo workspace:
  ```
  stackd/
    Cargo.toml          # [workspace] members = ["daemon", "shared", "gui/src-tauri"]
    daemon/
    shared/             # IPC types
    gui/
      src-tauri/
      src/
  ```
- Create fixture repo: a tarball under `tests/fixtures/repos/` with a
  3-branch stack, one branch having a known conflict against its parent.
- Commit, push.

**Day 1 — IPC plumbing**

- In `daemon/`: jsonrpsee server on Unix socket
  (`~/.local/share/stackd/daemon.sock` — create dir if missing).
- Methods: `ping()`, `subscribe(channel)`.
- In `gui/src-tauri/`: Tauri commands `daemon_ping`, `daemon_subscribe`
  that proxy to the daemon via `tokio::net::UnixStream`.
- React hook `useDaemon()` that maintains the connection and exposes
  call/subscribe.
- UI: a Ping button + a subscription counter.

**Done when:** ping round-trips; counter increments from daemon-pushed
events; reconnect works.

**Day 2 — git-spice adapter + FS watch**

- In `daemon/src/stack/`: adapter that runs `git-spice log short --all
  --json`, parses into `Stack`/`Branch` types.
- Define those types in `shared/` so both ends share them.
- FS watcher via `notify` on `.git/refs/heads/` + `.git/HEAD`, debounced
  200ms.
- Wire to push `stack.updated` events.
- UI renders the stack tree (raw, unstyled — proof of data flow).

**Done when:** opening the fixture repo shows the tree; `gs branch
create new-branch` updates the UI within 1 second.

**Day 3 — Monaco merge editor: try the hard path**

- Embed Monaco in the React app.
- Try the Monaco merge editor: explore `@codingame/monaco-vscode-api`
  for exposing the merge editor service.
- Goal: render BASE / OURS / THEIRS panes from three fixture files.
- Wire accept-ours / accept-theirs buttons.

**Decision criterion (the spike's whole point):**
- End of day: can we render the merge editor and accept a hunk?
  - **Yes** → continue with Monaco for v1. Document integration steps.
  - **Painful but plausible** → continue to Day 4 polishing.
  - **Blocked** → switch to CodeMirror Day 4. Lower ceiling, ships.

**Day 4 — Merge editor refinement OR CodeMirror fallback**

- *Path A (Monaco worked):* multi-file conflict UI, gutter indicators,
  navigation. Connect to a daemon-emitted `restack.conflict` event.
- *Path B (CodeMirror fallback):* `@codemirror/merge` setup, same UX
  surface. Document why we fell back.

**Done when:** a real git-spice restack conflict — induced on the
fixture repo — can be resolved end-to-end through the GUI.

**Day 5 — End-to-end happy path**

- Implement a single-PR merge in the daemon (no FSM, no journal yet):
  `gh pr merge --squash` → `gs repo sync` → retarget dependents via
  GitHub API → delete remote branch → `gs stack restack` → `gs stack
  submit`.
- Add a "Merge bottom PR" button.
- Demo end-to-end on the fixture repo. Verify dependent PR's base was
  correctly retargeted to `main` and no auto-close occurred.

**Done when:** one full merge of a 3-deep stack works.

**Day 6 (half day) — Writeup & gate**

- Write `M0-RESULTS.md` in the repo: what worked, what surprised,
  decisions made, library locks (Monaco vs CodeMirror, gix vs git2),
  any milestone reshuffles.
- Decision gate: continue to M1, or rescope (see §10).

---

## 3. M1 — Read-only stack view (Weeks 1–3)

**Goal:** ship v0.1 — a UI that fully replaces `stack-status.sh` for
solo use. Live stack tree with PR/CI/review state, multi-repo sidebar,
click-through to GitHub.

**Exit criteria:**

- Open any git-spice-tracked repo via "Add repo".
- Sidebar lists all added repos with status badges.
- Stack tree renders correctly for the active repo, sorted bottom-up.
- Each branch row shows: PR #, review state, CI state, mergeable state,
  files changed.
- Tree updates within 1s of any local git change (branch create, push,
  checkout).
- Tree updates within 15s of any GitHub-side change (review, CI flip).
- Rate limit usage: <30 GraphQL points per repo per minute under
  steady-state load.
- Daemon installable as a launchd / systemd service (rough cut OK).

### Week 1 — Daemon skeleton & state model

**Tasks:**

- Daemon module layout: `ipc`, `repos`, `repo_state`, `stack`,
  `github`, `fs_watcher`, `journal`, `events`, `lock` (stubs for the
  last several).
- `DaemonState` struct with a registry of `RepoState`s.
- `repos.list` / `repos.add` / `repos.remove` IPC methods.
- Persist registered repos to `~/.config/stackd/repos.json`.
- Bootstrap on daemon start: load registry, spawn a `RepoState` for
  each, start FS watchers.
- Daemon log file at `~/.local/share/stackd/logs/daemon.log` via
  `tracing` + `tracing-appender` (daily rotation).
- Set up the shared `shared/` crate with all IPC types behind a
  `Versioned` enum so we can evolve safely.
- TypeScript type generation via `ts-rs` — daemon emits `*.ts` files
  on `cargo build`.
- GUI consumes the generated types in `gui/src/ipc/`.

**Risks:** ts-rs may need feature flags for non-trivial types
(enums-with-data). If so, switch to `specta` (better Rust ergonomics)
— budget 2 hours to evaluate.

**Definition of done for the week:**

- Daemon boots, registers repos from JSON, exposes IPC.
- TS types generated and imported in the GUI.

### Week 2 — GitHub poller & stack model

**Tasks:**

- `github` module: octocrab client with a configurable base URL
  (deferred-but-ready for GHE).
- ETag-aware GraphQL client: single query fetches all open PRs for a
  repo with PR #, state, base/head refs, reviewDecision, mergeable,
  statusCheckRollup. ETag cached per (repo, query).
- Adaptive polling cadence as per DESIGN.md §4.3.
- Auth: `gh auth token` at startup; recheck on 401.
- Rate limit budget tracking; emit `rate_limit.low` when remaining < 10%.
- `stack` module: parse `gs log short --all --json` into the `Stack`
  type from the M0 day. Add `is_outdated` detection (compare branch's
  recorded `base_sha_at_track` to parent's current head SHA).
- Merge GitHub data into the stack model: each `Branch` carries an
  `Option<PullRequest>`.
- Diff stats per branch (`git diff --shortstat parent...branch`) — via
  gitoxide.

**Risks:** gitoxide diff API may be incomplete; if so, shell out to
`git diff --shortstat`. Document and move on.

**Definition of done for the week:**

- `stack.get(repo_id)` returns a fully-populated `Stack` with PR data
  attached.
- Poller wakes up on cadence, fetches, updates state, emits
  `stack.updated`.

### Week 3 — UI: stack tree + sidebar + polish

**Tasks:**

- Main layout: left rail (repo sidebar) + main pane (stack tree + PR
  detail placeholder) + top bar.
- Repo sidebar: list registered repos, status badge per repo (any CI
  failing? any merge op in progress?). "Add repo" button opens a
  native file dialog via Tauri's `dialog` API.
- Stack tree: render bottom-up, tree indent per depth, each row shows
  branch name + PR badge + review badge + CI badge + mergeable badge +
  file count.
- Hover row → tooltip with branch parent + head SHA.
- Click row → updates a selected-branch Zustand store (PR detail
  panel comes in M2; for now show "Open on GitHub" link).
- Empty / loading / error states for: no repos, gh auth missing, daemon
  not running, rate-limit exhausted.
- Subscription wiring: `useStackSubscription(repoId)` hook.
- Visual polish: shadcn theme dialed in, dark mode toggle, scaled type.
- Settings dialog (initial): default merge strategy, polling overrides,
  log level.

**Definition of done for the week (v0.1 ship):**

- `stackd` is installable on macOS via a `tar.gz` containing the
  daemon binary + a launchd plist + the .app bundle.
- The author switches their workflow from `stack-status.sh` to stackd
  for 1 week.
- Bugs found in that week feed M2/M3 backlog.

**Ship gate v0.1:** internal release, author + 1 teammate try it.

---

## 4. M2 — In-app diff viewer (Weeks 4–6)

**Goal:** ship v0.2 — clicking any PR in the stack tree shows its diff
with full Monaco rendering, file tree, syntax highlighting, and the two
diff modes (vs parent, cumulative). Read-only.

**Exit criteria:**

- Selecting a PR in the tree opens the diff in the main pane within
  500ms (cached) or 2s (fresh fetch).
- File tree on the left of the diff pane shows changed files with
  per-file add/del counts.
- Monaco diff editor renders the file diff with syntax highlighting.
- "vs parent" vs "cumulative" toggle works; current mode is visible.
- Files larger than 1MB show a placeholder ("file too large") instead
  of locking up Monaco.
- Binary files show a placeholder.
- Switching repos doesn't leak Monaco instances (memory).

### Week 4 — Diff data layer

**Tasks:**

- IPC: `pr.diff(repo_id, pr_number, mode)` → `FileDiff[]`.
- Diff data structure: per-file old/new path, status (added/modified/
  deleted/renamed), per-hunk old/new line ranges + content.
- Backend: for "vs parent" mode, use `git diff parent_branch...head`.
  For "cumulative" mode, use `git diff main...head`.
- Use gitoxide where it covers our needs; fall back to shelling out
  to `git diff --unified=3 -p`.
- Parse unified diff output into structured `FileDiff[]`.
- Cache diff per (pr_number, mode, head_sha) in memory; LRU eviction
  at ~200 cached.
- Detect binary / oversized files; flag and skip content.

**Risks:** parsing unified diffs ourselves is fiddly with renames and
mode changes. Use `git2-rs` or shell-out + a tested parser crate
(`unidiff` Python equivalent — for Rust try `patch` crate or write
deliberately limited parser).

**Definition of done for the week:**

- IPC returns correctly structured diff for the fixture stack in both
  modes.

### Week 5 — Monaco integration

**Tasks:**

- Install Monaco via npm: `monaco-editor`, `@monaco-editor/react`.
- Configure Monaco with Vite (worker setup is the tricky part — use
  `vite-plugin-monaco-editor` or hand-roll the workers config).
- Render `DiffEditor` per file in tabs / one-at-a-time view.
- Language detection by file extension → set Monaco language model.
- Read-only mode, side-by-side layout, gutter line numbers.
- Theme: a dark variant matching the shadcn theme. Use one of
  Monaco's built-in themes (`vs-dark`) as a starting point and tweak.
- Handle very-large files: show placeholder, allow "Load anyway".

**Risks:** Monaco worker config is the #1 stumbling block in Vite
apps. Time-box to half a day; if stuck, use `@monaco-editor/loader`
which auto-handles workers.

**Definition of done for the week:**

- Monaco DiffEditor renders a real file diff with syntax highlighting,
  in both light and dark themes.

### Week 6 — Diff UX & integration

**Tasks:**

- File tree component (left of diff): tree of changed paths, per-file
  +/- counts, click to scroll the diff to that file.
- Diff mode toggle (vs parent / cumulative) as a segmented control.
  Re-fetches data on toggle.
- Sticky file header during scroll, with file path, status badge,
  +/- counts, "View on GitHub" link.
- PR detail tabs: Overview | Files | Conversation (M4 placeholder) |
  Checks.
- Overview tab: title, description (rendered Markdown), base / head,
  linked issues, labels.
- Checks tab: list of status checks from `statusCheckRollup`, with
  external links to provider.
- Loading skeletons everywhere (shadcn `Skeleton` component).
- Keyboard nav: `j`/`k` to next/prev file, `space` to next hunk.
- Memory cleanup: dispose Monaco models on file switch / PR switch.

**Definition of done for the week (v0.2 ship):**

- User can browse any PR in the stack and see its diff comprehensively.
- Author uses stackd for code review on their own PRs (read-only — no
  posting comments yet) for 1 week.

**Ship gate v0.2:** internal release, get feedback on diff UX (mode
toggle clarity, navigation).

---

## 5. M3 — Merge driver (Weeks 7–10)

**Goal:** ship v0.5 — the merge driver. Stack merging end-to-end with
journaling, resumability, advisory locking, and integration tests
covering the critical invariants.

**Exit criteria:**

- "Merge stack" button in the GUI starts the FSM.
- Live progress panel shows the current step per PR.
- Cancel button enabled at safe boundaries only.
- Kill -9 the daemon mid-RETARGET → restart daemon → it resumes
  retargeting correctly (manual test).
- Two stackd processes on the same stack: one acquires lock, the other
  refuses to start with a clear message.
- All of INV-1 through INV-7 have automated tests.
- The merge driver replaces `stacked-merge.sh` for the author for 1
  full week without falling back to bash.

### Week 7 — FSM core & journal

**Tasks:**

- Define `MergeOp` and per-branch FSM states (DESIGN.md §7.1) in
  Rust enums.
- Type-state pattern: each transition returns a typed token of the
  next state, making out-of-order transitions a compile error.
- SQLite schema (DESIGN.md §5):
  - `merge_ops`, `per_branch_ops`, `audit_log`.
  - Migrations via `sqlx::migrate!`.
- Journal writes happen *before* the step's external call. On
  start-of-step crash → step never started → next launch re-executes.
- Module: `merge_driver` orchestrates the queue of branches and the
  FSM per branch.
- Bottom-up branch ordering using the existing `Stack` model.

**Definition of done for the week:**

- Can construct, journal, and replay a `MergeOp` against a mock GH
  client. End-to-end via unit tests.

### Week 8 — GitHub side: merge, sync, retarget, delete

**Tasks:**

- `gh pr merge --squash|--merge|--rebase` via subprocess. (Verify the
  `--delete-branch` flag is never passed; lint test + unit test.)
- `gs repo sync` subprocess; capture output for journal.
- Retarget: `gh pr list --base <bottom> --state open --json
  number,headRefName` → for each, `gh pr edit --base main`. Tolerate
  individual failures with retry.
- `git push origin --delete <branch>` — tolerate "already gone".
- `gs stack restack` then `gs stack submit` between iterations.
- Wait-until-ready loop with the same checks as `stacked-merge.sh`:
  mergeable + CI + review_decision.
- Configurable timeouts per step (default 30min for WAIT_READY).
- Interactive mode (`--interactive` equivalent): emit `merge.confirm`
  event, wait for `merge.confirm_response`, then continue.

**Risks:** `gs stack submit` failure modes are varied (auth issues,
push failures, conflicting upstream). Capture all stderr, surface
to the UI, halt on failure. Manual override / retry button required.

**Definition of done for the week:**

- A merge op runs end-to-end on the fixture repo (offline mocks first,
  then a real test repo on GitHub).

### Week 9 — Coordination, recovery, UI

**Tasks:**

- Advisory locking: label-based protocol from DESIGN.md §8.
  - On `merge.start`: read labels on bottom PR; refuse if any
    `stackd-merging:*` present; add `stackd-merging:{username}`;
    re-read to confirm; deterministic tie-break by username if race.
  - On all exit paths (complete, fail, daemon shutdown): remove label.
  - Stale lock UI: if a label is older than 2h with no activity,
    offer "Force-take lock" with confirmation.
- Crash recovery on daemon start: query SQLite for non-DONE merge_ops;
  reconcile against GitHub state (was the PR actually merged?
  retargeted? deleted?). Resume at the right step.
- Cancel handling: `Cancel` button sets `requested_cancel = true`. The
  FSM honors it at WAIT_READY, PR_DONE, and SUBMITTING boundaries
  only. Mid-hazard cancel queues "stop after this PR" and continues.
- Merge progress panel (shadcn `Sheet` slides up from bottom):
  - Branch-by-branch checklist with current step highlighted.
  - Tooltip on disabled Cancel: "In hazard window — cancellable in N
    seconds after retarget completes".
  - Estimated time remaining.
- Event-driven UI updates from `merge.step`, `merge.completed`,
  `merge.failed`.

**Definition of done for the week:**

- Full flow works through the UI on a real GitHub repo.
- Recovery test: kill daemon during RETARGETING, restart, verify it
  finishes retargeting and proceeds.

### Week 10 — Tests, edge cases, hardening

**Tasks:**

- Invariant tests (DESIGN.md §12):
  - INV-1: `grep -r 'delete-branch' merge_driver/` returns nothing.
  - INV-2: integration test with mocked GH: assert retarget calls
    precede delete call.
  - INV-3: kill-restart test using a real daemon process under
    `tokio::test` + signal.
  - INV-4: spawn two daemons (different sockets) against the same
    repo; assert second refuses with lock-held error.
  - INV-5: restack-with-conflicts test (M5 wires this; stub for now).
  - INV-6: mock PR with CI=FAILURE; assert FSM bails at WAIT_READY.
  - INV-7: assert `gs stack restack` precedes `gs stack submit`.
- Edge cases:
  - Bottom PR has no open PR (gs tracked it but never submitted) →
    surface "Submit first" prompt; do not proceed.
  - Bottom PR is draft → refuse with reason; instruct to mark ready.
  - User force-pushes a branch mid-op → FS watcher detects, FSM pauses
    until user confirms.
  - GitHub returns 5xx → exponential backoff up to 5 minutes; surface
    to UI as warning, not failure.
- Performance: a 10-PR stack must merge in under 5 minutes (excluding
  CI waits).

**Definition of done for the week (v0.5 ship):**

- Author + 2 teammates use the merge driver for their next week of
  stack merges, with bash scripts as a fallback only.
- No regressions in any of the 7 invariant tests.

**Ship gate v0.5:** this is the most important release. Author actively
recruits 2–3 teammates to dogfood. Feedback informs M4/M5 priorities.

---

## 6. M4 — Reviews & comments (Weeks 11–13)

**Goal:** ship v0.7 — turn the diff viewer into a real review tool.
Inline comments, threaded conversations, approve / request-changes /
comment review submission.

**Exit criteria:**

- Existing review threads on a PR render as inline widgets in Monaco.
- User can click a line in the diff to add a new comment; submit posts
  to GitHub.
- User can reply to a thread; submit posts to GitHub.
- User can resolve a thread.
- User can submit a review: approve / request changes / comment, with
  optional summary body.
- New comments appear in the UI within 30s of being posted (from any
  source — GitHub web, mobile, etc.).
- A "Conversation" tab shows all top-level review threads + general PR
  comments, chronological.

### Week 11 — Comment data model

**Tasks:**

- Extend `PullRequest` model with `review_threads: Vec<ReviewThread>`
  and `general_comments: Vec<IssueComment>`.
- GraphQL query for review threads: thread anchor (file, line, side),
  comments within thread (body, author, createdAt), `isResolved`,
  `isOutdated`.
- IPC: `pr.review_threads(repo_id, number)`, `pr.post_comment(...)`,
  `pr.reply_to_thread(...)`, `pr.resolve_thread(...)`,
  `pr.submit_review(repo_id, number, event, body)`.
- Polling cadence increase for the currently-open PR (every 15s when
  user is viewing).

**Risks:** GitHub's review/comment APIs split between REST and
GraphQL with inconsistent semantics (e.g., posting a single-line
comment vs starting a review). Use the v3 REST `pulls/.../reviews`
endpoint for posting; GraphQL only for reads. Document.

**Definition of done for the week:**

- Daemon can fetch + post + reply + resolve comments end-to-end.
- All actions covered by unit tests against a mocked GitHub.

### Week 12 — Inline comment UI in Monaco

**Tasks:**

- Monaco decorations + content widgets for comment threads.
- Anchor a thread to a (file, line, side) — render as an inline
  collapsible card *below* the line.
- "Add comment" UX: click in the gutter / hover button → opens an
  inline editor with shadcn `Textarea`.
- Thread card: avatars, timestamps, author handle, markdown-rendered
  body (use `react-markdown`), reply box, resolve button.
- Outdated threads visually distinguished (greyed, "outdated" badge).
- Reply optimistic UI: post locally, mark pending, swap to server
  state on response.
- Markdown editor with shadcn-styled toolbar (optional v1.5).

**Risks:** Monaco content widgets are positioned by line — if the
diff editor uses a virtual viewport, widgets may not align correctly.
Worst case: render comments in a side pane indexed by line, with a
gutter indicator. Document the call.

**Definition of done for the week:**

- Inline comments render correctly on the fixture stack's PRs.
- Posting a new comment from stackd is visible on github.com.

### Week 13 — Review submission, conversation tab, polish

**Tasks:**

- Review submission flow: a floating bar at the bottom of the diff
  view when the user has pending comments. "Finish review" opens a
  dialog with: summary textarea + Approve / Request changes / Comment
  radio + Submit button.
- Pending comments collected from inline editors; submitted as part
  of the review POST in one call (GitHub's pending-comment API).
- "Conversation" tab in PR detail: chronological list of all review
  threads + general PR comments.
- General PR comment (not anchored to a line): textarea at the bottom
  of the conversation tab.
- Notifications: when a daemon poll picks up a new comment on a PR the
  user has open, flash the tab + show an in-app toast.
- Suggested-change application: if Monaco supports applying a patch
  to the working file, wire it up. Otherwise document as v1.5.

**Definition of done for the week (v0.7 ship):**

- Author reviews a teammate's stacked PR entirely from stackd.
- Comments posted from stackd are indistinguishable from comments
  posted from github.com (correct attribution, threading, etc.).

**Ship gate v0.7:** broadens dogfood to 3+ teammates as full reviewers.

---

## 7. M5 — git-spice GUI + restack (Weeks 14–17)

**Goal:** ship v0.9 — full git-spice operations from inside the app,
including the 3-way merge UI for restack conflicts.

**Exit criteria:**

- Create a new branch on the stack (`gs branch create`) from the UI.
- Track an untracked branch (`gs branch track`).
- Move up / down the stack (`gs branch up`/`down`).
- Restack the current branch or the whole stack from the UI.
- Restack with conflicts: 3-way merge UI appears, user resolves, op
  continues without dropping to the terminal.
- Submit a single branch or the whole stack from the UI.
- Command palette (⌘K) exposes all of the above.
- All restack ops are recoverable: kill daemon mid-restack → restart →
  user picks up where they left off.

### Week 14 — Branch ops & submit

**Tasks:**

- IPC: `branch.create(name, parent)`, `branch.track(name, parent)`,
  `branch.up()`, `branch.down()`, `branch.submit(name, opts)`,
  `stack.submit(opts)`.
- Adapter functions in `daemon/` that shell out to `git-spice` and
  parse output / errors.
- New branch dialog: shadcn `Dialog` with name + parent picker.
- Branch context menu (right-click on tree row): Up / Down / Submit /
  Track / Open PR / Restack just this branch / ...
- Submit flow with confirmation when stack.submit will create *new*
  PRs (warn before draft-flood).
- Surface auth / push errors clearly.

**Definition of done for the week:**

- All non-conflict branch ops working from UI.

### Week 15 — Restack op (happy path)

**Tasks:**

- IPC: `restack.start(target)` where target is Branch | Stack.
- Daemon spawns `gs branch restack` or `gs stack restack` as a child
  process. Captures stdout/stderr in real time.
- Parse output for state transitions: starting, applying onto, done.
- Emit `restack.progress` events with per-branch status.
- Cancel: kill the child process at a safe point (`gs abort` if mid-
  rebase).
- UI: a slide-up panel like the merge panel, showing per-branch
  progress (Pending / Applying / Done / Conflict).
- Happy-path test on fixture repo without conflicts.

**Definition of done for the week:**

- Stack restack runs and reports progress through the UI.

### Week 16 — Restack with conflicts: 3-way merge UI

**Tasks:**

- Detect conflict markers in `gs restack` output and via `.git/rebase-
  merge/` existence.
- For each conflicted file:
  - Read BASE: `git show :1:<path>`.
  - Read OURS: `git show :2:<path>`.
  - Read THEIRS: `git show :3:<path>`.
  - Read working-tree (with `<<<` markers) as the current resolved
    state.
- Emit `restack.conflict` event with the file list + content.
- UI: 3-way merge editor from M0's spike work, wired against real
  daemon events.
- Tabbed per-file conflict view.
- "Resolve" button per file: writes resolved content back via
  `restack.resolve(path, content)`; daemon writes file + `git add`.
- "Continue restack" button: enabled when all files resolved;
  triggers `restack.continue_()` → daemon runs `gs continue` / `git
  rebase --continue`.
- "Abort restack": `restack.abort()` → daemon runs `gs branch
  restack --abort` / `git rebase --abort`.
- May iterate: continue can produce *more* conflicts; loop.

**Risks:** This is the highest-risk week of v1. If the M0 spike
revealed Monaco merge integration as fragile, allocate Week 16 + part
of Week 17 to recovery. If it's already working, Week 16 may finish
early.

**Definition of done for the week:**

- A real stacked-PR restack conflict (from the author's actual work)
  can be resolved entirely within stackd.

### Week 17 — Command palette, polish, integration tests

**Tasks:**

- Command palette (⌘K) using shadcn `command`:
  - Fuzzy search over all branches in the active stack (jump to).
  - All ops: New branch, Track, Submit branch, Submit stack, Restack
    branch, Restack stack, Merge stack, Open in browser, Switch repo.
  - Quick repo switcher.
- Inline outdated badges on branches: show ↻ when `is_outdated` true,
  with "Restack" button on hover.
- Keyboard shortcuts: ⌘+R restack stack, ⌘+S submit stack, ⌘+M merge
  stack, ⌘+1...9 select Nth branch in stack.
- INV-5 test: induce a conflict, run restack via stackd, resolve via
  UI, verify continue succeeds.
- Stress test: a 10-branch stack with conflicts in 3 of them; full
  restack from UI.

**Definition of done for the week (v0.9 ship):**

- Author has used stackd as their only git-spice interface for 1 week
  (no `gs` from terminal except for verification).

**Ship gate v0.9:** beta-quality release. 3+ teammate dogfooders.

---

## 8. M6 — Polish & release (Weeks 18–19)

**Goal:** ship **v1.0**. Signed binaries on three OSes, auto-update,
installable via standard package managers where applicable.

**Exit criteria:**

- macOS .dmg, notarized and signed.
- Windows installer, Authenticode-signed.
- Linux: AppImage + .deb.
- Auto-update flow demonstrated end-to-end.
- Daemon installable as a service on all three OSes.
- Onboarding screen for first launch.
- Docs site (or comprehensive README) covering install + first-stack
  workflow.

### Week 18 — Install pipelines & signing

**Tasks:**

- macOS:
  - Obtain Apple Developer ID Application cert (if not already).
  - Configure Tauri's bundler for macOS: codesign + notarize via
    `notarytool`.
  - Universal binary (arm64 + x64) in one .dmg.
  - LaunchAgent plist for the daemon; first-launch dialog asks to
    enable launch-at-login.
  - Test on a clean macOS VM.
- Windows:
  - Obtain Authenticode cert (or accept SmartScreen warnings for v1.0
    + plan reputation buildup).
  - Configure Tauri bundler for MSIX or NSIS.
  - Daemon as a logon scheduled task (avoid service privilege
    requirement).
  - Named pipe IPC path verified.
  - Test on a clean Windows 11 VM.
- Linux:
  - AppImage build via Tauri.
  - Optional: .deb + systemd-user service unit.
  - Test on Ubuntu 22.04 + Fedora 40.

**Definition of done for the week:**

- Installers exist and install correctly on clean VMs of each OS.

### Week 19 — Auto-update, onboarding, docs, release

**Tasks:**

- Tauri updater: signed update manifest at
  `https://releases.stackd.dev/updates.json` (or GitHub Pages).
- Update flow:
  1. GUI checks on launch + every 24h.
  2. Notification when update available.
  3. User clicks Update → download → daemon shut down (via IPC
     `system.shutdown_for_update`) → swap → restart daemon → GUI
     reload.
- Onboarding screen on first launch:
  - "Add your first repo" CTA.
  - Verify `gh` is installed and authenticated.
  - Verify `git-spice` is installed and at min version.
  - Optional: walkthrough of stack view → merge button.
- Docs site (use `docusaurus` or just MkDocs):
  - Install instructions per OS.
  - "Your first stack" walkthrough.
  - "Merging a stack" walkthrough.
  - "Resolving conflicts" walkthrough.
  - Troubleshooting (gh auth, daemon not starting, lock label stuck).
- GitHub release: tag `v1.0.0`, attach signed binaries, link to docs.
- Announcement: blog post, X / Bluesky, Hacker News post.

**Definition of done for the week (v1.0 ship):**

- All v1 exit criteria from §0 are met.
- 3+ teammates use stackd daily for ≥ 2 weeks.
- No INV-1 / INV-2 incidents.

---

## 9. Cross-cutting concerns

### 9.1 Testing strategy

| Layer            | Tool            | When run             | Notes |
|------------------|-----------------|----------------------|-------|
| Rust unit tests  | `cargo test`    | Every commit (CI)    | Daemon modules, parsers, FSM transitions |
| Rust integration | `cargo test`    | Every commit (CI)    | Against `wiremock` for GitHub, fixture repos |
| Live GH tests    | `cargo test --features live-gh` | Manual + nightly CI | Real ephemeral test repo created via `gh repo create` |
| Frontend unit    | Vitest          | Every commit (CI)    | Stores, hooks, utility functions |
| E2E              | Playwright      | Pre-release (manual) | Open repo, render stack, click PR, see diff |
| Invariant tests  | `cargo test --features invariants` | Every commit (CI) | INV-1 through INV-8 |

**Critical:** the live-GH end-to-end merge test against a real ephemeral
repo must run before every M3+ release. Catches things mocks don't.

### 9.2 CI/CD setup (set up in Week 1)

- GitHub Actions workflows:
  - `ci.yml`: lint + unit tests + integration tests on every PR.
  - `nightly.yml`: live-GH tests against a sentinel repo.
  - `release.yml`: triggered on tag push; builds + signs + releases
    on all three platforms.
- Cache: cargo registry + target dir keyed on lockfile.
- Matrix: macos-14 (arm64), macos-13 (x64), ubuntu-22.04, windows-latest.
- Secrets: `GH_TOKEN_TEST_REPO` (PAT scoped to a sentinel repo),
  `APPLE_ID_*`, `WINDOWS_CERT_*`.

### 9.3 Observability

- Daemon logs at `~/.local/share/stackd/logs/` via `tracing`.
  - Default level INFO; user can bump to DEBUG from settings.
  - Daily rotation; max 100 MB total.
- Audit log (separate from diagnostic) records every state-mutating
  op for incident reconstruction.
- "Report a bug" button: collects sanitized last 24h logs + system
  info, opens pre-filled GH issue.
- No telemetry / analytics in v1. (Reconsider in v2 with explicit opt-
  in.)

### 9.4 Documentation

- `README.md` — install + 5-line quickstart.
- `DESIGN.md`, `TECH-STACK.md`, `IMPLEMENTATION-PLAN.md` — design.
- `docs/` — user-facing docs site, built in Week 19.
- Code-level: `cargo doc` for daemon; TSDoc comments on shared types
  and public hooks.
- ADRs (Architecture Decision Records) for any non-obvious choice
  made during M1–M5. Store in `docs/adr/`.

### 9.5 Security

- No daemon network listener — Unix socket / named pipe only.
- Socket file uid-restricted (`chmod 0600`).
- IPC client uid check: daemon refuses connections from other uids.
- Token never persisted to disk — pulled fresh from `gh auth token`
  each daemon start.
- No anonymous telemetry. No remote logging.
- No auto-update unless signature verifies against pinned cert.
- Audit log retention: 90 days.

### 9.6 Versioning

- SemVer.
- v0.x releases until v1.0; breaking changes between v0.x are OK with
  migration notes.
- IPC version negotiated on connect: daemon advertises its version,
  GUI advertises supported range. Mismatch → "please upgrade" banner.
- DB schema migrations via `sqlx::migrate`; never destructive without
  a backup hook.

---

## 10. Risk register & rescope triggers

| Risk                                                       | Likelihood | Impact | Mitigation trigger                                                            | Rescope action                                              |
|------------------------------------------------------------|------------|--------|-------------------------------------------------------------------------------|-------------------------------------------------------------|
| M0 3-way merge UI tractability                             | High       | High   | EOD Day 4 if no real conflict resolved                                        | Defer first-class conflict UI to v1.5; v1 hands off to editor |
| Daemon install plumbing on Windows                         | Medium     | Medium | End of M6 Week 18 if not working                                              | Ship v1 macOS+Linux only; Windows in v1.1                    |
| GitHub rate limits under multi-repo load                   | Medium     | Medium | Monitor in v0.5; if any user hits limits, profile                             | Add token rotation; longer poll intervals                   |
| git-spice JSON output changes between versions             | Medium     | Medium | Pin min `gs` version; add adapter tests                                       | Lock to a specific gs version; document upgrade path        |
| Force-pushes from CLI race with in-app op                  | Medium     | Medium | FS watcher catches refs changes within 500ms                                  | Pause op when external mutation detected; surface to UI     |
| Lock-label race between teammates                          | Low        | Medium | Add deterministic tie-break + warning UI                                      | n/a                                                         |
| Tauri 2 issue (e.g., webview crash)                        | Low        | High   | If recurring crashes in M2/M3                                                 | Migrate to Electron — would add 3-4 weeks                   |
| Monaco DiffEditor performance on huge files                | Medium     | Low    | Files >1MB show placeholder by default                                        | Add "View on GitHub" link as fallback                       |
| Author burnout from solo 6-month build                     | Medium     | High   | Track sustainable hours; aim for 4-day delivery weeks                         | Slip schedule by Δ; this is fine                            |
| Apple Developer cert / notarize delays                     | Low        | Medium | Apply for cert in M0 Week 0                                                   | Ship unsigned macOS preview if needed                       |

### Rescope decision protocol

Each milestone has a clear exit criterion. If a milestone runs >1.5x its
budgeted time, **stop and rescope**:

1. Write a short note: what's blocked, why, what was tried.
2. Pick one of: (a) cut scope from the milestone, (b) defer to a later
   milestone, (c) defer to v1.5, (d) accept the slip.
3. Update this document with the new plan.
4. Continue.

Do **not** keep grinding past 1.5x — that's where solo projects die.

---

## 11. Dependency graph (informal)

```
M0 (foundation)
  ├─→ M1 (read-only stack view)
  │     ├─→ M2 (diff viewer)
  │     │     └─→ M4 (reviews & comments)
  │     │           └─────────────────────┐
  │     └─→ M3 (merge driver) ────────────┤
  │                                        ├─→ M6 (release)
  └─→ M5 (git-spice GUI + restack) ───────┘
        (M5 builds on M0's 3-way merge editor proof)
```

M2 and M3 are largely independent — could be parallelized if you had
a collaborator. Solo, serial as written.

M5 (restack-with-conflicts) depends on M0's spike result; it's the
single biggest schedule risk if M0 went badly.

---

## 12. Decision log (fill in as we go)

Append-only. Each entry: date, decision, rationale, who/when revisits.

| Date       | Decision                                                          | Rationale                                                          | Revisit |
|------------|-------------------------------------------------------------------|--------------------------------------------------------------------|---------|
| 2026-05-25 | Project name = `stackd`                                            | "-d" suffix implies daemon, short and memorable                    | n/a     |
| 2026-05-25 | Tauri 2 over Electron                                              | Smaller bundle, Rust backend reuse                                 | M3      |
| 2026-05-25 | React 19 + Vite + shadcn/ui                                        | Compiler eliminates memo boilerplate; shadcn = ownership of UI code | n/a     |
| 2026-05-25 | JSON-RPC over Unix socket (jsonrpsee)                              | Bidirectional + simpler than gRPC + plays nice with TS/Rust        | n/a     |
| 2026-05-25 | Auth via `gh auth token` (no native OAuth in v1)                   | Removes OAuth flow + storage; assumes `gh` installed               | v1.5    |
| 2026-05-25 | Full v1 in one ~6mo shipping window (no v0.5 intermediate release) | User commitment is full-time                                       | n/a     |
| 2026-05-25 | First-class 3-way merge UI in v1                                   | Restack conflicts are common in the author's workflow              | M0 Day 4 |
| (TBD M0)   | Monaco merge vs CodeMirror merge                                   | TBD per Day 3-4 spike                                              | n/a     |
| (TBD W1)   | gitoxide vs git2 for local git reads                               | TBD on first non-trivial diff use                                  | n/a     |
| (TBD W1)   | ts-rs vs specta for type generation                                | TBD on first enum-with-data type                                   | n/a     |

---

## 13. Working-hours budget

Assuming 40 hrs/wk:

| Phase            | Wks | Hrs  | % of total |
|------------------|-----|------|------------|
| M0 Foundation    | 1   | 40   | 5%         |
| M1 Stack view    | 3   | 120  | 15%        |
| M2 Diff viewer   | 3   | 120  | 15%        |
| M3 Merge driver  | 4   | 160  | 20%        |
| M4 Reviews       | 3   | 120  | 15%        |
| M5 git-spice GUI | 4   | 160  | 20%        |
| M6 Release       | 2   | 80   | 10%        |
| **Total**        | 20  | 800  | 100%       |

Budget 30% buffer for slippage / context switches / inevitable
unknown-unknowns → **~1040 working hours, ~6 calendar months**.

If you find yourself spending materially more time on any one
milestone, the rescope protocol in §10 applies.

---

## 14. What success looks like at v1.0

A user (you, six months from now) does this on a Monday morning:

1. Opens stackd. The repo sidebar shows three repos with one badge:
   `auth-rewrite` repo has a stack of 5 PRs, CI is green on 4 of them.
2. Clicks `auth-rewrite`. Stack tree loads in <500ms.
3. Sees PR #3 has a new review comment. Clicks it. Diff opens in the
   main pane with the new comment thread highlighted.
4. Replies inline. Press ⌘+Enter to send. Reply appears immediately.
5. Sees all 5 PRs are now approved + green. Clicks "Merge stack".
6. Confirmation dialog. Confirms. The merge panel slides up showing
   live progress.
7. Goes to make coffee. Comes back to 5 merged PRs and a now-empty
   stack tree.
8. ⌘+K → "New branch" → starts the next stack.

That's v1.0. Everything in this plan is in service of that morning.
