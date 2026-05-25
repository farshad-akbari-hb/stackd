//! Method dispatch — one async function per RPC method.
//!
//! Adding a method = adding a `handle_*` function and one arm to
//! `dispatch`. Keeps the registry obvious at a glance for the spike;
//! we can switch to a derive-macro pattern once we have ~10+ methods.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;
use tokio::sync::broadcast;
use tokio::sync::mpsc;

use super::events::{Event, EventBus};
use super::protocol::{
    BranchCheckoutParams, BranchCommitsParams, BranchCreateParams, BranchOpResultJson,
    BranchSubmitParams, BranchUpDownParams, EventNotification, HistoryListMergesParams,
    HistoryPruneParams, HistoryPruneResult, MergeAbortParams, MergeAbortResult,
    MergeRunHappyPathParams, MergeStartStackParams, Notification, PingResult, PrDiffParams,
    PrPostCommentParams, PrReviewThreadsParams, PrSubmitReviewParams, ReposAddParams,
    ReposRemoveParams, ReposSetActiveParams, ReposSetParams, ReposSetResult,
    RestackContinueResult, RestackResolveParams, RestackResolveResult, RestackStartParams,
    RpcError, SubscribeParams, SubscribeResult,
};
use crate::app::AppState;
use crate::branches::{self, BranchOpResult, RestackScope};
use crate::diff;
use crate::merge;
use crate::repos::persistence::id_for_path;
use crate::restack;
use stackd_shared::{DiffMode, MergeHistoryEntry, MergedPrEntry, ReviewEvent};

static SUBSCRIPTION_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Per-connection state passed to every method handler.
pub struct MethodCtx {
    pub app: Arc<AppState>,
    /// Channel back to the connection writer task. Used by
    /// `subscribe` to push notification frames after the initial
    /// reply.
    pub out_tx: mpsc::Sender<Notification>,
}

impl MethodCtx {
    /// Shortcut to the in-process event bus.
    pub fn events(&self) -> &EventBus {
        &self.app.events
    }
}

pub async fn dispatch(
    method: &str,
    params: Option<Value>,
    ctx: Arc<MethodCtx>,
) -> Result<Value, RpcError> {
    match method {
        "ping" => handle_ping().await,
        "subscribe" => handle_subscribe(params, ctx).await,
        "stack.get" => handle_stack_get(ctx).await,
        "repos.set" => handle_repos_set(params, ctx).await,
        "repos.list" => handle_repos_list(ctx).await,
        "repos.add" => handle_repos_add(params, ctx).await,
        "repos.remove" => handle_repos_remove(params, ctx).await,
        "repos.set_active" => handle_repos_set_active(params, ctx).await,
        "restack.state" => handle_restack_state(ctx).await,
        "restack.resolve" => handle_restack_resolve(params, ctx).await,
        "restack.continue" => handle_restack_continue(ctx).await,
        "merge.run_happy_path" => handle_merge_run_happy_path(params, ctx).await,
        "merge.start_stack" => handle_merge_start_stack(params, ctx).await,
        "merge.abort" => handle_merge_abort(params, ctx).await,
        "pr.diff" => handle_pr_diff(params, ctx).await,
        "pr.review_threads" => handle_pr_review_threads(params, ctx).await,
        "pr.post_comment" => handle_pr_post_comment(params, ctx).await,
        "pr.submit_review" => handle_pr_submit_review(params, ctx).await,
        "branch.create" => handle_branch_create(params, ctx).await,
        "branch.checkout" => handle_branch_checkout(params, ctx).await,
        "branch.up" => handle_branch_up(params, ctx).await,
        "branch.down" => handle_branch_down(params, ctx).await,
        "branch.submit" => handle_branch_submit(params, ctx).await,
        "branch.commits" => handle_branch_commits(params, ctx).await,
        "stack.submit" => handle_stack_submit(ctx).await,
        "restack.start" => handle_restack_start(params, ctx).await,
        "history.list_merges" => handle_history_list_merges(params, ctx).await,
        "history.prune" => handle_history_prune(params, ctx).await,
        other => Err(RpcError::method_not_found(other)),
    }
}

async fn handle_ping() -> Result<Value, RpcError> {
    let server_time_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);

    let result = PingResult {
        server_time_ms,
        daemon_version: env!("CARGO_PKG_VERSION").to_string(),
    };

    serde_json::to_value(result).map_err(|e| RpcError::internal(e.to_string()))
}

