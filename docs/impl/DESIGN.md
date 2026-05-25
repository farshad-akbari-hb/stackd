# stackd — Design Document

A desktop app for git-spice stacked PRs. Visualize the stack, review each PR
in-app with a real diff viewer and inline comments, and drive merges + restacks
without dropping to the terminal.

> Working name: **stackd**. Rename freely — used only as a label in this doc.

---

## 1. Goals & non-goals

### Goals (v1)

1. **One picture of the stack.** Live tree of branches with PR #, review state,
   CI state, mergeable state, and diff stats — always current.
2. **In-app review.** Custom diff viewer (Monaco) with syntax highlighting,
   inline threaded comments, and approve/request-changes. Stack-aware diffs:
   toggle between "this PR's changes (vs parent branch)" and "cumulative
   changes (vs main)".
3. **Safe stack merging.** Port `stacked-merge.sh` as a journaled state machine
   that makes the merge/retarget/delete ordering impossible to violate. Live
   progress UI. Resumable after crash/restart.
4. **Full git-spice GUI.** Branch create / up / down / track, stack restack
   with a first-class 3-way merge UI for conflicts, branch & stack submit,
   command palette.
5. **Multi-repo.** Sidebar of repos, each with independent stack state and
   polling. Open multiple windows on multiple repos.
6. **Team coordination.** Lightweight advisory locking via GitHub labels so
   two teammates can't drive a merge on the same stack simultaneously.

### Non-goals (v1)

- **Web/hosted version.** Local-first only; the workflow mutates a local repo.
- **GitHub Enterprise on day 1.** Public github.com first; GHE comes after the
  octocrab base URL is configurable (cheap to add, but not v1 scope).
- **Other stacking tools.** Graphite, ghstack, sapling — out of scope. Plugin
  points considered but not built.
- **Browser-only viewing.** No "open stackd in browser" mode. Could be a future
  read-only HTML export.
- **CI provider parity.** GitHub Actions / external checks via GitHub's check
  API only. No native CircleCI/Buildkite/Jenkins integrations.

### Success criteria

- Replaces `stack-status.sh` and `stacked-merge.sh` entirely for the author.
- At least three teammates use it daily within 30 days of v1.
- The merge driver has *never* left a stack in a broken state across all
  team usage (the safety property is the product).

---

## 2. Tech stack summary

(Full justification: see `TECH-STACK.md`.)

- **Desktop framework:** Tauri 2
- **Frontend:** React 19 + TypeScript, built with Vite. shadcn/ui (via
  `pnpm dlx shadcn@latest`) for components, Tailwind for styling, Zustand
  for app state.
- **Diff editor:** Monaco editor (for normal diffs) + a 3-way merge component
  (decision deferred to spike — Monaco merge editor extracted from VS Code, vs
  CodeMirror-Merge)
- **Daemon language:** Rust (Tokio async)
- **GitHub client:** `octocrab` + a thin wrapper that batches REST/GraphQL +
  ETag caching
- **Local git:** `gitoxide` (`gix`) for cheap ref/diff reads; shell out to
  `git` only for operations gitoxide doesn't yet cover (`merge`, `rebase`)
- **git-spice:** shell out — no Rust binding exists
- **IPC:** JSON-RPC 2.0 over Unix domain socket (macOS/Linux) / named pipe
  (Windows). `jsonrpsee` crate, server-side; native socket on the GUI side via
  Tauri's Rust process.
- **Persistence:** SQLite (`sqlx` or `rusqlite`) for cached PR/review data,
  journal, repo registry. One DB file per daemon, not per repo.
- **Updates:** Tauri's bundled updater; signed releases via GitHub Releases.

---

## 3. Architecture

```
                         ┌─────────────────────────────────────┐
                         │           User's machine            │
                         │                                     │
   ┌─────────────────┐   │   ┌─────────────────────────────┐   │
   │ stackd GUI window │◀──┼──▶│   stackd-daemon (Rust)        │   │
   │  (Tauri/React)  │   │   │                             │   │
   └─────────────────┘   │   │  ┌────────────────────────┐ │   │
                         │   │  │  IPC server (JSON-RPC) │ │   │
   ┌─────────────────┐   │   │  ├────────────────────────┤ │   │
   │ stackd GUI window │◀──┼──▶│  │  Repo registry         │ │   │
   │  (second repo)  │   │   │  │  Stack model cache     │ │   │
   └─────────────────┘   │   │  │  Merge driver FSM      │ │   │
                         │   │  │  GH poller + ETags     │ │   │
   ┌─────────────────┐   │   │  │  FS watcher (notify-rs)│ │   │
   │  stackd CLI       │◀──┼──▶│  │  Journal (SQLite)      │ │   │
   │  (optional)     │   │   │  └─────────┬──────────────┘ │   │
   └─────────────────┘   │   │            │                │   │
                         │   │     shell out to            │   │
                         │   │   ┌────────┴────────┐       │   │
                         │   │   │ git-spice / gh  │       │   │
                         │   │   │ / git / gix     │       │   │
                         │   │   └─────────────────┘       │   │
                         │   └─────────────────────────────┘   │
                         │                                     │
                         │   ┌─────────────────────────────┐   │
                         │   │  Auto-started via launchd / │   │
                         │   │  systemd-user / Win service │   │
                         │   └─────────────────────────────┘   │
                         └─────────────────────────────────────┘
```

