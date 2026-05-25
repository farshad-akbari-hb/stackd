//! Pull-request types. Mirror DESIGN.md §6's `PullRequest` but with
//! the dense fields (`review_threads`, `files`) deliberately omitted
//! until M4 — the M1 poller only fetches PR-level state.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, TS)]
#[ts(export, export_to = "gui/src/ipc/generated/PullRequest.ts")]
pub struct PullRequest {
    pub number: u32,
    pub title: String,
    pub url: String,
    pub state: PrState,
    pub base_ref: String,
    pub head_ref: String,
    /// "APPROVED" | "CHANGES_REQUESTED" | "REVIEW_REQUIRED" | null
    pub review_decision: Option<String>,
    pub ci_state: CiState,
    pub mergeable: MergeableState,
    /// ISO-8601 timestamp string. We carry as string to avoid pulling
    /// chrono into shared; UI parses with date-fns.
    pub last_updated: String,
    /// GitHub owner (org or user). Populated by the poller from the
    /// active repo's RepoCoordinate so the GUI knows where to send
    /// write operations (reviews, comments). Empty string only for
    /// pre-Phase-B snapshots / mock fixtures that haven't been
    /// updated — guard with `if (pr.owner)` on the consumer side.
    #[serde(default)]
    pub owner: String,
    /// GitHub repo name. Companion to `owner`. Same defaulting rules.
    #[serde(default)]
    pub repo: String,
    /// PR body / description (Markdown). Present when the GitHub API
    /// returns it; null for PRs without a body or when the poller
    /// is using the mock client. `#[serde(default)]` so older Stack
    /// snapshots without the field deserialize cleanly.
    #[serde(default)]
    pub body: Option<String>,
    /// Per-check counts (pass / fail / pending). Populated by the
    /// GitHub poller via `GET /repos/{o}/{r}/commits/{sha}/check-runs`
    /// for each PR's head SHA. Zeros when there's no CI configured
    /// or the API call fails — degrades gracefully so the UI just
    /// hides the badges.
    #[serde(default)]
    pub checks: ChecksCounts,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq, TS)]
#[ts(export, export_to = "gui/src/ipc/generated/ChecksCounts.ts")]
pub struct ChecksCounts {
    pub pass: u32,
    pub fail: u32,
    pub pending: u32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, TS)]
#[ts(export, export_to = "gui/src/ipc/generated/PrState.ts")]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PrState {
    Open,
    Draft,
    Merged,
    Closed,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, TS)]
#[ts(export, export_to = "gui/src/ipc/generated/CiState.ts")]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CiState {
    Success,
    Pending,
    Failure,
    None,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, TS)]
#[ts(export, export_to = "gui/src/ipc/generated/MergeableState.ts")]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MergeableState {
    Mergeable,
    Conflicting,
    Unknown,
}