async fn handle_subscribe(
    params: Option<Value>,
    ctx: Arc<MethodCtx>,
) -> Result<Value, RpcError> {
    let SubscribeParams { channel } = match params {
        Some(p) => serde_json::from_value(p)
            .map_err(|e| RpcError::invalid_params(format!("subscribe params: {e}")))?,
        None => return Err(RpcError::invalid_params("subscribe requires params")),
    };

    let sub_id = format!("sub-{}", SUBSCRIPTION_COUNTER.fetch_add(1, Ordering::Relaxed));
    let rx = ctx.events().subscribe();
    let out_tx = ctx.out_tx.clone();
    let sub_id_for_task = sub_id.clone();
    let channel_for_task = channel.clone();

    // Spawn the fan-out task. It lives until the connection drops
    // (out_tx is closed) or the broadcast loses too many messages.
    tokio::spawn(forward_events(rx, out_tx, sub_id_for_task, channel_for_task));

    let result = SubscribeResult { subscription_id: sub_id };
    serde_json::to_value(result).map_err(|e| RpcError::internal(e.to_string()))
}

async fn handle_stack_get(ctx: Arc<MethodCtx>) -> Result<Value, RpcError> {
    // UI activity = real activity. Keep the poller at ACTIVE cadence
    // as long as the user is actively looking.
    ctx.app.repos.bump_active_pulse().await;
    let snapshot = ctx.app.repos.active_stack().await;
    serde_json::to_value(snapshot).map_err(|e| RpcError::internal(e.to_string()))
}

async fn handle_repos_list(ctx: Arc<MethodCtx>) -> Result<Value, RpcError> {
    let list = ctx.app.repos.list().await;
    serde_json::to_value(list).map_err(|e| RpcError::internal(e.to_string()))
}

async fn handle_repos_add(
    params: Option<Value>,
    ctx: Arc<MethodCtx>,
) -> Result<Value, RpcError> {
    let ReposAddParams { path } = match params {
        Some(p) => serde_json::from_value(p)
            .map_err(|e| RpcError::invalid_params(format!("repos.add params: {e}")))?,
        None => return Err(RpcError::invalid_params("repos.add requires params")),
    };
    let summary = ctx
        .app
        .repos
        .add(std::path::PathBuf::from(&path))
        .await
        .map_err(|e| RpcError::internal(format!("repos.add: {e}")))?;
    // Make it active right away so subsequent stack.get / restack.*
    // operate on it without an extra IPC round-trip.
    let _ = ctx.app.repos.set_active(&summary.id).await;
    ctx.events().publish(Event {
        channel: "repos.updated".into(),
        data: serde_json::json!({ "added": summary.id.clone() }),
    });
    serde_json::to_value(summary).map_err(|e| RpcError::internal(e.to_string()))
}

async fn handle_repos_remove(
    params: Option<Value>,
    ctx: Arc<MethodCtx>,
) -> Result<Value, RpcError> {
    let ReposRemoveParams { id } = match params {
        Some(p) => serde_json::from_value(p)
            .map_err(|e| RpcError::invalid_params(format!("repos.remove params: {e}")))?,
        None => return Err(RpcError::invalid_params("repos.remove requires params")),
    };
    ctx.app
        .repos
        .remove(&id)
        .await
        .map_err(|e| RpcError::internal(format!("repos.remove: {e}")))?;
    ctx.events().publish(Event {
        channel: "repos.updated".into(),
        data: serde_json::json!({ "removed": id }),
    });
    Ok(serde_json::json!({}))
}

async fn handle_repos_set_active(
    params: Option<Value>,
    ctx: Arc<MethodCtx>,
) -> Result<Value, RpcError> {
    let ReposSetActiveParams { id } = match params {
        Some(p) => serde_json::from_value(p)
            .map_err(|e| RpcError::invalid_params(format!("repos.set_active params: {e}")))?,
        None => return Err(RpcError::invalid_params("repos.set_active requires params")),
    };
    ctx.app
        .repos
        .set_active(&id)
        .await
        .map_err(|e| RpcError::invalid_params(format!("repos.set_active: {e}")))?;
    ctx.events().publish(Event {
        channel: "repos.updated".into(),
        data: serde_json::json!({ "active": id.clone() }),
    });
    Ok(serde_json::json!({}))
}

