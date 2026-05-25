//! GitHub API rate-limit shapes shared between the daemon's rate-
//! limit poller and the GUI's RateLimitChip.
//!
//! Mirrors the response shape of `GET /rate_limit` (which is itself
//! exempt from rate limits — see GitHub REST docs). We surface every
//! bucket the API reports rather than just `core` + `graphql` so the
//! GUI can render a complete tooltip without the daemon picking
//! winners.
//!
//! `reset_at_unix` is seconds-since-epoch UTC, matching GitHub's
//! `x-ratelimit-reset` header. The GUI converts to a relative
//! "resets in 12m" label client-side so it stays accurate while the
//! window is idle.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, TS)]
#[ts(export, export_to = "gui/src/ipc/generated/RateLimitSnapshot.ts")]
pub struct RateLimitSnapshot {
    /// GitHub's bucket name — `core`, `graphql`, `search`,
    /// `code_search`, etc. We forward everything the API returns
    /// rather than allow-listing, so new buckets surface
    /// automatically without a code change.
    pub resource: String,
    pub limit: u32,
    pub used: u32,
    pub remaining: u32,
    /// Seconds since the Unix epoch, UTC. The GUI derives the
    /// "resets in" label from this so the time stays current while
    /// the window is idle (subtracting from `Date.now()`).
    pub reset_at_unix: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, TS)]
#[ts(export, export_to = "gui/src/ipc/generated/RateLimitReport.ts")]
pub struct RateLimitReport {
    /// One entry per bucket reported by GitHub. Order is not
    /// guaranteed; the GUI sorts as needed for display.
    pub snapshots: Vec<RateLimitSnapshot>,
    /// When the daemon fetched this report. Seconds since epoch UTC.
    /// Lets the GUI show "fetched 8s ago" so a stale daemon poll is
    /// visible rather than silently misleading.
    pub fetched_at_unix: u64,
}
