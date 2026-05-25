//! Commit log entries for a branch.
//!
//! Emitted by the daemon's `branch.commits` IPC, which wraps
//! `git log {parent}..{branch}`. Used by the Pipeline redesign's
//! BranchDetail to show the "Recent commits" column under each
//! selected branch on the Stack screen.
//!
//! Kept deliberately minimal — no full commit body, no parent SHAs,
//! no diff stats. The Stack screen only needs a glance-able summary
//! line per commit. Reviewers who want the full body open the PR.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, TS)]
#[ts(export, export_to = "gui/src/ipc/generated/BranchCommit.ts")]
pub struct BranchCommit {
    /// Short SHA (7 chars). The daemon could emit the full 40-char
    /// SHA but the UI only ever displays the abbreviation; trimming
    /// here keeps the IPC payload tight.
    pub sha: String,
    /// First line of the commit message (`git log --pretty=…%s`).
    pub message: String,
    /// Author display name (`%an`). Not the email, not the
    /// committer — matches what GitHub shows in its commit list.
    pub author: String,
    /// ISO-8601 author date (`%aI`). UI parses with date-fns.
    pub time: String,
}
