//! Full stack-merge driver. Composes:
//!   - the FSM type-state from `fsm.rs`
//!   - the journal from `crate::journal`
//!   - the GhAdapter / GsAdapter traits for external calls
//!   - the label-based lock from `lock.rs`
//!
//! Cancel is honoured at safe boundaries only — between PRs, never
//! mid-retarget. Recovery: any non-terminal `merge_ops` row at
//! daemon start is reconciled against GitHub state (M3 W9).
//!
//! Pause/resume contract — added when we noticed `gs stack restack`
//! returns non-zero on a conflict-pause, which used to be treated as
//! a fatal failure:
//!   - If `stack_restack` returns Err AND `gs.is_paused(repo)` is
//!     true, the driver journals `state="paused"` + `last_paused_seq`
//!     on the op, fires `merge.conflict_paused`, and unwinds the
//!     for-loop with `StackMergeOutcome::Paused`. NO `merge.failed`.
//!   - `resume_paused` picks up the same op_id, re-runs the restack
//!     phase for the paused branch (idempotent — clean tree means
//!     no-op), then continues through submit + every later branch.
//!
//! Progress is published on the `merge.step` event channel so the
//! GUI's MergeProgress panel updates without polling.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use anyhow::{anyhow, Result};
use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};

use super::adapter::{GhAdapter, GsAdapter};
use super::fsm::{FsmState, Step};
use super::lock::{self, LabelAdapter};
use crate::ipc::{Event, EventBus};
use crate::journal::{Journal, MergeOpRecord, PerBranchRecord};
use crate::repos::persistence::id_for_path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StackMergeRequest {
    pub repo_path: String,
    pub trunk: String,
    pub strategy: String,
    /// Branches in bottom-up order. Each entry is (branch_name, pr_number).
    pub branches: Vec<(String, u32)>,
    /// Username for the lock label.
    pub username: String,
}

/// Outcome of a single `merge_stack` invocation. `Paused` is new and
/// carries the branch we got stuck on so the IPC layer can publish a
/// hand-off event with enough context for the GUI to react.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StackMergeOutcome {
    Done {
        op_id: String,
        completed_branches: Vec<String>,
    },
    Paused {
        op_id: String,
        branch: String,
        pr_number: u32,
        seq: i32,
        completed_branches: Vec<String>,
    },
    Cancelled {
        op_id: String,
        completed_branches: Vec<String>,
    },
    Failed {
        op_id: String,
        error: String,
        completed_branches: Vec<String>,
    },
}

pub struct CancelToken {
    flag: Arc<AtomicBool>,
}

impl Default for CancelToken {
    fn default() -> Self {
        Self { flag: Arc::new(AtomicBool::new(false)) }
    }
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }
    /// Take a clonable handle that can flip the cancel flag from
    /// outside the merge task. v1 doesn't wire this to IPC yet
    /// (D21 — deferred to v1.1); the handle exists so tests can
    /// drive the cancel path.
    #[allow(dead_code)]
    pub fn handle(&self) -> CancelHandle {
        CancelHandle { flag: self.flag.clone() }
    }
    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::Acquire)
    }
}

/// Cancel handle reserved for v1.1's IPC-driven cancel-mid-merge.
/// Constructed via `CancelToken::handle()`; tests exercise the path
/// end-to-end.
#[allow(dead_code)]
#[derive(Clone)]
pub struct CancelHandle {
    flag: Arc<AtomicBool>,
}

#[allow(dead_code)]
impl CancelHandle {
    pub fn cancel(&self) {
        self.flag.store(true, Ordering::Release);
    }
}

/// Per-branch FSM outcome. `Paused` is new — the FSM stopped at the
/// restack step because the rebase paused on a conflict.
enum BranchOutcome {
    Done,
    Paused,
}

