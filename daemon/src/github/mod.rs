//! GitHub integration.
//!
//! Two layers:
//!   - `GhClient` trait: list open PRs for a `(owner, repo)`, with a
//!     mock implementation for tests and an `octocrab`-backed real
//!     one. Both return DESIGN.md §6's `PullRequest` shape.
//!   - `poller`: per-repo task that calls the client on an adaptive
//!     cadence and publishes `prs.updated` events.
//!
//! Auth: real client prefers the `STACKD_GITHUB_TOKEN` env var (so
//! the daemon's API quota stays isolated from interactive `gh` use),
//! falling back to `gh auth token`. Mock client ignores auth.

pub mod client;
pub mod poller;
pub mod rate_limit_poller;
pub mod reviews;

pub use client::{auth_token, GhClient, MockGhClient, OctocrabGhClient};
pub use poller::PollerHandle;
pub use rate_limit_poller::spawn_rate_limit_poller;
pub use reviews::{MockReviewClient, OctocrabReviewClient, ReviewClient};

// Forward-looking re-exports for callers outside this crate (CLI in
// v1.1, third-party integrators). Allowed dead even when the daemon
// binary itself doesn't reach for them yet. TokenSource is consumed
// internally only via the `(token, source)` tuple from auth_token,
// so callers don't need the type name in scope — but we re-export
// for the v1.1 CLI which will want to render the source label.
#[allow(unused_imports)]
pub use client::{RepoCoordinate, TokenSource};
#[allow(unused_imports)]
pub use poller::Pulse;