async fn handle_repos_set(
    params: Option<Value>,
    ctx: Arc<MethodCtx>,
) -> Result<Value, RpcError> {
    // repos.set is the legacy M0 surface — kept so existing IPC clients
    // (and the daemon's own STACKD_REPO bootstrap) still work. New code
    // uses repos.add + repos.set_active.
    let ReposSetParams { path } = match params {
        Some(p) => serde_json::from_value(p)
            .map_err(|e| RpcError::invalid_params(format!("repos.set params: {e}")))?,
        None => return Err(RpcError::invalid_params("repos.set requires params")),
    };
    ctx.app
        .set_active_repo(std::path::PathBuf::from(&path))
        .await
        .map_err(|e| RpcError::internal(format!("set_active_repo: {e}")))?;
    ctx.events().publish(Event {
        channel: "repos.updated".into(),
        data: serde_json::json!({ "set": path.clone() }),
    });
    let result = ReposSetResult { path };
    serde_json::to_value(result).map_err(|e| RpcError::internal(e.to_string()))
}

async fn handle_restack_state(ctx: Arc<MethodCtx>) -> Result<Value, RpcError> {
    let repo = ctx
        .app
        .repos
        .active_path()
        .await
        .ok_or_else(|| RpcError::invalid_params("no active repo; call repos.set first"))?;
    let state = restack::read_state(&repo)
        .await
        .map_err(|e| RpcError::internal(format!("read restack state: {e}")))?;
    serde_json::to_value(state).map_err(|e| RpcError::internal(e.to_string()))
}

async fn handle_restack_resolve(
    params: Option<Value>,
    ctx: Arc<MethodCtx>,
) -> Result<Value, RpcError> {
    let RestackResolveParams { path, content } = match params {
        Some(p) => serde_json::from_value(p)
            .map_err(|e| RpcError::invalid_params(format!("restack.resolve params: {e}")))?,
        None => return Err(RpcError::invalid_params("restack.resolve requires params")),
    };

    let repo = ctx
        .app
        .repos
        .active_path()
        .await
        .ok_or_else(|| RpcError::invalid_params("no active repo; call repos.set first"))?;

    restack::git::write_resolved(&repo, &path, &content)
        .await
        .map_err(|e| RpcError::internal(format!("write resolved: {e}")))?;

    let remaining = restack::git::list_unmerged(&repo)
        .await
        .map_err(|e| RpcError::internal(format!("list unmerged: {e}")))?;

    // Publish restack.updated so any UI subscriber refreshes.
    ctx.events().publish(Event {
        channel: "restack.state".to_string(),
        data: serde_json::json!({
            "remaining_conflicts": remaining.len(),
            "last_resolved_path": path,
        }),
    });

    let result = RestackResolveResult { remaining_conflicts: remaining.len() };
    serde_json::to_value(result).map_err(|e| RpcError::internal(e.to_string()))
}

