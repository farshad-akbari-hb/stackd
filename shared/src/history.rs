//! Merge history types exposed over IPC and consumed by the GUI's
//! HistoryView. Mirrors the daemon's `journal::MergeHistoryRow` /
//! `MergedPrSummary` so the wire shape lines up 1:1.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// One merge-stack invocation, with the PRs that landed inside it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, TS)]
#[ts(export, export_to = "gui/src/ipc/generated/MergeHistoryEntry.ts")]
pub struct MergeHistoryEntry {
    /// UUID of the merge op (`merge_ops.id` in the journal).
    pub id: String,
    /// Stable repository id (`repos::id_for_path`).
    pub repo_id: String,
    /// Absolute path the merge ran against. Kept for cases where the
    /// repo has since been removed from the registry but old history
    /// still shows up.
    pub repo_path: String,
    /// Trunk branch that was merged into (e.g. `main`).
    pub trunk: String,
    /// `"squash"` / `"merge"` / `"rebase"`.
    pub strategy: String,
    /// RFC 3339 timestamp the op started.
    pub started_at: String,
    /// RFC 3339 timestamp the op reached a terminal state; None only
    /// for legacy rows that pre-date the v2 migration backfill.
    pub finished_at: Option<String>,
    /// Terminal state: `"done"` | `"failed"` | `"cancelled"`.
    pub state: String,
    /// Error message captured when `state = "failed"`.
    pub last_error: Option<String>,
    /// PRs from this op that reached the `Done` FSM state. Ordered by
    /// merge sequence (bottom-up).
    pub prs: Vec<MergedPrEntry>,
}

/// A single PR that completed inside a merge op.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, TS)]
#[ts(export, export_to = "gui/src/ipc/generated/MergedPrEntry.ts")]
pub struct MergedPrEntry {
    /// 1-based position in the stack; matches `per_branch_ops.seq`.
    pub seq: i32,
    pub branch: String,
    /// None only for legacy rows where the GitHub poller hadn't
    /// resolved a PR number at merge time.
    pub pr_number: Option<u32>,
    pub finished_at: Option<String>,
}
