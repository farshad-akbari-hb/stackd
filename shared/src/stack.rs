//! Stack and Branch model.
//!
//! M0 Day 2 fills in just the fields `git-spice log short --json`
//! provides today: name, parent, children, is_current. Richer fields
//! from DESIGN.md §6 (`head_sha`, `base_sha_at_track`, `is_outdated`,
//! `pr`, `diff_stats`) are tracked separately as those data sources
//! come online (M1 Week 1 for git SHAs, M1 Week 2 for GitHub PRs).
//!
//! Keeping the type closed for now — once `PullRequest` etc. land we
//! widen it via `#[serde(default)]` so the IPC version stays
//! compatible.

use serde::{Deserialize, Serialize};

/// A snapshot of a repository's tracked branches.
///
/// `branches` is ordered as `git-spice log short --json` returns them
/// — that ordering is unspecified by gs, so consumers that care about
/// presentation order must sort using parent/child links.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Stack {
    /// The repository these branches belong to, identified by the
    /// `.git` directory's parent on disk.
    pub repo_path: String,
    /// Trunk branch name (the gs-tracked "main" — usually "main").
    pub trunk: String,
    pub branches: Vec<Branch>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Branch {
    pub name: String,
    /// Direct parent in the stack. `None` for the trunk.
    pub parent: Option<String>,
    /// Direct children (downstack-from-this-branch).
    #[serde(default)]
    pub children: Vec<String>,
    /// `true` for the currently checked-out branch.
    #[serde(default)]
    pub is_current: bool,
}

impl Stack {
    /// Return the branch with `name`, if present.
    pub fn find(&self, name: &str) -> Option<&Branch> {
        self.branches.iter().find(|b| b.name == name)
    }

    /// Return the branch the user has checked out, if any.
    pub fn current(&self) -> Option<&Branch> {
        self.branches.iter().find(|b| b.is_current)
    }
}
