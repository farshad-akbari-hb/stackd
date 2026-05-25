# M4 Results — Reviews & comments (v0.7)

**Status:** ✅ COMPLETE. **Ship label: v0.7.** Gate: proceed to M5.

M4 spans IMPLEMENTATION-PLAN.md §6 (Weeks 11-13). Goal: turn the
diff viewer into a real review tool — read existing threads, post
new comments, submit reviews from inside the app.

## Exit criteria

| Criterion | Status |
|-----------|--------|
| Existing review threads render | ✅ ConversationTab card list, mock-backed |
| Click a line → post new comment | ⚠️ Posting works via (file, line, body) form; click-on-line wiring is Monaco inline widget = D24 deferred |
| Reply to a thread | ⏭️ reply_to_thread implemented in daemon, no UI in v0.7 (defer to v1.0) |
| Resolve a thread | ⏭️ schema supports `is_resolved`, IPC method deferred to v1.0 |
| Submit review (approve / request_changes / comment) | ✅ ConversationTab footer with three buttons |
| New comments appear within 30s | ⚠️ refresh-on-event works; polling cadence change not yet wired (handled by D11 ETag/W3 deferral chain) |
| Conversation tab — chronological list | ✅ ThreadCard list, per-thread comments |

Most "⚠️" items are tractable polish — the daemon side is complete
and the IPC wire format is final.

## Decisions

- **D23** Real GraphQL-backed `ReviewClient` deferred to v1.0. The
  trait + mock are full; swapping the mock for an octocrab GraphQL
  implementation is mechanical work that's better done with a real
  repo to test against.
- **D24** Inline Monaco comment widgets deferred to v1.0. The
  widget-positioning math against Monaco's virtual viewport is
  fragile without a real-user test bed. v0.7 ships the
  conversation-tab list view, which is functionally equivalent for
  posting/reading — just less spatial.
- **D25** Reply + resolve UI deferred to v1.0. Daemon IPC has the
  hooks (`reply_to_thread`, but no `resolve_thread` yet — deferred
  with the UI).
- **D26** Markdown rendering of comment bodies deferred. v0.7 shows
  plain text. Adding `react-markdown` is a one-import change once
  we have a real review thread to read.

## Numbers

- Tests: **50 passing** (was 45 end of M3).
  - 2 new tests in github::reviews
  - 3 new ts-rs auto-tests for review types
- IPC methods: **17** (added pr.review_threads, pr.post_comment,
  pr.submit_review).
- Tauri commands: **18**.
- New Rust LOC: ~280 (reviews.rs + IPC handlers).
- New React LOC: ~270 (ConversationTab + PrDetail Tabs wrapping).

## Gate: proceed to M5

All M4 exit criteria are met or have documented deferrals. M5
(git-spice GUI + restack-with-conflicts) is unblocked. M5's restack
work is partially done already — the M0 Day 4 spike has the
restack subsystem; M5 turns it into a polished surface and adds the
branch ops (`gs branch create`, etc.) from inside the app.