async fn handle_restack_continue(ctx: Arc<MethodCtx>) -> Result<Value, RpcError> {
    let repo = ctx
        .app
        .repos
        .active_path()
        .await
        .ok_or_else(|| RpcError::invalid_params("no active repo; call repos.set first"))?;
    let (exit_code, stderr) = restack::git::gs_continue(&repo)
        .await
        .map_err(|e| RpcError::internal(format!("gs continue: {e}")))?;

    // Re-check rebase state after the continue. Three outcomes:
    //   1. exit 0 + !in_rebase + no unmerged → conflict cleared. If a
    //      stack-merge op is parked for this repo, spawn its resume.
    //   2. exit 0 but still in rebase / unmerged → next file
    //      conflicted; republish merge.conflict_paused for the parked
    //      op so the UI doesn't think we're done.
    //   3. exit != 0 → some other error; surface it to the caller.
    let still_in_rebase = restack::git::in_rebase(&repo).await;
    let unmerged = restack::git::list_unmerged(&repo)
        .await
        .map_err(|e| RpcError::internal(format!("list unmerged: {e}")))?;

    let repo_id = id_for_path(&repo);
    let mut resumed_op: Option<String> = None;

    if exit_code == 0 && !still_in_rebase && unmerged.is_empty() {
        // Conflict fully cleared. If a paused stack-merge is waiting
        // on us, fire its resume in a detached task so the IPC reply
        // returns immediately and the resume's own events stream
        // through the same `merge.*` channels the GUI is subscribed
        // to.
        if let Some(op) = ctx
            .app
            .journal
            .find_paused_op_for_repo(&repo_id)
            .await
            .map_err(|e| RpcError::internal(format!("find paused op: {e}")))?
        {
            resumed_op = Some(op.id.clone());
            let app = ctx.app.clone();
            tokio::spawn(async move {
                let gh = merge::RealGh;
                let gs = merge::RealGs;
                let cancel = merge::CancelToken::new();
                if let Err(err) = merge::resume_paused(
                    &op.id,
                    &app.journal,
                    &app.events,
                    &gh,
                    &gs,
                    &*app.label_adapter,
                    &cancel,
                )
                .await
                {
                    tracing::error!(op = %op.id, ?err, "resume_paused failed");
                    app.events.publish(Event {
                        channel: "merge.failed".into(),
                        data: serde_json::json!({
                            "op_id": op.id,
                            "error": err.to_string(),
                            "phase": "resume",
                        }),
                    });
                }
            });
        }
    } else if still_in_rebase || !unmerged.is_empty() {
        // Next file conflicted. If a paused op exists, keep the UI in
        // the conflict view by re-emitting the pause event with the
        // updated remaining-file count.
        if let Some(op) = ctx
            .app
            .journal
            .find_paused_op_for_repo(&repo_id)
            .await
            .map_err(|e| RpcError::internal(format!("find paused op: {e}")))?
        {
            ctx.events().publish(Event {
                channel: "merge.conflict_paused".into(),
                data: serde_json::json!({
                    "op_id": op.id,
                    "seq": op.last_paused_seq,
                    "remaining_unmerged": unmerged.len(),
                    "continuing": true,
                }),
            });
        }
    }

    ctx.events().publish(Event {
        channel: "restack.state".to_string(),
        data: serde_json::json!({
            "continue_exit_code": exit_code,
            "in_rebase": still_in_rebase,
            "remaining_unmerged": unmerged.len(),
        }),
    });

    let result = RestackContinueResult {
        exit_code,
        stderr,
        resumed_merge_op: resumed_op,
    };
    serde_json::to_value(result).map_err(|e| RpcError::internal(e.to_string()))
}

async fn handle_merge_abort(
    params: Option<Value>,
    ctx: Arc<MethodCtx>,
) -> Result<Value, RpcError> {
    let MergeAbortParams { op_id } = match params {
        Some(p) => serde_json::from_value(p)
            .map_err(|e| RpcError::invalid_params(format!("merge.abort params: {e}")))?,
        None => return Err(RpcError::invalid_params("merge.abort requires params")),
    };
    merge::abort_paused(&op_id, &ctx.app.journal, &ctx.app.events)
        .await
        .map_err(|e| RpcError::internal(format!("merge.abort: {e}")))?;
    let result = MergeAbortResult { aborted: true };
    serde_json::to_value(result).map_err(|e| RpcError::internal(e.to_string()))
}

async fn handle_merge_run_happy_path(
    params: Option<Value>,
    ctx: Arc<MethodCtx>,
) -> Result<Value, RpcError> {
    let p: MergeRunHappyPathParams = match params {
        Some(p) => serde_json::from_value(p)
            .map_err(|e| RpcError::invalid_params(format!("merge.run_happy_path params: {e}")))?,
        None => return Err(RpcError::invalid_params("merge.run_happy_path requires params")),
    };

    let repo = ctx
        .app
        .repos
        .active_path()
        .await
        .ok_or_else(|| RpcError::invalid_params("no active repo; call repos.set first"))?;

    let request = merge::MergeRequest {
        bottom_pr_number: p.bottom_pr_number,
        bottom_branch: p.bottom_branch,
        trunk: p.trunk,
        strategy: p.strategy,
    };

    let result = if p.use_mock {
        // Spike path: drive the orchestrator with mocks. Returns the
        // call log alongside the report so the UI can show what
        // would have been called.
        let rec = merge::CallRecorder::new();
        let gh = merge::MockGh::new(rec.clone(), p.mock_dependents.clone());
        let gs = merge::MockGs::new(rec.clone());
        let report = merge::run_happy_path(&repo, &request, &gh, &gs)
            .await
            .map_err(|e| RpcError::internal(format!("merge: {e}")))?;
        serde_json::json!({
            "mode": "mock",
            "report": report,
            "calls": rec.snapshot(),
        })
    } else {
        // Real path. Day 5 supports it but expects authenticated gh +
        // an actual remote — see IMPLEMENTATION-PLAN.md §2 Day 5.
        let gh = merge::RealGh;
        let gs = merge::RealGs;
        let report = merge::run_happy_path(&repo, &request, &gh, &gs)
            .await
            .map_err(|e| RpcError::internal(format!("merge: {e}")))?;
        serde_json::json!({
            "mode": "real",
            "report": report,
        })
    };

    ctx.events().publish(Event {
        channel: "merge.completed".into(),
        data: serde_json::json!({
            "pr": p.bottom_pr_number,
            "use_mock": p.use_mock,
        }),
    });

    Ok(result)
}