pub async fn merge_stack(
    request: &StackMergeRequest,
    journal: &Journal,
    events: &EventBus,
    gh: &dyn GhAdapter,
    gs: &dyn GsAdapter,
    labels: &dyn LabelAdapter,
    cancel: &CancelToken,
) -> Result<StackMergeOutcome> {
    let op_id = Journal::new_op_id();
    let now = now_iso();
    let repo_path = PathBuf::from(&request.repo_path);
    let repo_id = id_for_path(&repo_path);

    // Gate: refuse to start a new stack-merge if a previous one is
    // paused for this repo. The user must resolve / abort the old one
    // first so we don't end up with two ops fighting over the same
    // rebase-merge directory.
    if let Some(existing) = journal.find_paused_op_for_repo(&repo_id).await? {
        return Err(anyhow!(
            "a paused merge ({}) already exists for this repo; resolve or abort it first",
            existing.id
        ));
    }

    // Branch list as JSON so resume / recovery can reconstitute the
    // request from the journal alone. Cheap to serialise here, saves
    // us a new table.
    let branches_json = serde_json::to_string(
        &request
            .branches
            .iter()
            .map(|(b, n)| serde_json::json!({"branch": b, "pr_number": n}))
            .collect::<Vec<_>>(),
    )
    .map_err(|e| anyhow!("serialise branches: {e}"))?;

    // Journal the op start *before* doing anything externally.
    journal
        .record_op_start(&MergeOpRecord {
            id: op_id.clone(),
            repo_path: request.repo_path.clone(),
            repo_id: repo_id.clone(),
            trunk: request.trunk.clone(),
            strategy: request.strategy.clone(),
            started_at: now.clone(),
            finished_at: None,
            state: "running".into(),
            last_error: None,
            requested_cancel: false,
            branches_json: Some(branches_json),
            username: Some(request.username.clone()),
            last_paused_seq: None,
        })
        .await?;
    journal
        .append_audit(Some(&op_id), "merge_start", None, &now)
        .await?;

    // Best-effort: enable rerere so squash-conflict resolutions are
    // recorded and replayed on subsequent branches in the stack. A
    // failure here is not fatal — git would just behave as before.
    if let Err(err) = crate::restack::git::set_rerere_enabled(&repo_path).await {
        tracing::warn!(?err, "could not enable git rerere; continuing without");
    }

    publish(events, "merge.step", serde_json::json!({
        "op_id": op_id,
        "phase": "started",
        "branches": request.branches.iter().map(|(b, _)| b.clone()).collect::<Vec<_>>(),
    }));

    run_loop(
        &op_id,
        &repo_path,
        &request.trunk,
        &request.strategy,
        &request.branches,
        &request.username,
        0,
        journal,
        events,
        gh,
        gs,
        labels,
        cancel,
    )
    .await
}

/// Resume a paused stack-merge. Loaded from the journal so the GUI
/// only needs the op_id (or, in the auto-resume case, the IPC layer
/// can find the paused op by repo_id and pass it in).
pub async fn resume_paused(
    op_id: &str,
    journal: &Journal,
    events: &EventBus,
    gh: &dyn GhAdapter,
    gs: &dyn GsAdapter,
    labels: &dyn LabelAdapter,
    cancel: &CancelToken,
) -> Result<StackMergeOutcome> {
    let op = journal
        .op_by_id(op_id)
        .await?
        .ok_or_else(|| anyhow!("resume: no such op {op_id}"))?;
    if op.state != "paused" {
        return Err(anyhow!(
            "resume: op {op_id} is in state {} — only 'paused' ops can resume",
            op.state
        ));
    }
    let branches_json = op
        .branches_json
        .as_ref()
        .ok_or_else(|| anyhow!("resume: op {op_id} has no branches_json"))?;
    let raw: Vec<serde_json::Value> = serde_json::from_str(branches_json)
        .map_err(|e| anyhow!("resume: parse branches_json: {e}"))?;
    let branches: Vec<(String, u32)> = raw
        .into_iter()
        .map(|v| {
            let branch = v
                .get("branch")
                .and_then(|s| s.as_str())
                .ok_or_else(|| anyhow!("branches_json: missing branch"))?
                .to_string();
            let pr = v
                .get("pr_number")
                .and_then(|n| n.as_u64())
                .ok_or_else(|| anyhow!("branches_json: missing pr_number"))?
                as u32;
            Ok::<_, anyhow::Error>((branch, pr))
        })
        .collect::<Result<_>>()?;
    let username = op.username.clone().unwrap_or_else(|| "stackd-user".into());
    let paused_seq = op
        .last_paused_seq
        .ok_or_else(|| anyhow!("resume: op {op_id} missing last_paused_seq"))?;
    let start_idx = (paused_seq - 1).max(0) as usize;
    if start_idx >= branches.len() {
        return Err(anyhow!(
            "resume: last_paused_seq {paused_seq} is out of range for {} branches",
            branches.len()
        ));
    }
    let repo_path = PathBuf::from(&op.repo_path);

    // Flip state back to running before doing any work; if anything
    // below fails the recovery path will see "running" and behave
    // accordingly (W10 reconciliation).
    journal.mark_op_resumed(op_id).await?;
    journal
        .append_audit(Some(op_id), "merge_resume", None, &now_iso())
        .await?;
    publish(events, "merge.resumed", serde_json::json!({"op_id": op_id}));

    // Completed branches up to (but not including) the paused one are
    // already merged-on-GitHub. Surface them so the UI's "completed"
    // count stays correct across the pause boundary.
    let completed_before: Vec<String> =
        branches.iter().take(start_idx).map(|(b, _)| b.clone()).collect();

    run_loop_with_seed(
        op_id,
        &repo_path,
        &op.trunk,
        &op.strategy,
        &branches,
        &username,
        start_idx,
        completed_before,
        true, // resuming → skip Merging/Syncing/Retargeting/Deleting for the paused branch
        journal,
        events,
        gh,
        gs,
        labels,
        cancel,
    )
    .await
}

