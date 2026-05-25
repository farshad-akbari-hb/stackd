//! Restack subsystem — M0 Day 4 spike scope.
//!
//! Provides a minimum-viable read/resolve/continue loop against a
//! repo whose `.git/rebase-merge/` is populated by an interrupted
//! `git-spice branch restack`. This is *not* the full M5 Week 15-16
//! implementation — there is no FSM, no journaling, and no way to
//! initiate a restack from inside the daemon. The user induces the
//! conflict externally (tests/fixtures/induce-conflict.sh), then the
//! daemon helps them resolve it through the GUI.
//!
//! Methods exposed via IPC:
//!   - `restack.state()`               — current state snapshot
//!   - `restack.resolve(path, content)` — write resolved file + add
//!   - `restack.continue_()`           — gs rebase continue
//!
//! The `restack.state` event channel fires whenever the state changes
//! (resolve or continue).

pub mod git;
pub mod state;

use std::path::Path;

use anyhow::Result;

pub use state::{ConflictFile, RestackState};

/// Build a snapshot of the current restack state in `repo`.
pub async fn read_state(repo: &Path) -> Result<RestackState> {
    if !git::in_rebase(repo).await {
        return Ok(RestackState::Idle);
    }
    let unmerged = git::list_unmerged(repo).await?;
    if unmerged.is_empty() {
        // In rebase but no unmerged files — usually means a previous
        // resolve happened and the user just needs to continue.
        // Report Idle so the UI shows "ready to continue" via a
        // separate cue.
        return Ok(RestackState::Idle);
    }

    let mut files = Vec::with_capacity(unmerged.len());
    for path in unmerged {
        let base = git::show_stage(repo, 1, &path).await?;
        let ours = git::show_stage(repo, 2, &path).await?;
        let theirs = git::show_stage(repo, 3, &path).await?;
        files.push(ConflictFile { path, base, ours, theirs });
    }

    Ok(RestackState::Conflict { files })
}