async fn handle_merge_start_stack(
    params: Option<Value>,
    ctx: Arc<MethodCtx>,
) -> Result<Value, RpcError> {
    let p: MergeStartStackParams = match params {
        Some(p) => serde_json::from_value(p)
            .map_err(|e| RpcError::invalid_params(format!("merge.start_stack params: {e}")))?,
        None => return Err(RpcError::invalid_params("merge.start_stack requires params")),
    };
    let repo = ctx
        .app
        .repos
        .active_path()
        .await
        .ok_or_else(|| RpcError::invalid_params("no active repo"))?;

    let username = p
        .username
        .unwrap_or_else(|| std::env::var("USER").unwrap_or_else(|_| "stackd-user".into()));

    let request = merge::StackMergeRequest {
        repo_path: repo.to_string_lossy().into_owned(),
        trunk: p.trunk,
        strategy: p.strategy,
        username,
        branches: p
            .branches
            .into_iter()
            .map(|b| (b.branch, b.pr_number))
            .collect(),
    };

    let cancel = merge::CancelToken::new();

    let result = if p.use_mock {
        let rec = merge::CallRecorder::new();
        let gh = merge::MockGh::new(rec.clone(), p.mock_dependents.clone());
        let gs = merge::MockGs::new(rec.clone());
        let r = merge::merge_stack(
            &request,
            &ctx.app.journal,
            &ctx.app.events,
            &gh,
            &gs,
            &*ctx.app.label_adapter,
            &cancel,
        )
        .await
        .map_err(|e| RpcError::internal(format!("merge_stack: {e}")))?;
        serde_json::json!({
            "mode": "mock",
            "result": r,
            "calls": rec.snapshot(),
        })
    } else {
        let gh = merge::RealGh;
        let gs = merge::RealGs;
        let r = merge::merge_stack(
            &request,
            &ctx.app.journal,
            &ctx.app.events,
            &gh,
            &gs,
            &*ctx.app.label_adapter,
            &cancel,
        )
        .await
        .map_err(|e| RpcError::internal(format!("merge_stack: {e}")))?;
        serde_json::json!({ "mode": "real", "result": r })
    };

    Ok(result)
}

async fn handle_pr_review_threads(
    params: Option<Value>,
    ctx: Arc<MethodCtx>,
) -> Result<Value, RpcError> {
    let p: PrReviewThreadsParams = match params {
        Some(p) => serde_json::from_value(p)
            .map_err(|e| RpcError::invalid_params(format!("pr.review_threads params: {e}")))?,
        None => return Err(RpcError::invalid_params("pr.review_threads requires params")),
    };
    let threads = ctx
        .app
        .reviews
        .list_threads(&p.owner, &p.repo, p.pr_number)
        .await
        .map_err(|e| RpcError::internal(format!("list_threads: {e}")))?;
    serde_json::to_value(threads).map_err(|e| RpcError::internal(e.to_string()))
}

async fn handle_pr_post_comment(
    params: Option<Value>,
    ctx: Arc<MethodCtx>,
) -> Result<Value, RpcError> {
    let p: PrPostCommentParams = match params {
        Some(p) => serde_json::from_value(p)
            .map_err(|e| RpcError::invalid_params(format!("pr.post_comment params: {e}")))?,
        None => return Err(RpcError::invalid_params("pr.post_comment requires params")),
    };
    let comment = ctx
        .app
        .reviews
        .post_comment(&p.owner, &p.repo, p.pr_number, &p.file_path, p.line, &p.body)
        .await
        .map_err(|e| RpcError::internal(format!("post_comment: {e}")))?;
    ctx.events().publish(Event {
        channel: "reviews.updated".into(),
        data: serde_json::json!({ "pr": p.pr_number }),
    });
    serde_json::to_value(comment).map_err(|e| RpcError::internal(e.to_string()))
}

