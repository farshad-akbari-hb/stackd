# v1.0 — stackd

The full IMPLEMENTATION-PLAN.md has been worked through. M0 → M6
all have results docs ([M0](M0-RESULTS.md), [M1](M1-RESULTS.md),
[M2](M2-RESULTS.md), [M3](M3-RESULTS.md), [M4](M4-RESULTS.md),
[M5](M5-RESULTS.md), [M6](M6-RESULTS.md)).

## Commits

```
M6: CI workflows, docs, onboarding, v1.0 ship
M5: gs branch ops + command palette + restack.start (v0.9)
M4: reviews & comments (v0.7) — conversation tab + submit review
M3: merge driver — FSM, journal, lock, recovery (v0.5)
M2: in-app diff viewer (v0.2)
M1 W3: UI polish, dark mode, settings dialog — ships v0.1
M1 W2: GitHub poller + PR data on stack
M1 W1: multi-repo registry + ts-rs codegen + log file rotation
M0 Day 6: M0-RESULTS.md + README.md — gate decision: PROCEED to M1
M0 Day 5: stubbed single-PR merge happy-path orchestrator
M0 Day 4: real gs restack conflict end-to-end
M0 Day 3: 3-way merge spike → CodeMirror (Monaco merge punted)
M0 Day 2: git-spice adapter + FS watcher + raw stack tree UI
M0 Day 1: IPC plumbing (daemon ↔ Tauri shell ↔ React)
M0 Day 0: scaffolding
init
```

15 commits across 14 stacked branches.

## Numbers at v1.0

- **Tests**: 51 passing (was 1 at start).
- **IPC methods**: 24.
- **Tauri commands**: 23.
- **Rust LOC**: ~5,200 across daemon + shared crates (excluding
  generated TypeScript).
- **TypeScript LOC**: ~2,400 across components + hooks + IPC.
- **Generated TS files**: 11 (Branch, Stack, RepoSummary, RepoList,
  PullRequest, PrState, CiState, MergeableState, FileDiff,
  FileStatus, DiffMode, ReviewThread, ReviewComment, ReviewEvent).
- **Decisions logged**: D1–D33.

## What v1.0 actually does

End-to-end functionality the user can drive today:

1. Add any git-spice-tracked repo to the registry. Persisted across
   restarts.
2. See the stack tree update within 1s of any `gs branch *`.
3. See PR data alongside each branch (mocked by default; real via
   `gh auth token`).
4. Click any branch to open its diff in Monaco (vs-parent /
   cumulative toggle).
5. Browse review threads + post comments + submit reviews from
   inside the app.
6. Resolve a real `gs branch restack` conflict end-to-end via
   CodeMirror MergeView — read stages, save resolution, continue.
7. Run a stack merge through the FSM-driven driver with full
   journaling (mock mode default; real mode wired but opt-in).
8. ⌘K command palette: jump-to-branch + new-branch + submit +
   restack.

## What's deferred to v1.1+

(All explicitly logged in DECISIONS.md and individual M*-RESULTS
files.)

- Windows installer + Authenticode signing
- macOS notarization (workflow ready; needs Apple Developer
  secrets — gated behind `if: false`)
- Tauri auto-updater (needs releases.stackd.dev infra)
- Real GraphQL review-threads client (mock is structurally identical)
- Inline Monaco comment widgets (Conversation tab is functionally
  equivalent)
- ETag-aware GitHub polling (REST budget is well within limits)
- Reply + resolve thread UI
- Restack-ops journal (parallel to merge-ops journal — currently
  recovery for restack relies on the FS watcher re-reading state)
- In-app `restack abort` button
- Homebrew cask / Scoop / Flathub publishing
- Telemetry (explicitly never in v1; reconsider in v2)

## How to ship v1.0 from here

User-action items, in order:

1. Create the `farshadakbarin/stackd` GitHub repo (skipped during
   M0 per user's choice).
2. `git push --all` to populate it.
3. Apply for Apple Developer ID (~$99/year).
4. Add the 7 release secrets to the repo (listed in M6-RESULTS).
5. Flip `if: false` to `if: ${{ vars.NOTARIZE_ENABLED == 'true' }}`
   in `.github/workflows/release.yml`.
6. `git tag v1.0.0 && git push --tags`.

Five steps, four of them outside this codebase. Step 6 produces
the signed + notarized .dmg.
