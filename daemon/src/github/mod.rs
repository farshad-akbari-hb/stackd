//! GitHub integration.
//!
//! Two layers:
//!   - `GhClient` trait: list open PRs for a `(owner, repo)`, with a
//!     mock implementation for tests and an `octocrab`-backed real
//!     one. Both return DESIGN.md §6's `PullRequest` shape.
//!   - `poller`: per-repo task that calls the client on an adaptive
//!     cadence and publishes `prs.updated` events.
//!
//! Auth: real client runs `gh auth token` at startup and refreshes on
//! 401, per TECH-STACK §4. Mock client ignores auth.

pub mod client;
pub mod poller;
pub mod reviews;

pub use client::{auth_token_from_gh, GhClient, MockGhClient, OctocrabGhClient};
pub use poller::PollerHandle;
pub use reviews::{MockReviewClient, OctocrabReviewClient, ReviewClient};

// Forward-looking re-exports for callers outside this crate (CLI in
// v1.1, third-party integrators). Allowed dead even when the daemon
// binary itself doesn't reach for them yet.
#[allow(unused_imports)]
pub use client::RepoCoordinate;
#[allow(unused_imports)]
pub use poller::Pulse;