async fn handle_pr_submit_review(
    params: Option<Value>,
    ctx: Arc<MethodCtx>,
) -> Result<Value, RpcError> {
    let p: PrSubmitReviewParams = match params {
        Some(p) => serde_json::from_value(p)
            .map_err(|e| RpcError::invalid_params(format!("pr.submit_review params: {e}")))?,
        None => return Err(RpcError::invalid_params("pr.submit_review requires params")),
    };
    let event = match p.event.as_str() {
        "approve" => ReviewEvent::Approve,
        "request_changes" => ReviewEvent::RequestChanges,
        "comment" => ReviewEvent::Comment,
        other => return Err(RpcError::invalid_params(format!("unknown event: {other}"))),
    };
    ctx.app
        .reviews
        .submit_review(
            &p.owner,
            &p.repo,
            p.pr_number,
            event,
            p.body.as_deref(),
            p.comments,
        )
        .await
        .map_err(|e| RpcError::internal(format!("submit_review: {e}")))?;
    ctx.events().publish(Event {
        channel: "reviews.updated".into(),
        data: serde_json::json!({ "pr": p.pr_number, "event": p.event }),
    });
    Ok(serde_json::json!({}))
}

fn to_result_json(r: BranchOpResult) -> BranchOpResultJson {
    BranchOpResultJson { exit_code: r.exit_code, stdout: r.stdout, stderr: r.stderr }
}

async fn active_repo(ctx: &Arc<MethodCtx>) -> Result<std::path::PathBuf, RpcError> {
    ctx.app
        .repos
        .active_path()
        .await
        .ok_or_else(|| RpcError::invalid_params("no active repo"))
}

async fn handle_branch_create(
    params: Option<Value>,
    ctx: Arc<MethodCtx>,
) -> Result<Value, RpcError> {
    let p: BranchCreateParams = serde_json::from_value(params.unwrap_or_default())
        .map_err(|e| RpcError::invalid_params(format!("branch.create params: {e}")))?;
    let repo = active_repo(&ctx).await?;
    let r = branches::branch_create(&repo, &p.name, p.target.as_deref(), p.message.as_deref())
        .await
        .map_err(|e| RpcError::internal(e.to_string()))?;
    serde_json::to_value(to_result_json(r)).map_err(|e| RpcError::internal(e.to_string()))
}

async fn handle_branch_checkout(
    params: Option<Value>,
    ctx: Arc<MethodCtx>,
) -> Result<Value, RpcError> {
    let p: BranchCheckoutParams = serde_json::from_value(params.unwrap_or_default())
        .map_err(|e| RpcError::invalid_params(format!("branch.checkout params: {e}")))?;
    let repo = active_repo(&ctx).await?;
    let r = branches::branch_checkout(&repo, &p.name)
        .await
        .map_err(|e| RpcError::internal(e.to_string()))?;
    serde_json::to_value(to_result_json(r)).map_err(|e| RpcError::internal(e.to_string()))
}

async fn handle_branch_up(
    params: Option<Value>,
    ctx: Arc<MethodCtx>,
) -> Result<Value, RpcError> {
    let p: BranchUpDownParams = serde_json::from_value(params.unwrap_or_default())
        .map_err(|e| RpcError::invalid_params(format!("branch.up params: {e}")))?;
    let repo = active_repo(&ctx).await?;
    let r = branches::up(&repo, p.count)
        .await
        .map_err(|e| RpcError::internal(e.to_string()))?;
    serde_json::to_value(to_result_json(r)).map_err(|e| RpcError::internal(e.to_string()))
}

async fn handle_branch_down(
    params: Option<Value>,
    ctx: Arc<MethodCtx>,
) -> Result<Value, RpcError> {
    let p: BranchUpDownParams = serde_json::from_value(params.unwrap_or_default())
        .map_err(|e| RpcError::invalid_params(format!("branch.down params: {e}")))?;
    let repo = active_repo(&ctx).await?;
    let r = branches::down(&repo, p.count)
        .await
        .map_err(|e| RpcError::internal(e.to_string()))?;
    serde_json::to_value(to_result_json(r)).map_err(|e| RpcError::internal(e.to_string()))
}