Three processes:

1. **`stackd-daemon`** — long-lived. Owns all state, runs polling and the merge
   driver. Survives GUI close. Single instance per OS user.
2. **`stackd`** (GUI) — Tauri app. Connects to the daemon over IPC. Multiple
   windows OK; each window scopes to one repo.
3. **`stackd-cli`** (optional, v1.0) — thin client over the same IPC. Lets you
   keep using terminal aliases: `stackd status`, `stackd merge`, `stackd restack`.

Why a daemon and not "Tauri backend as the daemon":

- Merge ops survive window close (your spec requirement).
- Multiple GUI windows share one cache and one poller (rate-limit friendly).
- Optional CLI shares the same state.
- Crash recovery is easier — restarting the daemon doesn't require the user
  to be at the keyboard.

Cost: ~2 weeks of OS-specific install plumbing. See §13.

---

## 4. Daemon design

### 4.1 Modules

- `ipc` — JSON-RPC server. Defines the wire protocol (§6). Handles
  authentication of connecting clients (uid check on the socket).
- `repos` — Repo registry. Watches `~/.config/stackd/repos.json` (the list of
  repos the user has added). Bootstraps each as a `RepoState`.
- `repo_state` — Per-repo state container. Owns the stack model cache, the
  FS watcher, and the current merge operation if any.
- `stack` — Pure model. Parses `git-spice log short --all --json`, computes
  depth, sorts bottom-up, detects "outdated" branches (parent SHA moved).
- `github` — Polling, ETag cache, GraphQL batch fetcher. Single rate-limit
  budget shared across all repos.
- `merge_driver` — The FSM (§7). Reads repo_state, mutates it, journals to
  SQLite, publishes events.
- `restack` — Drives `gs stack restack`. Captures conflicts, surfaces them
  through IPC events. Owns the `gs continue` resumption.
- `fs_watcher` — `notify-rs`. Watches `.git/refs`, `.git/HEAD`, the git-spice
  store. Debounced (200ms) coalesce.
- `journal` — SQLite tables for: merge_ops, restack_ops, audit log.
- `events` — Pub/sub bus. Every IPC client gets a filtered subscription.
- `lock` — GitHub-label-based advisory locking (§8).

### 4.2 Lifecycle

```
                  ┌──────────────┐
                  │ daemon start │  (launchd / systemd / svc)
                  └──────┬───────┘
                         │
                         ▼
         load ~/.config/stackd/config.toml
                         │
                         ▼
         load ~/.config/stackd/repos.json
                         │
                         ▼
            for each repo: spawn RepoState
                         │
                         ▼
              start IPC server (listen)
                         │
                         ▼
         on first GH-needing call: do auth check
                         │
                         ▼
                  resume any merge_op
                  in journal state ≠ DONE
                         │
                         ▼
                  steady state (poll loop)
```

### 4.3 Polling cadence

Adaptive, per repo:

| Repo state                         | Poll interval |
|------------------------------------|---------------|
| Active merge op running            | 5 s           |
| GUI window open, focused           | 15 s          |
| GUI window open, unfocused         | 60 s          |
| No GUI client, but merge op active | 30 s          |
| Idle (no GUI, no op)               | 5 min         |

Always uses ETag-conditional requests so unchanged data costs 1 rate-limit unit
per repo per poll, not N (one per PR). Single GraphQL query fetches all open
PRs for a repo:

```graphql
query StackPRs($owner: String!, $name: String!) {
  repository(owner: $owner, name: $name) {
    pullRequests(states: OPEN, first: 100) {
      nodes {
        number title url isDraft baseRefName headRefName
        mergeable reviewDecision
        commits(last: 1) {
          nodes { commit { statusCheckRollup { state } } }
        }
        files(first: 100) { totalCount }
      }
    }
  }
}
```

One query, ~1 rate-limit unit, all the data the tree needs.

### 4.4 FS watcher

