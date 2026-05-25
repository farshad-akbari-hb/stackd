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
    /// PR body / description (Markdown). Present when the GitHub API
    /// returns it; null for PRs without a body or when the poller
    /// is using the mock client. `#[serde(default)]` so older Stack
    /// snapshots without the field deserialize cleanly.
    #[serde(default)]
    pub body: Option<String>,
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