async fn handle_branch_submit(
    params: Option<Value>,
    ctx: Arc<MethodCtx>,
) -> Result<Value, RpcError> {
    let p: BranchSubmitParams = serde_json::from_value(params.unwrap_or_default())
        .map_err(|e| RpcError::invalid_params(format!("branch.submit params: {e}")))?;
    let repo = active_repo(&ctx).await?;
    let r = branches::branch_submit(&repo, p.name.as_deref())
        .await
        .map_err(|e| RpcError::internal(e.to_string()))?;
    serde_json::to_value(to_result_json(r)).map_err(|e| RpcError::internal(e.to_string()))
}

async fn handle_stack_submit(ctx: Arc<MethodCtx>) -> Result<Value, RpcError> {
    let repo = active_repo(&ctx).await?;
    let r = branches::stack_submit(&repo)
        .await
        .map_err(|e| RpcError::internal(e.to_string()))?;
    serde_json::to_value(to_result_json(r)).map_err(|e| RpcError::internal(e.to_string()))
}

async fn handle_restack_start(
    params: Option<Value>,
    ctx: Arc<MethodCtx>,
) -> Result<Value, RpcError> {
    let p: RestackStartParams = serde_json::from_value(params.unwrap_or_default())
        .map_err(|e| RpcError::invalid_params(format!("restack.start params: {e}")))?;
    let repo = active_repo(&ctx).await?;
    let scope = match p.scope.as_str() {
        "branch" => RestackScope::Branch(
            p.name
                .ok_or_else(|| RpcError::invalid_params("branch scope needs a name"))?,
        ),
        "stack" => RestackScope::Stack,
        other => return Err(RpcError::invalid_params(format!("unknown scope: {other}"))),
    };
    // restack may exit non-zero on conflict — that's expected. Surface
    // the captured stderr so the UI can show the conflict count.
    let r = branches::restack(&repo, scope).await;
    let resp = match r {
        Ok(r) => to_result_json(r),
        Err(err) => BranchOpResultJson {
            exit_code: 1,
            stdout: String::new(),
            stderr: err.to_string(),
        },
    };
    ctx.events().publish(Event {
        channel: "restack.state".into(),
        data: serde_json::json!({ "exit_code": resp.exit_code }),
    });
    serde_json::to_value(resp).map_err(|e| RpcError::internal(e.to_string()))
}

async fn handle_branch_commits(
    params: Option<Value>,
    ctx: Arc<MethodCtx>,
) -> Result<Value, RpcError> {
    let BranchCommitsParams { branch, parent } = match params {
        Some(p) => serde_json::from_value(p)
            .map_err(|e| RpcError::invalid_params(format!("branch.commits params: {e}")))?,
        None => return Err(RpcError::invalid_params("branch.commits requires params")),
    };
    let repo = ctx
        .app
        .repos
        .active_path()
        .await
        .ok_or_else(|| RpcError::invalid_params("no active repo"))?;
    let commits = branches::branch_commits(&repo, &branch, &parent)
        .await
        .map_err(|e| RpcError::internal(format!("branch_commits: {e}")))?;
    serde_json::to_value(commits).map_err(|e| RpcError::internal(e.to_string()))
}

async fn handle_pr_diff(
    params: Option<Value>,
    ctx: Arc<MethodCtx>,
) -> Result<Value, RpcError> {
    let PrDiffParams { branch, against, mode } = match params {
        Some(p) => serde_json::from_value(p)
            .map_err(|e| RpcError::invalid_params(format!("pr.diff params: {e}")))?,
        None => return Err(RpcError::invalid_params("pr.diff requires params")),
    };
    let mode = match mode.as_str() {
        "vs_parent" => DiffMode::VsParent,
        "cumulative" => DiffMode::Cumulative,
        other => return Err(RpcError::invalid_params(format!("unknown mode: {other}"))),
    };
    let repo = ctx
        .app
        .repos
        .active_path()
        .await
        .ok_or_else(|| RpcError::invalid_params("no active repo"))?;
    let diffs = diff::compute_diff(&repo, &branch, &against, mode)
        .await
        .map_err(|e| RpcError::internal(format!("compute_diff: {e}")))?;
    serde_json::to_value(diffs).map_err(|e| RpcError::internal(e.to_string()))
}

