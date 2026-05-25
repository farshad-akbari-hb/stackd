//! Single-PR happy-path merge.
//!
//! Implements the exact sequence IMPLEMENTATION-PLAN.md §2 Day 5
//! calls for, no FSM and no journaling. The full state machine
//! (cancel-at-boundaries, kill/restart recovery, advisory locks)
//! lands in M3 Weeks 7-10.
//!
//! Sequence per the plan:
//!   1. gh pr merge <bottom> --squash
//!   2. gs repo sync
//!   3. for each dependent PR on the bottom branch:
//!         gh pr edit <number> --base main
//!   4. git push origin --delete <bottom_branch>
//!   5. gs stack restack
//!   6. gs stack submit
//!
//! The 3-before-4 ordering is INV-2 — retarget must precede delete so
//! GitHub doesn't auto-close the dependent PRs.

use std::path::Path;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use super::adapter::{GhAdapter, GsAdapter};

/// Input to the orchestrator.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MergeRequest {
    pub bottom_pr_number: u32,
    pub bottom_branch: String,
    pub trunk: String,
    /// One of "squash" | "merge" | "rebase".
    pub strategy: String,
}

/// What the orchestrator emits after a successful run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MergeReport {
    pub merged_pr: u32,
    pub retargeted_prs: Vec<u32>,
    pub deleted_branch: String,
}

pub async fn run_happy_path(
    repo: &Path,
    request: &MergeRequest,
    gh: &dyn GhAdapter,
    gs: &dyn GsAdapter,
) -> Result<MergeReport> {
    tracing::info!(
        pr = request.bottom_pr_number,
        branch = %request.bottom_branch,
        "merge: starting happy path"
    );

    // Step 1. Squash-merge the bottom PR (or whichever strategy).
    gh.pr_merge(repo, request.bottom_pr_number, &request.strategy).await?;
    tracing::debug!(pr = request.bottom_pr_number, "merged");

    // Step 2. Sync trunk locally and drop refs that GH cleaned up.
    gs.repo_sync(repo).await?;
    tracing::debug!("gs repo sync done");

    // Step 3. Retarget every open PR currently based on the just-merged
    // branch. Doing this BEFORE the delete prevents GH from auto-
    // closing them when the head/base disappears. (INV-2.)
    let dependents = gh.list_dependents(repo, &request.bottom_branch).await?;
    for pr in &dependents {
        gh.retarget_pr(repo, *pr, &request.trunk).await?;
        tracing::debug!(pr, new_base = %request.trunk, "retargeted");
    }

    // Step 4. Now safe to delete the remote branch — no PR points at
    // it any longer.
    gh.delete_remote_branch(repo, &request.bottom_branch).await?;
    tracing::debug!(branch = %request.bottom_branch, "deleted remote branch");

    // Step 5+6. Local restack + force-push so the new bottom's PR base
    // is correct on GitHub too.
    gs.stack_restack(repo).await?;
    gs.stack_submit(repo).await?;

    tracing::info!(
        merged = request.bottom_pr_number,
        retargeted = ?dependents,
        "merge: happy path complete"
    );

    Ok(MergeReport {
        merged_pr: request.bottom_pr_number,
        retargeted_prs: dependents,
        deleted_branch: request.bottom_branch.clone(),
    })
}