Watches:
- `<repo>/.git/refs/heads/` — branch SHA changes
- `<repo>/.git/HEAD` — checkout changes
- `<repo>/.git/spice/` (or wherever `gs` stores its metadata)
- `<repo>/.git/MERGE_MSG`, `<repo>/.git/rebase-merge/` — conflict detection

On any change: invalidate the stack model, re-parse `gs log short --all
--json`, emit `stack.updated` event. Debounce 200ms to coalesce bursts during
rebases.

### 4.5 Authentication

The daemon uses **the user's existing `gh` CLI auth** — no separate OAuth flow
in v1. Concretely:

- For GitHub REST/GraphQL: `gh auth token` returns the token; daemon caches it
  in memory only.
- For git operations (push/fetch): shell git, which uses the system's git
  credential helper.
- For git-spice operations: `git-spice` also reuses `gh` auth.

This means: if `gh auth status` is fine, stackd works. No per-user OAuth
client, no callback server, no token storage on disk. v1.5 may add native
OAuth for users without `gh` installed.

---

## 5. Data model

The daemon's in-memory state, mirrored to SQLite for resume.

```rust
struct DaemonState {
    repos: HashMap<RepoId, RepoState>,
    rate_limit: RateLimitBudget,    // shared GH budget
    config: Config,
}

struct RepoState {
    id: RepoId,                     // hash of canonical path
    path: PathBuf,
    name: String,                   // "owner/repo"
    default_branch: String,         // usually "main"
    stack: Stack,                   // current snapshot
    poll_state: PollState,          // etags, last_polled, interval
    fs_watcher: FsWatcher,
    merge_op: Option<MergeOp>,      // at most one in flight
    restack_op: Option<RestackOp>,  // at most one in flight
    locks_held: Vec<LockHandle>,
}

struct Stack {
    branches: Vec<Branch>,          // bottom-up order
    root: Option<BranchName>,
}

struct Branch {
    name: String,
    parent: Option<String>,         // None means parent = main
    children: Vec<String>,
    head_sha: Oid,
    base_sha_at_track: Oid,         // SHA of parent when gs tracked it
    is_outdated: bool,              // parent moved since base_sha_at_track
    pr: Option<PullRequest>,
    diff_stats: DiffStats,          // (files, additions, deletions)
}

struct PullRequest {
    number: u32,
    title: String,
    url: String,
    state: PrState,                 // OPEN | DRAFT | MERGED | CLOSED
    base_ref: String,
    head_ref: String,
    review_decision: Option<ReviewDecision>,
    ci_state: CiState,              // SUCCESS | PENDING | FAILURE | NONE
    mergeable: MergeableState,
    review_threads: Vec<ReviewThread>,
    files: Vec<FileChange>,
    last_updated: DateTime<Utc>,
}

struct MergeOp {
    id: Uuid,
    repo: RepoId,
    started_at: DateTime<Utc>,
    strategy: MergeStrategy,        // Squash | Merge | Rebase
    flags: MergeFlags,              // auto, ignore_ci, interactive
    queue: VecDeque<BranchName>,    // remaining bottom-up
    current: Option<PerBranchOp>,   // FSM (§7)
    completed_prs: Vec<u32>,
    journaled_step: JournaledStep,  // for crash recovery
}

struct RestackOp {
    id: Uuid,
    repo: RepoId,
    target: RestackTarget,          // Branch | Stack
    state: RestackState,            // Running | ConflictsAt(branch) | Done
    conflict_files: Vec<ConflictFile>,
}
```

All these are JSON-serializable for IPC. The SQLite schema is a flat
representation of the above with FKs:

```sql
CREATE TABLE repos (id, path, name, default_branch, added_at);
CREATE TABLE merge_ops (id, repo_id, started_at, strategy, flags, journaled_step, completed_prs);
CREATE TABLE per_branch_ops (merge_op_id, branch, fsm_state, pr_number, started_at, updated_at);
CREATE TABLE restack_ops (id, repo_id, target, state, conflict_files);
CREATE TABLE audit_log (id, repo_id, kind, payload_json, at);
```

The stack/PR caches are **not** persisted — re-derived on startup from
git-spice + GitHub. The journal **is** persisted because losing it during a
merge is the failure mode we're guarding against.

---

## 6. IPC protocol

JSON-RPC 2.0 over Unix domain socket (`~/.local/share/stackd/daemon.sock`) or
named pipe (`\\.\pipe\stackd-daemon`).

Two channels:
- **Requests/responses** — standard JSON-RPC, client-initiated.
- **Events** — server pushes JSON-RPC notifications when state changes. Clients
  subscribe to topic filters.

### 6.1 Selected methods

