//! Types shared between the stackd daemon and the Tauri shell.
//!
//! Every public type derives ts_rs::TS so the GUI gets matching
//! TypeScript definitions via `cargo test --features export-types`.

pub mod commits;
pub mod diff;
pub mod history;
pub mod pr;
pub mod rate_limit;
pub mod repos;
pub mod review;
pub mod stack;

pub use commits::BranchCommit;
pub use diff::{DiffMode, FileDiff, FileStatus};
pub use history::{MergeHistoryEntry, MergedPrEntry};
pub use pr::{ChecksCounts, CiState, MergeableState, PrState, PullRequest};
pub use rate_limit::{RateLimitReport, RateLimitSnapshot};
pub use repos::{RepoList, RepoSummary};
pub use review::{DraftComment, ReviewComment, ReviewEvent, ReviewThread};
pub use stack::{Branch, Stack};

/// Crate-level version string, used by the daemon's startup banner
/// and later by the IPC handshake to negotiate compatibility.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_non_empty() {
        assert!(!version().is_empty());
    }

    /// `cargo test -p stackd-shared` triggers ts-rs's auto-generated
    /// `export_bindings_*` tests; the per-type `#[ts(export, export_to
    /// = "gui/...")]` writes them. `TS_RS_EXPORT_DIR` is pinned to
    /// the workspace root via `.cargo/config.toml`.
    ///
    /// This redundant test is a fast smoke for the four types we care
    /// about — fails loudly if ts-rs's API drifts again.
    #[test]
    fn export_typescript_definitions() {
        use ts_rs::{Config, TS};
        let cfg = Config::default();
        Stack::export(&cfg).expect("export Stack");
        Branch::export(&cfg).expect("export Branch");
        RepoSummary::export(&cfg).expect("export RepoSummary");
        RepoList::export(&cfg).expect("export RepoList");
        PullRequest::export(&cfg).expect("export PullRequest");
        PrState::export(&cfg).expect("export PrState");
        CiState::export(&cfg).expect("export CiState");
        MergeableState::export(&cfg).expect("export MergeableState");
        FileDiff::export(&cfg).expect("export FileDiff");
        FileStatus::export(&cfg).expect("export FileStatus");
        DiffMode::export(&cfg).expect("export DiffMode");
        ReviewThread::export(&cfg).expect("export ReviewThread");
        ReviewComment::export(&cfg).expect("export ReviewComment");
        ReviewEvent::export(&cfg).expect("export ReviewEvent");
        DraftComment::export(&cfg).expect("export DraftComment");
        BranchCommit::export(&cfg).expect("export BranchCommit");
        pr::ChecksCounts::export(&cfg).expect("export ChecksCounts");
        MergeHistoryEntry::export(&cfg).expect("export MergeHistoryEntry");
        MergedPrEntry::export(&cfg).expect("export MergedPrEntry");
        RateLimitSnapshot::export(&cfg).expect("export RateLimitSnapshot");
        RateLimitReport::export(&cfg).expect("export RateLimitReport");
    }
}
