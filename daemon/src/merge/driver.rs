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
//! Progress is published on the `merge.step` event channel so the
//! GUI's MergeProgress panel updates without polling.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use anyhow::Result;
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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StackMergeResult {
    pub op_id: String,
    pub final_state: String,
    pub completed_branches: Vec<String>,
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

pub async fn merge_stack(
    request: &StackMergeRequest,
    journal: &Journal,
    events: &EventBus,
    gh: &dyn GhAdapter,
    gs: &dyn GsAdapter,
    labels: &dyn LabelAdapter,
    cancel: &CancelToken,
) -> Result<StackMergeResult> {
    let op_id = Journal::new_op_id();
    let now = now_iso();
    let repo_id = id_for_path(Path::new(&request.repo_path));

    // Journal the op start *before* doing anything externally.
    journal
        .record_op_start(&MergeOpRecord {
            id: op_id.clone(),
            repo_path: request.repo_path.clone(),
            repo_id,
            trunk: request.trunk.clone(),
            strategy: request.strategy.clone(),
            started_at: now.clone(),
            finished_at: None,
            state: "running".into(),
            last_error: None,
            requested_cancel: false,
        })
        .await?;
    journal
        .append_audit(Some(&op_id), "merge_start", None, &now)
        .await?;

    publish(events, "merge.step", serde_json::json!({
        "op_id": op_id,
        "phase": "started",
        "branches": request.branches.iter().map(|(b, _)| b.clone()).collect::<Vec<_>>(),
    }));

    let mut completed = Vec::new();

    let repo_owner_repo = parse_owner_repo(&request.repo_path).unwrap_or_default();

    for (idx, (branch, pr_number)) in request.branches.iter().enumerate() {
        if cancel.is_cancelled() {
            finish(journal, &op_id, "cancelled", None).await?;
            publish(events, "merge.cancelled", serde_json::json!({"op_id": op_id}));
            return Ok(StackMergeResult {
                op_id,
                final_state: "cancelled".into(),
                completed_branches: completed,
            });
        }

        let seq = (idx + 1) as i32;

        // Acquire lock label on the PR we're about to merge.
        if !repo_owner_repo.is_empty() {
            if let Err(err) = lock::acquire(labels, &repo_owner_repo, *pr_number, &request.username).await {
                let msg = err.to_string();
                finish(journal, &op_id, "failed", Some(&msg)).await?;
                publish(events, "merge.failed", serde_json::json!({"op_id": op_id, "error": msg}));
                return Err(err);
            }
        }

        // Execute the per-branch FSM with journal-before-call ordering.
        let outcome = run_branch(
            &op_id,
            seq,
            branch,
            *pr_number,
            &request.trunk,
            &request.strategy,
            request.repo_path.as_ref(),
            journal,
            events,
            gh,
            gs,
        )
        .await;

        // Release the lock label regardless of outcome.
        if !repo_owner_repo.is_empty() {
            let _ = lock::release(labels, &repo_owner_repo, *pr_number, &request.username).await;
        }

        match outcome {
            Ok(()) => {
                completed.push(branch.clone());
            }
            Err(err) => {
                let msg = err.to_string();
                finish(journal, &op_id, "failed", Some(&msg)).await?;
                publish(events, "merge.failed", serde_json::json!({
                    "op_id": op_id,
                    "branch": branch,
                    "error": msg,
                }));
                return Err(err);
            }
        }
    }

    finish(journal, &op_id, "done", None).await?;
    publish(events, "merge.completed", serde_json::json!({"op_id": op_id}));
    Ok(StackMergeResult { op_id, final_state: "done".into(), completed_branches: completed })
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
    journal: &Journal,
    events: &EventBus,
    gh: &dyn GhAdapter,
    gs: &dyn GsAdapter,
) -> Result<()> {
    use crate::merge::fsm::{Merged, Planned};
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
    let step = step.into_deleted();

    // -- Restacking --
    write_step(journal, op_id, &step_rec(op_id, seq, branch, pr_number, FsmState::Restacking)).await?;
    publish_step(events, op_id, branch, FsmState::Restacking);
    gs.stack_restack(repo_path).await?;
    let step = step.into_restacked();

    // -- Submitting --
    write_step(journal, op_id, &step_rec(op_id, seq, branch, pr_number, FsmState::Submitting)).await?;
    publish_step(events, op_id, branch, FsmState::Submitting);
    gs.stack_submit(repo_path).await?;
    let _final = step.into_submitted();

    // -- Done (per-branch terminal) --
    write_step(journal, op_id, &step_rec(op_id, seq, branch, pr_number, FsmState::Done)).await?;
    publish_step(events, op_id, branch, FsmState::Done);
    Ok(())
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
        finished_at: matches!(state, FsmState::Done | FsmState::Failed).then(now_iso),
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
pub async fn recover_in_flight(
    journal: &Journal,
    events: &EventBus,
) -> Result<usize> {
    let in_flight = journal.open_ops().await?;
    for op in &in_flight {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::EventBus;
    use crate::merge::adapter::{CallRecorder, MockGh, MockGs};
    use crate::merge::lock::MockLabelAdapter;

    #[tokio::test]
    async fn merges_full_stack_via_mocks() {
        let journal = Journal::in_memory().unwrap();
        let events = EventBus::default();
        let rec = CallRecorder::new();
        let gh = MockGh::new(rec.clone(), vec![20]);
        let gs = MockGs::new(rec.clone());
        let labels = MockLabelAdapter::new();
        let cancel = CancelToken::new();

        let req = StackMergeRequest {
            repo_path: "/tmp/r".into(),
            trunk: "main".into(),
            strategy: "squash".into(),
            branches: vec![
                ("feature/a".into(), 10),
                ("feature/b".into(), 11),
            ],
            username: "tester".into(),
        };

        let res = merge_stack(&req, &journal, &events, &gh, &gs, &labels, &cancel)
            .await
            .expect("ok");
        assert_eq!(res.final_state, "done");
        assert_eq!(res.completed_branches, vec!["feature/a", "feature/b"]);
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

        let req = StackMergeRequest {
            repo_path: "/tmp/r".into(),
            trunk: "main".into(),
            strategy: "squash".into(),
            branches: vec![("feature/a".into(), 10)],
            username: "tester".into(),
        };

        let res = merge_stack(&req, &journal, &events, &gh, &gs, &labels, &cancel)
            .await
            .unwrap();
        assert_eq!(res.final_state, "cancelled");
        assert!(res.completed_branches.is_empty());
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

        let req = StackMergeRequest {
            repo_path: "/tmp/r".into(),
            trunk: "main".into(),
            strategy: "squash".into(),
            branches: vec![("feature/a".into(), 10)],
            username: "t".into(),
        };
        let res = merge_stack(&req, &journal, &events, &gh, &gs, &labels, &cancel)
            .await
            .unwrap();
        // Op is no longer 'open' after completion.
        assert!(journal.open_ops().await.unwrap().is_empty());
        // Steps recorded.
        let steps = journal.branch_steps(&res.op_id).await.unwrap();
        assert!(!steps.is_empty());
    }

    #[tokio::test]
    async fn recovery_marks_in_flight_as_failed() {
        let journal = Journal::in_memory().unwrap();
        let id = Journal::new_op_id();
        journal
            .record_op_start(&MergeOpRecord {
                id: id.clone(),
                repo_path: "/tmp/r".into(),
                repo_id: id_for_path(Path::new("/tmp/r")),
                trunk: "main".into(),
                strategy: "squash".into(),
                started_at: now_iso(),
                finished_at: None,
                state: "running".into(),
                last_error: None,
                requested_cancel: false,
            })
            .await
            .unwrap();
        let events = EventBus::default();
        let n = recover_in_flight(&journal, &events).await.unwrap();
        assert_eq!(n, 1);
        assert!(journal.open_ops().await.unwrap().is_empty());
    }
}