```
# Repo registry
repos.list()                 → Repo[]
repos.add(path)              → Repo
repos.remove(repo_id)        → ()
repos.refresh(repo_id)       → ()     (forces poll)

# Stack inspection
stack.get(repo_id)           → Stack
stack.subscribe(repo_id)     → Subscription   (push events)

# PR data
pr.get(repo_id, number)      → PullRequest
pr.diff(repo_id, number, mode: "vs_parent" | "vs_main")
                             → FileDiff[]
pr.review_threads(repo_id, number) → ReviewThread[]
pr.post_comment(repo_id, number, body, path, line, side) → Comment
pr.submit_review(repo_id, number, event: "APPROVE" | "REQUEST_CHANGES" | "COMMENT", body)
                             → Review

# Merge driver
merge.start(repo_id, opts)   → MergeOp     (returns immediately; events follow)
merge.cancel(merge_op_id)    → ()          (only honored at safe boundaries)
merge.dryrun(repo_id)        → PlannedMerge

# Restack
restack.start(repo_id, target) → RestackOp
restack.conflict_files(restack_op_id) → ConflictFile[]
restack.resolve(restack_op_id, path, content) → ()
restack.continue_(restack_op_id) → ()
restack.abort(restack_op_id) → ()

# Branch ops
branch.create(repo_id, name, parent) → Branch
branch.track(repo_id, name, parent)  → Branch
branch.up(repo_id)           → Branch
branch.down(repo_id)         → Branch
branch.submit(repo_id, branch_name, opts) → SubmitResult
stack.submit(repo_id, opts)  → SubmitResult

# System
auth.status()                → AuthStatus
config.get()                 → Config
rate_limit.get()             → RateLimitBudget
```

### 6.2 Events

```
stack.updated         {repo_id, stack}
pr.updated            {repo_id, pr_number, pr}
merge.step            {merge_op_id, step, pr_number}
merge.completed       {merge_op_id, summary}
merge.failed          {merge_op_id, step, error}
restack.conflict      {restack_op_id, branch, files}
restack.completed     {restack_op_id}
auth.expired          {}
rate_limit.low        {remaining, reset_at}
```

Events drive the entire UI. The GUI never polls the daemon — it subscribes
once on connection and reacts.

---

## 7. Merge driver (FSM)

The single most safety-critical component. Mirrors `stacked-merge.sh` but
journaled.

### 7.1 States

```
                  ┌─────────────────┐
                  │  IDLE / Done    │
                  └────────┬────────┘
                           ▼ next branch from queue
                  ┌─────────────────┐
                  │  WAIT_READY     │  poll PR mergeable/CI/review
                  └────────┬────────┘
                           │ ready
                           ▼ ─────────────────── (interactive confirm here)
                  ┌─────────────────┐
                  │  MERGING        │  gh pr merge --<strategy>
                  └────────┬────────┘
                           │
        ╔══════════════════▼══════════════════╗
        ║ HAZARD WINDOW — cannot interrupt   ║
        ║                                     ║
        ▼                                     ║
   ┌─────────────────┐                        ║
   │  SYNCING        │  git-spice repo sync   ║
   └────────┬────────┘                        ║
            ▼                                 ║
   ┌─────────────────┐                        ║
   │  RETARGETING    │  for each open PR      ║
   │                 │  based on bottom:      ║
   │                 │  gh pr edit --base main║
   └────────┬────────┘                        ║
            ▼                                 ║
   ┌─────────────────┐                        ║
   │  DELETING       │  git push origin       ║
   │                 │  --delete <bottom>     ║
   └────────┬────────┘                        ║
        ╚═══▼═════════════════════════════════╝
                  ┌─────────────────┐
                  │  RESTACKING     │  gs stack restack
                  └────────┬────────┘
                           ▼
                  ┌─────────────────┐
                  │  SUBMITTING     │  gs stack submit
                  └────────┬────────┘
                           ▼
                  ┌─────────────────┐
                  │  PR_DONE        │  → loop to WAIT_READY for next
                  └─────────────────┘
```

### 7.2 Critical invariants

- **Merge cannot be cancelled between `MERGING` and `DELETING`.** The Cancel
  button is honored at `WAIT_READY`, after `DELETING` (between PRs), and
  after `SUBMITTING`. Anywhere in the hazard window, Cancel queues "stop
  after current PR" and continues to safe boundary.
- **Every state transition is journaled to SQLite *before* it executes.** So
  if the daemon crashes during `RETARGETING`, on restart we know we just
  merged and have *not yet finished retargeting*, and resume there.
- **`MERGED → SYNCED → RETARGETED → DELETED` is the immutable order.** The
  type system enforces this: each transition takes a token of the previous
  state.