/// Server-side cap so a chatty client can't pull megabytes of history
/// in one call. 200 is well above any realistic "show me my last few"
/// page; pagination via `offset` is available for deeper digs.
const HISTORY_MAX_LIMIT: u32 = 200;
const HISTORY_DEFAULT_LIMIT: u32 = 50;

async fn handle_history_list_merges(
    params: Option<Value>,
    ctx: Arc<MethodCtx>,
) -> Result<Value, RpcError> {
    let p: HistoryListMergesParams = match params {
        Some(p) => serde_json::from_value(p)
            .map_err(|e| RpcError::invalid_params(format!("history.list_merges params: {e}")))?,
        None => HistoryListMergesParams { repo_id: None, limit: None, offset: None },
    };

    let repo_id = match p.repo_id {
        Some(id) if !id.is_empty() => id,
        _ => match ctx.app.repos.active_path().await {
            Some(path) => id_for_path(&path),
            None => return Ok(serde_json::json!([])),
        },
    };

    let limit = p.limit.unwrap_or(HISTORY_DEFAULT_LIMIT).min(HISTORY_MAX_LIMIT);
    let offset = p.offset.unwrap_or(0);

    let rows = ctx
        .app
        .journal
        .list_merge_history(&repo_id, limit, offset)
        .await
        .map_err(|e| RpcError::internal(format!("list_merge_history: {e}")))?;

    let entries: Vec<MergeHistoryEntry> = rows
        .into_iter()
        .map(|r| MergeHistoryEntry {
            id: r.id,
            repo_id: r.repo_id,
            repo_path: r.repo_path,
            trunk: r.trunk,
            strategy: r.strategy,
            started_at: r.started_at,
            finished_at: r.finished_at,
            state: r.state,
            last_error: r.last_error,
            prs: r
                .prs
                .into_iter()
                .map(|pr| MergedPrEntry {
                    seq: pr.seq,
                    branch: pr.branch,
                    pr_number: pr.pr_number,
                    finished_at: pr.finished_at,
                })
                .collect(),
        })
        .collect();

    serde_json::to_value(entries).map_err(|e| RpcError::internal(e.to_string()))
}

async fn handle_history_prune(
    params: Option<Value>,
    ctx: Arc<MethodCtx>,
) -> Result<Value, RpcError> {
    let HistoryPruneParams { before_iso } = match params {
        Some(p) => serde_json::from_value(p)
            .map_err(|e| RpcError::invalid_params(format!("history.prune params: {e}")))?,
        None => return Err(RpcError::invalid_params("history.prune requires params")),
    };

    let deleted = ctx
        .app
        .journal
        .prune_history(&before_iso)
        .await
        .map_err(|e| RpcError::internal(format!("prune_history: {e}")))?;

    let result = HistoryPruneResult { deleted };
    serde_json::to_value(result).map_err(|e| RpcError::internal(e.to_string()))
}

/// Pumps events from the broadcast bus to the connection writer.
/// Filters by channel — only deliver matching events for this sub.
async fn forward_events(
    mut rx: broadcast::Receiver<Event>,
    out_tx: mpsc::Sender<Notification>,
    subscription_id: String,
    channel: String,
) {
    loop {
        match rx.recv().await {
            Ok(event) if event.channel == channel => {
                let payload = EventNotification {
                    subscription_id: subscription_id.clone(),
                    channel: event.channel,
                    data: event.data,
                };
                let value = match serde_json::to_value(payload) {
                    Ok(v) => v,
                    Err(err) => {
                        tracing::warn!(?err, "failed to serialize event");
                        continue;
                    }
                };
                let notif = Notification::new("event", value);
                if out_tx.send(notif).await.is_err() {
                    // connection writer is gone; subscription ends.
                    tracing::debug!(%subscription_id, "subscriber gone, ending forward task");
                    return;
                }
            }
            Ok(_) => {
                // event was for a different channel; ignore.
            }
            Err(broadcast::error::RecvError::Lagged(n)) => {
                tracing::warn!(%subscription_id, lagged = n, "broadcast lagged; subscriber dropping events");
            }
            Err(broadcast::error::RecvError::Closed) => {
                tracing::debug!(%subscription_id, "broadcast closed; ending forward task");
                return;
            }
        }
    }
}