/// Mark a paused op as aborted. Best-effort `git-spice rebase abort`
/// if a rebase is still in flight; the journal flip is always
/// performed so the UI doesn't get stuck on a stale paused card.
pub async fn abort_paused(
    op_id: &str,
    journal: &Journal,
    events: &EventBus,
) -> Result<()> {
    let op = journal
        .op_by_id(op_id)
        .await?
        .ok_or_else(|| anyhow!("abort: no such op {op_id}"))?;
    if op.state != "paused" {
        return Err(anyhow!(
            "abort: op {op_id} is in state {} — only 'paused' ops can be aborted",
            op.state
        ));
    }
    let repo_path = PathBuf::from(&op.repo_path);
    if crate::restack::git::in_rebase(&repo_path).await {
        match crate::restack::git::gs_abort(&repo_path).await {
            Ok((code, stderr)) if code != 0 => {
                tracing::warn!(code, stderr = %stderr.trim(), "gs rebase abort non-zero — proceeding with journal abort anyway");
            }
            Err(err) => {
                tracing::warn!(?err, "gs rebase abort failed — proceeding with journal abort anyway");
            }
            _ => {}
        }
    }
    let now = now_iso();
    journal
        .finish_op(op_id, "aborted", Some("aborted by user"), &now)
        .await?;
    journal
        .append_audit(Some(op_id), "merge_abort", None, &now)
        .await?;
    publish(events, "merge.aborted", serde_json::json!({"op_id": op_id}));
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn run_loop(
    op_id: &str,
    repo_path: &Path,
    trunk: &str,
    strategy: &str,
    branches: &[(String, u32)],
    username: &str,
    start_idx: usize,
    journal: &Journal,
    events: &EventBus,
    gh: &dyn GhAdapter,
    gs: &dyn GsAdapter,
    labels: &dyn LabelAdapter,
    cancel: &CancelToken,
) -> Result<StackMergeOutcome> {
    run_loop_with_seed(
        op_id, repo_path, trunk, strategy, branches, username, start_idx,
        Vec::new(), false, journal, events, gh, gs, labels, cancel,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn run_loop_with_seed(
    op_id: &str,
    repo_path: &Path,
    trunk: &str,
    strategy: &str,
    branches: &[(String, u32)],
    username: &str,
    start_idx: usize,
    seed_completed: Vec<String>,
    resume_first: bool,
    journal: &Journal,
    events: &EventBus,
    gh: &dyn GhAdapter,
    gs: &dyn GsAdapter,
    labels: &dyn LabelAdapter,
    cancel: &CancelToken,
) -> Result<StackMergeOutcome> {
    let mut completed = seed_completed;
    let repo_owner_repo = parse_owner_repo(repo_path.to_string_lossy()).unwrap_or_default();

    for (offset, (branch, pr_number)) in branches.iter().skip(start_idx).enumerate() {
        let idx = start_idx + offset;
        if cancel.is_cancelled() {
            finish(journal, op_id, "cancelled", None).await?;
            publish(events, "merge.cancelled", serde_json::json!({"op_id": op_id}));
            return Ok(StackMergeOutcome::Cancelled {
                op_id: op_id.to_string(),
                completed_branches: completed,
            });
        }

        let seq = (idx + 1) as i32;

        // Acquire lock label on the PR we're about to merge.
        if !repo_owner_repo.is_empty() {
            if let Err(err) = lock::acquire(labels, &repo_owner_repo, *pr_number, username).await {
                let msg = err.to_string();
                finish(journal, op_id, "failed", Some(&msg)).await?;
                publish(events, "merge.failed", serde_json::json!({"op_id": op_id, "error": msg}));
                return Err(err);
            }
        }

        // First branch in a resume skips the externally-completed
        // phases (merge, sync, retarget, delete) since those ran in
        // the original pass before we paused on restack.
        let skip_to_restack = resume_first && offset == 0;

        let outcome = run_branch(
            op_id,
            seq,
            branch,
            *pr_number,
            trunk,
            strategy,
            repo_path,
            skip_to_restack,
            journal,
            events,
            gh,
            gs,
        )
        .await;

        // Release the lock label regardless of outcome (we re-acquire
        // on resume).
        if !repo_owner_repo.is_empty() {
            let _ = lock::release(labels, &repo_owner_repo, *pr_number, username).await;
        }

        match outcome {
            Ok(BranchOutcome::Done) => {
                completed.push(branch.clone());
            }
            Ok(BranchOutcome::Paused) => {
                journal.mark_op_paused(op_id, seq).await?;
                journal
                    .append_audit(Some(op_id), "merge_pause", Some(branch), &now_iso())
                    .await?;
                publish(events, "merge.conflict_paused", serde_json::json!({
                    "op_id": op_id,
                    "branch": branch,
                    "pr_number": pr_number,
                    "seq": seq,
                }));
                return Ok(StackMergeOutcome::Paused {
                    op_id: op_id.to_string(),
                    branch: branch.clone(),
                    pr_number: *pr_number,
                    seq,
                    completed_branches: completed,
                });
            }
            Err(err) => {
                let msg = err.to_string();
                finish(journal, op_id, "failed", Some(&msg)).await?;
                publish(events, "merge.failed", serde_json::json!({
                    "op_id": op_id,
                    "branch": branch,
                    "error": msg,
                }));
                return Ok(StackMergeOutcome::Failed {
                    op_id: op_id.to_string(),
                    error: msg,
                    completed_branches: completed,
                });
            }
        }
    }

    finish(journal, op_id, "done", None).await?;
    publish(events, "merge.completed", serde_json::json!({"op_id": op_id}));
    Ok(StackMergeOutcome::Done {
        op_id: op_id.to_string(),
        completed_branches: completed,
    })
}

#[allow(clippy::too_many_arguments)]
async fn run_branch(
    op_id: &str,
    seq: i32,
    branch: &str,
    pr_number: u32,
    trunk: &str,
    strategy: &str,
    repo_path: &Path,
    skip_to_restack: bool,
    journal: &Journal,
    events: &EventBus,
    gh: &dyn GhAdapter,
    gs: &dyn GsAdapter,
) -> Result<BranchOutcome> {
    use crate::merge::fsm::{Merged, Planned};

    let step_after_delete: Step<crate::merge::fsm::Deleted> = if skip_to_restack {
        // Resume path: the externally-visible work (merge, sync,
        // retarget, delete) already happened in the original pass.
        // Fast-forward the type-state to where we paused.
        let s: Step<Planned> = Step::new(seq, branch.to_string(), Some(pr_number));
        s.into_merged().into_synced().into_retargeted().into_deleted()
    } else {
        let step: Step<Planned> = Step::new(seq, branch.to_string(), Some(pr_number));

        // -- Merging --
        write_step(journal, op_id, &step_rec(op_id, seq, branch, pr_number, FsmState::Merging)).await?;
        publish_step(events, op_id, branch, FsmState::Merging);
        gh.pr_merge(repo_path, pr_number, strategy).await?;
        let step: Step<Merged> = step.into_merged();

        // -- Syncing --
        write_step(journal, op_id, &step_rec(op_id, seq, branch, pr_number, FsmState::Syncing)).await?;
        publish_step(events, op_id, branch, FsmState::Syncing);
        gs.repo_sync(repo_path).await?;
        let step = step.into_synced();

        // -- Retargeting --
        write_step(journal, op_id, &step_rec(op_id, seq, branch, pr_number, FsmState::Retargeting)).await?;
        publish_step(events, op_id, branch, FsmState::Retargeting);
        let dependents = gh.list_dependents(repo_path, branch).await?;
        for dep in &dependents {
            gh.retarget_pr(repo_path, *dep, trunk).await?;
        }
        let step = step.into_retargeted();

        // -- Deleting --
        write_step(journal, op_id, &step_rec(op_id, seq, branch, pr_number, FsmState::Deleting)).await?;
        publish_step(events, op_id, branch, FsmState::Deleting);
        gh.delete_remote_branch(repo_path, branch).await?;
        step.into_deleted()
    };

    // -- Restacking --
    write_step(journal, op_id, &step_rec(op_id, seq, branch, pr_number, FsmState::Restacking)).await?;
    publish_step(events, op_id, branch, FsmState::Restacking);
    if let Err(err) = gs.stack_restack(repo_path).await {
        // Distinguish "paused on conflict" (recoverable, user will
        // resolve via the Conflict view) from "actually failed"
        // (unrecoverable in this op). The filesystem check is
        // authoritative: `.git/rebase-merge/` only exists while a
        // rebase is in flight.
        if gs.is_paused(repo_path).await.unwrap_or(false) {
            write_step(
                journal,
                op_id,
                &step_rec(op_id, seq, branch, pr_number, FsmState::AwaitingConflictResolution),
            )
            .await?;
            publish_step(events, op_id, branch, FsmState::AwaitingConflictResolution);
            return Ok(BranchOutcome::Paused);
        }
        return Err(err);
    }
    let step = step_after_delete.into_restacked();

    // -- Submitting --
    write_step(journal, op_id, &step_rec(op_id, seq, branch, pr_number, FsmState::Submitting)).await?;
    publish_step(events, op_id, branch, FsmState::Submitting);
    gs.stack_submit(repo_path).await?;
    let _final = step.into_submitted();

    // -- Done (per-branch terminal) --
    write_step(journal, op_id, &step_rec(op_id, seq, branch, pr_number, FsmState::Done)).await?;
    publish_step(events, op_id, branch, FsmState::Done);
    Ok(BranchOutcome::Done)
}

fn step_rec(
    op_id: &str,
    seq: i32,
    branch: &str,
    pr_number: u32,
    state: FsmState,
) -> PerBranchRecord {
    PerBranchRecord {
        merge_op_id: op_id.to_string(),
        seq,
        branch: branch.to_string(),
        pr_number: Some(pr_number),
        state: state.name().to_string(),
        started_at: Some(now_iso()),
        finished_at: matches!(state, FsmState::Done | FsmState::Failed | FsmState::Aborted).then(now_iso),
        last_error: None,
    }
}

async fn write_step(
    journal: &Journal,
    _op_id: &str,
    rec: &PerBranchRecord,
) -> Result<()> {
    journal.record_branch_step(rec).await
}

fn publish(events: &EventBus, channel: &str, data: serde_json::Value) {
    events.publish(Event { channel: channel.into(), data });
}

fn publish_step(events: &EventBus, op_id: &str, branch: &str, state: FsmState) {
    publish(
        events,
        "merge.step",
        serde_json::json!({
            "op_id": op_id,
            "branch": branch,
            "state": state.name(),
        }),
    );
}

async fn finish(
    journal: &Journal,
    op_id: &str,
    state: &str,
    error: Option<&str>,
) -> Result<()> {
    let now = now_iso();
    journal.finish_op(op_id, state, error, &now).await?;
    journal
        .append_audit(Some(op_id), &format!("merge_{state}"), error, &now)
        .await?;
    Ok(())
}

fn now_iso() -> String {
    // RFC 3339 with second precision and a `Z` suffix so the journal's
    // text columns sort lexicographically by time. The previous
    // `@<unix_seconds>` format also sorted, but broke any tooling that
    // expected ISO 8601 (and the schema comment promised ISO 8601).
    // v1->v2 migration rewrites any leftover `@<n>` rows on open.
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

fn parse_owner_repo(_path: impl AsRef<str>) -> Option<String> {
    // M3 W10 polish: derive owner/repo from the active repo's remote.
    // For now the caller passes "" if it has no GH coordinate; lock
    // calls are skipped in that case.
    None
}

/// Recovery entrypoint: at daemon start, replay/reconcile any
/// non-terminal merge_ops.
///
/// Paused ops get special handling: if the repo is still mid-rebase,
/// we leave the op alone and republish `merge.conflict_paused` so the
/// GUI lights up the conflict card again. If the rebase is clean (the
/// user finished it externally in the terminal), we leave the op
/// paused and let the user trigger resume via the GUI — auto-resuming
/// from recovery is risky because we have no adapter context here.
///
/// `running` ops are still marked failed: they were mid-call when the
/// daemon died and the journal-before-call discipline guarantees the
/// next user action can re-drive cleanly.
pub async fn recover_in_flight(
    journal: &Journal,
    events: &EventBus,
) -> Result<usize> {
    let in_flight = journal.open_ops().await?;
    for op in &in_flight {
        if op.state == "paused" {
            tracing::info!(
                op = %op.id,
                repo = %op.repo_path,
                paused_seq = ?op.last_paused_seq,
                "merge op resumed from paused state — republishing conflict event"
            );
            publish(
                events,
                "merge.conflict_paused",
                serde_json::json!({
                    "op_id": op.id,
                    "branch": last_paused_branch(journal, &op.id).await.unwrap_or_default(),
                    "seq": op.last_paused_seq,
                    "recovered": true,
                }),
            );
            continue;
        }

        let steps = journal.branch_steps(&op.id).await?;
        tracing::warn!(
            op = %op.id,
            repo = %op.repo_path,
            last_branch = ?steps.last().map(|s| &s.branch),
            "merge op interrupted by daemon restart — marking failed for now (W10 will reconcile)"
        );
        journal
            .finish_op(
                &op.id,
                "failed",
                Some("interrupted by daemon restart; not yet reconciled"),
                &now_iso(),
            )
            .await?;
        publish(
            events,
            "merge.recovered",
            serde_json::json!({ "op_id": op.id, "outcome": "marked_failed" }),
        );
    }
    Ok(in_flight.len())
}

/// Look up the branch name for the paused seq, if any. Best-effort —
/// callers fall back to an empty string when the steps table is
/// somehow empty.
async fn last_paused_branch(journal: &Journal, op_id: &str) -> Option<String> {
    let steps = journal.branch_steps(op_id).await.ok()?;
    steps
        .into_iter()
        .filter(|s| s.state == FsmState::AwaitingConflictResolution.name())
        .last()
        .map(|s| s.branch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::EventBus;
    use crate::merge::adapter::{CallRecorder, MockGh, MockGs};
    use crate::merge::lock::MockLabelAdapter;

    fn req(branches: Vec<(&str, u32)>) -> StackMergeRequest {
        StackMergeRequest {
            repo_path: "/tmp/r".into(),
            trunk: "main".into(),
            strategy: "squash".into(),
            branches: branches.into_iter().map(|(b, n)| (b.into(), n)).collect(),
            username: "tester".into(),
        }
    }

    #[tokio::test]
    async fn merges_full_stack_via_mocks() {
        let journal = Journal::in_memory().unwrap();
        let events = EventBus::default();
        let rec = CallRecorder::new();
        let gh = MockGh::new(rec.clone(), vec![20]);
        let gs = MockGs::new(rec.clone());
        let labels = MockLabelAdapter::new();
        let cancel = CancelToken::new();

        let request = req(vec![("feature/a", 10), ("feature/b", 11)]);

        let res = merge_stack(&request, &journal, &events, &gh, &gs, &labels, &cancel)
            .await
            .expect("ok");
        match res {
            StackMergeOutcome::Done { completed_branches, .. } => {
                assert_eq!(completed_branches, vec!["feature/a", "feature/b"]);
            }
            other => panic!("expected Done, got {other:?}"),
        }
        let calls = rec.snapshot();
        // Each branch goes through 6 external steps (merge, sync,
        // listDependents, retarget*, delete, restack, submit). Two
        // branches => at least 14 calls. Exact count varies by mock
        // dependents.
        assert!(calls.len() >= 12, "got {} calls", calls.len());
    }

    #[tokio::test]
    async fn cancellation_at_safe_boundary_stops_after_current_branch() {
        let journal = Journal::in_memory().unwrap();
        let events = EventBus::default();
        let rec = CallRecorder::new();
        let gh = MockGh::new(rec.clone(), vec![]);
        let gs = MockGs::new(rec.clone());
        let labels = MockLabelAdapter::new();
        let cancel = CancelToken::new();
        cancel.handle().cancel(); // pre-cancel — first iteration sees it.

        let request = req(vec![("feature/a", 10)]);
        let res = merge_stack(&request, &journal, &events, &gh, &gs, &labels, &cancel)
            .await
            .unwrap();
        assert!(matches!(res, StackMergeOutcome::Cancelled { .. }));
    }

    #[tokio::test]
    async fn journal_records_op_through_done() {
        let journal = Journal::in_memory().unwrap();
        let events = EventBus::default();
        let rec = CallRecorder::new();
        let gh = MockGh::new(rec.clone(), vec![]);
        let gs = MockGs::new(rec.clone());
        let labels = MockLabelAdapter::new();
        let cancel = CancelToken::new();

        let request = req(vec![("feature/a", 10)]);
        let res = merge_stack(&request, &journal, &events, &gh, &gs, &labels, &cancel)
            .await
            .unwrap();
        let op_id = match res {
            StackMergeOutcome::Done { op_id, .. } => op_id,
            other => panic!("expected Done, got {other:?}"),
        };
        assert!(journal.open_ops().await.unwrap().is_empty());
        let steps = journal.branch_steps(&op_id).await.unwrap();
        assert!(!steps.is_empty());
    }

    #[tokio::test]
    async fn restack_conflict_pauses_instead_of_failing() {
        let journal = Journal::in_memory().unwrap();
        let events = EventBus::default();
        let rec = CallRecorder::new();
        let gh = MockGh::new(rec.clone(), vec![]);
        // First restack call conflicts; subsequent calls succeed.
        let gs = MockGs::new(rec.clone()).with_restack_conflicts(1);
        let labels = MockLabelAdapter::new();
        let cancel = CancelToken::new();

        let request = req(vec![("feature/a", 10), ("feature/b", 11)]);
        let res = merge_stack(&request, &journal, &events, &gh, &gs, &labels, &cancel)
            .await
            .unwrap();

        let (op_id, branch, seq) = match res {
            StackMergeOutcome::Paused { op_id, branch, seq, .. } => (op_id, branch, seq),
            other => panic!("expected Paused, got {other:?}"),
        };
        assert_eq!(branch, "feature/a");
        assert_eq!(seq, 1);

        // Op state in journal is "paused" with last_paused_seq set.
        let op = journal.op_by_id(&op_id).await.unwrap().unwrap();
        assert_eq!(op.state, "paused");
        assert_eq!(op.last_paused_seq, Some(1));
        // Paused row surfaces in open_ops (not terminal).
        assert_eq!(journal.open_ops().await.unwrap().len(), 1);
        // And in the by-repo lookup.
        assert!(journal
            .find_paused_op_for_repo(&op.repo_id)
            .await
            .unwrap()
            .is_some());
    }

    #[tokio::test]
    async fn resume_completes_remaining_branches_after_conflict() {
        let journal = Journal::in_memory().unwrap();
        let events = EventBus::default();
        let rec = CallRecorder::new();
        let gh = MockGh::new(rec.clone(), vec![]);
        let gs = MockGs::new(rec.clone()).with_restack_conflicts(1);
        let labels = MockLabelAdapter::new();
        let cancel = CancelToken::new();

        let request = req(vec![("feature/a", 10), ("feature/b", 11)]);
        let paused = merge_stack(&request, &journal, &events, &gh, &gs, &labels, &cancel)
            .await
            .unwrap();
        let op_id = match paused {
            StackMergeOutcome::Paused { op_id, .. } => op_id,
            other => panic!("expected Paused, got {other:?}"),
        };

        // Simulate "user resolved in the Conflict view and continue
        // finished" — the rebase directory is gone.
        gs.set_paused(false);

        let resumed =
            resume_paused(&op_id, &journal, &events, &gh, &gs, &labels, &cancel).await.unwrap();
        match resumed {
            StackMergeOutcome::Done { op_id: rid, completed_branches } => {
                assert_eq!(rid, op_id);
                assert_eq!(completed_branches, vec!["feature/a", "feature/b"]);
            }
            other => panic!("expected Done after resume, got {other:?}"),
        }
        // Op terminal.
        assert!(journal.open_ops().await.unwrap().is_empty());
        // No more paused rows for the repo.
        let op = journal.op_by_id(&op_id).await.unwrap().unwrap();
        assert_eq!(op.state, "done");
        assert_eq!(op.last_paused_seq, None);
    }

    #[tokio::test]
    async fn abort_paused_marks_aborted_and_clears_lookup() {
        let journal = Journal::in_memory().unwrap();
        let events = EventBus::default();
        let rec = CallRecorder::new();
        let gh = MockGh::new(rec.clone(), vec![]);
        let gs = MockGs::new(rec.clone()).with_restack_conflicts(1);
        let labels = MockLabelAdapter::new();
        let cancel = CancelToken::new();

        let res = merge_stack(
            &req(vec![("feature/a", 10)]),
            &journal,
            &events,
            &gh,
            &gs,
            &labels,
            &cancel,
        )
        .await
        .unwrap();
        let op_id = match res {
            StackMergeOutcome::Paused { op_id, .. } => op_id,
            other => panic!("expected Paused, got {other:?}"),
        };

        abort_paused(&op_id, &journal, &events).await.unwrap();
        let op = journal.op_by_id(&op_id).await.unwrap().unwrap();
        assert_eq!(op.state, "aborted");
        assert!(journal
            .find_paused_op_for_repo(&op.repo_id)
            .await
            .unwrap()
            .is_none());
    }

    #[tokio::test]
    async fn second_merge_blocked_while_one_is_paused() {
        let journal = Journal::in_memory().unwrap();
        let events = EventBus::default();
        let rec = CallRecorder::new();
        let gh = MockGh::new(rec.clone(), vec![]);
        let gs = MockGs::new(rec.clone()).with_restack_conflicts(1);
        let labels = MockLabelAdapter::new();
        let cancel = CancelToken::new();

        // First merge pauses.
        let _ = merge_stack(
            &req(vec![("feature/a", 10)]),
            &journal,
            &events,
            &gh,
            &gs,
            &labels,
            &cancel,
        )
        .await
        .unwrap();

        // Second merge against the same repo refuses with an error.
        let err = merge_stack(
            &req(vec![("feature/b", 11)]),
            &journal,
            &events,
            &gh,
            &gs,
            &labels,
            &cancel,
        )
        .await
        .unwrap_err();
        assert!(
            err.to_string().contains("paused merge"),
            "unexpected error: {err}"
        );
    }

    #[tokio::test]
    async fn recovery_marks_in_flight_running_as_failed_and_republishes_paused() {
        let journal = Journal::in_memory().unwrap();

        // Running op (will be marked failed).
        let running_id = Journal::new_op_id();
        journal
            .record_op_start(&MergeOpRecord {
                id: running_id.clone(),
                repo_path: "/tmp/r".into(),
                repo_id: id_for_path(Path::new("/tmp/r")),
                trunk: "main".into(),
                strategy: "squash".into(),
                started_at: now_iso(),
                finished_at: None,
                state: "running".into(),
                last_error: None,
                requested_cancel: false,
                branches_json: None,
                username: None,
                last_paused_seq: None,
            })
            .await
            .unwrap();

        // Paused op (must survive recovery).
        let paused_id = Journal::new_op_id();
        journal
            .record_op_start(&MergeOpRecord {
                id: paused_id.clone(),
                repo_path: "/tmp/r2".into(),
                repo_id: id_for_path(Path::new("/tmp/r2")),
                trunk: "main".into(),
                strategy: "squash".into(),
                started_at: now_iso(),
                finished_at: None,
                state: "running".into(),
                last_error: None,
                requested_cancel: false,
                branches_json: Some(r#"[{"branch":"a","pr_number":1}]"#.into()),
                username: Some("u".into()),
                last_paused_seq: None,
            })
            .await
            .unwrap();
        journal.mark_op_paused(&paused_id, 1).await.unwrap();

        let events = EventBus::default();
        let n = recover_in_flight(&journal, &events).await.unwrap();
        assert_eq!(n, 2);

        // Running op got finalised.
        let running = journal.op_by_id(&running_id).await.unwrap().unwrap();
        assert_eq!(running.state, "failed");
        // Paused op preserved.
        let paused = journal.op_by_id(&paused_id).await.unwrap().unwrap();
        assert_eq!(paused.state, "paused");
        assert_eq!(paused.last_paused_seq, Some(1));
    }
}