- **`gh pr merge` is never called with `--delete-branch`.** The flag is
  literally not in the command. (Lint test enforces it.)

### 7.3 Failure handling

| Step           | Failure mode               | Behavior                                                  |
|----------------|-----------------------------|-----------------------------------------------------------|
| WAIT_READY     | CI red                     | Bail with diagnostic, leave stack intact                  |
| WAIT_READY     | review CHANGES_REQUESTED   | Bail unless `auto=true`                                   |
| WAIT_READY     | conflicts (CONFLICTING)    | Bail; suggest restack                                     |
| WAIT_READY     | timeout (30 min default)   | Bail with "still waiting on X"                            |
| MERGING        | gh fails                   | Bail; PR is still open, no damage                         |
| SYNCING        | gs repo sync fails         | Retry 3× w/ backoff. If still failing, halt — alert user, do NOT continue (we'd have a merged PR with un-retargeted dependents) |
| RETARGETING    | gh pr edit fails           | Retry 3× per PR. If any fail, halt — every dependent must be retargeted before we delete |
| DELETING       | push --delete fails        | Tolerate "already gone"; otherwise log and continue       |
| RESTACKING     | conflicts                  | Transition to a `RestackOp` (§9), pause merge until done  |
| SUBMITTING     | gs submit fails            | Retry once; if still failing, halt with diagnostic        |

### 7.4 Resume protocol

On daemon start:
```
SELECT * FROM merge_ops WHERE journaled_step != 'DONE' AND repo_id IN (existing_repos);
```
For each:
- If `journaled_step ∈ {WAIT_READY, IDLE, PR_DONE}` — resume cleanly.
- If `journaled_step ∈ {MERGING, SYNCING, RETARGETING}` — **inspect GitHub
  state first.** Was the PR actually merged? Are dependents already
  retargeted? Reconcile from GitHub truth, then resume at the right step.
- If `journaled_step = DELETING` — try the delete (idempotent).
- Emit `merge.step` event so the UI catches up.

This makes the merge driver resilient to crashes, force-quit, OS reboots,
and "I closed the laptop while it was running."

---

## 8. Team coordination — advisory locking

Two teammates running the merge driver on the same stack simultaneously is
catastrophic. We need a coordination mechanism *without* a shared backend.

### Mechanism

When `merge.start` is invoked, the daemon:

1. Reads the bottom PR.
2. Tries to apply a label of the form `stackd-merging:{username}` to it.
3. **Before** applying, checks: any other label matching `stackd-merging:*`
   currently on this PR? If yes, refuse to start. Show the holder.
4. On `merge.completed` or `merge.failed`: remove the label.
5. On graceful daemon shutdown: remove the label.
6. Stale-lock recovery: if the label has been there >2h with no `stackd-merging`
   activity (verified by polling the PR), the next user can request to break
   it. Confirmation dialog: "X started this at T; force-take?"

### Why this works

- GitHub's label add/remove is atomic from the API caller's perspective.
- No shared backend, no SaaS, no Redis.
- The lock travels with the PR — if the bottom PR changes (because the
  previous bottom merged), the lock moves to the new bottom on each iteration.
- Discoverable: anyone looking at the PR sees the lock label.

### Limitations

- Race window between "read existing labels" and "add my label" is ~1
  network roundtrip. Two teammates clicking simultaneously could both
  succeed at adding their label. Mitigation: after adding, re-query the
  labels; if you see another `stackd-merging:*`, treat *your* lock as the
  loser if their username sorts before yours. Tie-break deterministically.
- Users who use `gs` from the CLI bypass this. We can't prevent that.
  Documented behavior: "Don't drive merges from the CLI while stackd is
  running an op."

---

## 9. Restack with conflicts — the 3-way merge UI

The hardest UI to get right. Flow:

```
User clicks "Restack" or "Stack restack"
        │
        ▼
daemon spawns `gs stack restack` as a child process
        │
        ▼
captures stderr/stdout — looks for "CONFLICT" markers
        │
        ▼
when conflict detected:
        ─ git ls-files -u → list of stage 1/2/3 entries
        ─ for each conflicted path:
              git show :1:path  → BASE   (common ancestor)
              git show :2:path  → OURS   (current branch tip)
              git show :3:path  → THEIRS (incoming)
              read working-tree file → conflict markers (initial state)
        ─ emit `restack.conflict` event with file list
        │
        ▼
GUI renders 3-way merge editor for each file (tabs)
        │
        ▼
user resolves; for each file:
        ipc: restack.resolve(path, resolved_content)
        daemon: write file, git add path
        │
        ▼
when all files resolved:
        ipc: restack.continue_()
        daemon: spawn `gs continue` (or `git rebase --continue`)
        ─ may produce further conflicts → loop
        │
        ▼
when restack process exits 0:
        emit `restack.completed`
```

### 3-way editor requirements

- Three panes (BASE / OURS / THEIRS) + a resolved pane (editable).
- Per-conflict accept controls: ← OURS / → THEIRS / both / edit.
- Highlight only the conflicting regions; show context.
- Syntax highlighting per language.
- "Go to next conflict in file" / "Next file" navigation.
- Preserve cursor position when saving partial progress.

### Library decision

**Decided in spike week.** Two candidates:

| Candidate                          | Pros                                                | Cons                                              |
|------------------------------------|-----------------------------------------------------|---------------------------------------------------|
| Monaco merge editor (from VS Code) | Pixel-perfect UX; users know it                     | Hard to extract standalone; depends on internal APIs |
| CodeMirror Merge (cm6)             | Standalone, embeddable, BSD licensed                | Less polished; lacks some UX (e.g. "current change" gutter) |

Default plan: try Monaco merge first; fall back to CodeMirror if integration
exceeds ~5 days.

---

## 10. GUI design

### 10.1 Layout

```
┌────────────────────────────────────────────────────────────────────┐
│ stackd  ▾ repo-selector              [⟳ Refresh]    [⚙]   [👤]       │
├──────────┬─────────────────────────────────────────────────────────┤
│ Repos    │  Stack view (this repo)                                 │
│ ──────── │  main                                                   │
│ • foo    │  └─ feat/auth-rewrite          PR #821  ✓ ✓ MERGEABLE   │
│   bar    │     └─ feat/auth-session       PR #822  ⋯ ✓ MERGEABLE   │
│   baz    │        └─ feat/auth-tests      PR #823  — ⋯ —           │
│          │                                                         │
│          │  [Selected: feat/auth-session PR #822]                  │
│          │  ───────────────────────────────────────────────────────│
│          │  Tabs:  Overview | Files | Conversation | Checks        │
│          │  ───────────────────────────────────────────────────────│
│          │  Diff mode: ● this PR (vs parent)  ○ cumulative         │
│          │  ┌────────────────────────────────────────────────────┐ │
│          │  │  Monaco diff with file tree                        │ │
│          │  │  Inline comment threads anchored to lines          │ │
│          │  └────────────────────────────────────────────────────┘ │
├──────────┴─────────────────────────────────────────────────────────┤
│ ⏵ Merge stack    ⏵ Restack stack    ⏵ Submit stack    ⌘K           │
└────────────────────────────────────────────────────────────────────┘
```

### 10.2 Panels & their states

- **Repo sidebar** — list of registered repos with a status badge per repo
  (any failing CI? any in-flight op?). Click to switch.
- **Stack view** — tree of branches. Each row: branch name, PR badge, review
  badge, CI badge, mergeable badge, file count. The current `HEAD` branch is
  highlighted. Outdated branches (parent SHA moved) marked with a ↻ icon.
- **Detail pane** — for the selected branch/PR. Tabs:
  - *Overview* — PR title, description, base/head, linked issues, labels.
  - *Files* — diff viewer with file tree.
  - *Conversation* — review threads + general comments, chronological,
    Slack-like reply UI.
  - *Checks* — CI runs, rerun button, link to provider.
- **Action bar** — global ops: Merge stack, Restack, Submit, command palette.

### 10.3 Merge progress panel

Slides up from the bottom when a merge op is running:

```
┌────────────────────────────────────────────────────────────────────┐
│ Merging stack (3 of 5 PRs)  ────────────────────────────── [Cancel]│
│                                                                    │
│ ✓ PR #821 feat/auth-rewrite      merged · 14:21                    │
│ ✓ PR #822 feat/auth-session      merged · 14:23                    │
│ ⋯ PR #823 feat/auth-tests        retargeting dependents…           │
│ · PR #824 feat/auth-cleanup      queued                            │
│ · PR #825 feat/auth-docs         queued                            │
└────────────────────────────────────────────────────────────────────┘
```

`Cancel` is enabled or greyed depending on whether we're in the hazard
window. Tooltip explains.

### 10.4 Command palette

`⌘K` opens a fuzzy-search palette over:
- All branches in the stack (jump to)
- Common ops (Merge, Restack, Submit, New branch, Track branch, Up, Down)
- All registered repos (switch)
- Open GitHub PR in browser (per branch)
- Settings

This is the power-user surface. v0.5 priority.

### 10.5 Empty / error / loading states

- No repos added → onboarding (Add a repo).
- `gh auth status` failed → banner with "Sign in via `gh auth login`".
- Daemon not running → banner with "Start stackd-daemon" button + diagnostic.
- Rate limit exhausted → banner with reset countdown.
- Repo path moved/deleted → repo row greyed with "Locate…" button.

---

## 11. Multi-repo behavior

- One **daemon**, N **repos** registered.
- One **GUI window** is scoped to one repo at a time, but the sidebar lists
  all repos with badges so the user sees activity across them.
- Multiple GUI windows OK — each connects to the daemon independently and
  picks its own repo. Window state (which repo, which branch) persisted per
  window in `~/.config/stackd/windows.json`.
- A repo is "added" by browsing to its filesystem path. Daemon verifies it's
  a git-spice-tracked repo (`gs log short --all --json` succeeds) before
  accepting.

Per-repo state isolation: a merge op in repo A is independent of a merge op
in repo B. The daemon can run both concurrently. The poller's rate-limit
budget is global (one budget across all repos) since GitHub rate limits per
token, not per repo.

---

## 12. Critical invariants (the safety properties)

These are the bugs we *must not* ship. Each gets a regression test.

| ID    | Invariant                                                                          | Test                                        |
|-------|------------------------------------------------------------------------------------|---------------------------------------------|
| INV-1 | `gh pr merge` is never invoked with `--delete-branch`                              | `grep` on merge driver code; lint           |
| INV-2 | A merged PR's dependents are retargeted to `main` before its branch is deleted     | Integration test with mock GH               |
| INV-3 | A crashed merge op resumes at the journaled step, not from scratch                 | Kill daemon mid-op, restart, assert state   |
| INV-4 | Only one stackd process holds the merge lock label at a time                         | Multi-client test against real GH           |
| INV-5 | A restack with conflicts pauses the merge driver until conflicts are resolved      | Conflict scenario test                      |
| INV-6 | The merge driver bails (does not proceed) on CI failure / changes requested        | Mock PR state test                          |
| INV-7 | After `gs repo sync`, `gs stack restack` runs before `gs stack submit`             | Integration test                            |
| INV-8 | Local FS changes (force-push from CLI) invalidate the stack cache within 500ms     | Notify test                                 |

INV-1 and INV-2 are the ones that, if violated, irreversibly corrupt
GitHub state. Everything else is recoverable.

---

## 13. Install, update, uninstall

### macOS

- Distribute a signed .dmg containing `stackd.app` + `stackd-daemon` + a
  `LaunchAgents/com.github.farshadakbarin.stackd-daemon.plist`.
- On first launch, the GUI offers "Start stackd-daemon at login" — clicking it
  copies the plist to `~/Library/LaunchAgents/` and `launchctl load`s it.
- Auto-update via Tauri updater. Update flow: download → kill daemon →
  swap binaries → restart daemon → reopen GUI.
- Uninstall script: `launchctl unload`, remove plist, remove app, remove
  `~/.config/stackd/` (with confirm).

### Linux

- AppImage / .deb / Flatpak. Daemon installed as a systemd user unit
  (`~/.config/systemd/user/stackd-daemon.service`). Enable with `systemctl
  --user enable --now stackd-daemon`.

### Windows

- MSIX installer. Daemon runs as a per-user Windows Service or scheduled
  task on logon (services need admin; logon-task does not — preferred).
- Named pipe at `\\.\pipe\stackd-daemon-{username}`.

### Signing

- macOS: Apple Developer ID, notarized.
- Windows: Authenticode (EV cert preferred to avoid SmartScreen warning).
- Linux: not signed; checksums published.

---

## 14. Telemetry & logging

- **No analytics in v1.** Period.
- **Local diagnostic logs** at `~/.local/share/stackd/logs/` with daily
  rotation, capped at 100 MB total. Default level INFO; user can bump to
  DEBUG from settings.
- **"Report an issue" button** captures the last 24h of logs (sanitized — no
  tokens) and opens a pre-filled GitHub issue against the stackd repo.
- **Audit log** (separate from diagnostic logs) records every state-mutating
  op (merge step, retarget, delete, restack) so users can reconstruct what
  happened after an incident.

---

## 15. Risks & open questions

### Risks

| Risk                                                       | Likelihood | Impact | Mitigation                                                                  |
|------------------------------------------------------------|------------|--------|-----------------------------------------------------------------------------|
| 3-way merge UI is harder than expected                     | High       | High   | Spike week 1; fall back to CM-Merge if Monaco merge editor is intractable   |
| Daemon install UX (esp Windows) eats schedule              | Medium     | Medium | Time-box to 2 weeks; defer Windows-quality install to v1.1 if needed        |
| GitHub rate limits become a problem with multiple repos    | Medium     | Medium | GraphQL batch + ETags should keep us well under. Monitor in v0.5            |
| git-spice JSON output changes between versions             | Medium     | Medium | Pin a min `gs` version; integration test against several versions           |
| Force-pushes from CLI race with in-app op                  | Medium     | Medium | FS watcher catches refs changes within 500ms; pause op if state changed     |
| Lock label race between teammates                          | Low        | Medium | Deterministic tie-break + UI surfaces "lock contested" warning              |
| Tauri 2 issue we don't foresee                             | Low        | High   | v1 cuts over to Electron if needed; minimal lock-in                         |

### Open questions

1. **Should "Submit stack" auto-create draft PRs for un-PR'd branches?** Today
   `gs stack submit` does. Probably mirror that, but with a confirmation.
2. **Should the diff viewer support comment suggestions** (GitHub's "suggested
   change" feature)? Yes for v1 if Monaco supports applying patches inline;
   else v1.5.
3. **Should we support `gs branch fold` / `gs branch split`** in v1? They're
   useful but rare. Probably v1.5 — palette command, no dedicated UI.
4. **Should there be a "queue this merge for after CI" mode?** Like Mergify
   on local steroids. Probably v2 — interesting but out of scope.
5. **Should the GUI work without the daemon at all?** I.e., embedded
   in-process mode for users who don't want a background service? Decision:
   no in v1. Keep the architecture clean.

---

## 16. Milestones

(Detailed dependencies live in the project tracker; this is the shape.)

### Week 0 — Foundation
See `IMPLEMENTATION-PLAN.md` §2 (M0). Repo scaffolding, daemon IPC proof,
3-way merge editor proof, end-to-end Hello-Merge demo. Decision gate
before committing to M1+.

### M1 — Read-only stack view (3 weeks)
- Daemon skeleton: IPC server, Tauri shell, basic repo registry.
- Stack model from `gs log short --all --json`.
- GitHub poller (GraphQL batch, ETags).
- FS watcher.
- Stack tree UI; multi-repo sidebar.
- Click-through to GitHub.
- **Shippable as v0.1 to teammates.** Replaces `stack-status.sh`.

### M2 — In-app diff viewer (3 weeks)
- Monaco editor integrated.
- File tree per PR.
- "This PR" (vs parent) and "Cumulative" (vs main) modes.
- Syntax highlighting; read-only.
- **No comments yet** — those land in M4.

### M3 — Merge driver (4 weeks)
- FSM, journal (SQLite), resume.
- Lock label coordination.
- Merge progress panel.
- Cancel at safe boundaries.
- Integration tests against a fixture repo + mocked GitHub.
- **Shippable as v0.5.** This + M1 + M2 already beats your bash workflow.

### M4 — Inline comments + reviews (3 weeks)
- Review threads from GitHub.
- Inline comment widgets on Monaco.
- Approve / request changes / general comment.
- Suggested-change application (if feasible).

### M5 — Full git-spice GUI (4 weeks)
- Branch create / up / down / track via UI.
- Restack op with 3-way conflict UI (the meaty bit).
- Submit (branch + stack) via UI.
- Command palette.

### M6 — Polish & release (2 weeks)
- Code signing on macOS + Windows.
- Auto-update wiring.
- Install flows for the three OSes.
- Onboarding screen, settings UI.
- v1.0 release.

**Total:** ~19 working weeks (~4.5 months heads-down). Add 30% buffer →
**~6 months calendar** including reviews/feedback cycles.

---

## 17. What we explicitly defer to v1.5+

- GitHub Enterprise support (configurable base URL — easy add)
- Native OAuth (today: reuse `gh` auth)
- `gs branch fold` / `gs branch split` UI
- Merge queue / "merge when ready"
- Linked Linear / Jira issues panel (would be a nice add)
- Comment suggestions auto-apply if not in Monaco out-of-box
- Sapling / Graphite / ghstack adapters
- Read-only HTML export ("share this stack view")
- Mobile companion (probably never; just noting)

---

## 18. Glossary

- **Stack** — a chain of dependent branches each tracked by git-spice, where
  each branch's base is the branch immediately below it; the bottom branch's
  base is `main` (or the repo default).
- **Bottom-up order** — the order in which branches must be merged (deepest
  parent first).
- **Restack** — rebase every branch in the stack onto the new SHA of its
  parent. Needed after main (or any parent) moves.
- **Retarget** — change a PR's `base` ref on GitHub. Required when a PR's
  parent branch is merged or renamed.
- **Hazard window** — the merge-driver states between MERGED and DELETED
  during which a cancellation or crash could corrupt GitHub state if not
  recovered correctly.
