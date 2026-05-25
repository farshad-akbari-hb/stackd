//! Method dispatch — one async function per RPC method.
//!
//! Adding a method = adding a `handle_*` function and one arm to
//! `dispatch`. Keeps the registry obvious at a glance for the spike;
//! we can switch to a derive-macro pattern once we have ~10+ methods.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;
use tokio::sync::broadcast;
use tokio::sync::mpsc;

use super::events::{Event, EventBus};
use super::protocol::{
    EventNotification, Notification, PingResult, ReposSetParams, ReposSetResult,
    RestackContinueResult, RestackResolveParams, RestackResolveResult, RpcError, SubscribeParams,
    SubscribeResult,
};
use crate::app::AppState;
use crate::restack;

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
        "restack.state" => handle_restack_state(ctx).await,
        "restack.resolve" => handle_restack_resolve(params, ctx).await,
        "restack.continue" => handle_restack_continue(ctx).await,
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
    let snapshot = ctx.app.stack.snapshot().await;
    serde_json::to_value(snapshot).map_err(|e| RpcError::internal(e.to_string()))
}

async fn handle_repos_set(
    params: Option<Value>,
    ctx: Arc<MethodCtx>,
) -> Result<Value, RpcError> {
    let ReposSetParams { path } = match params {
        Some(p) => serde_json::from_value(p)
            .map_err(|e| RpcError::invalid_params(format!("repos.set params: {e}")))?,
        None => return Err(RpcError::invalid_params("repos.set requires params")),
    };
    let pb = PathBuf::from(&path);
    ctx.app
        .set_active_repo(pb.clone())
        .await
        .map_err(|e| RpcError::internal(format!("set_active_repo: {e}")))?;
    let result = ReposSetResult { path };
    serde_json::to_value(result).map_err(|e| RpcError::internal(e.to_string()))
}

async fn handle_restack_state(ctx: Arc<MethodCtx>) -> Result<Value, RpcError> {
    let repo = ctx
        .app
        .stack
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
        .stack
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
        .stack
        .active_path()
        .await
        .ok_or_else(|| RpcError::invalid_params("no active repo; call repos.set first"))?;
    let (exit_code, stderr) = restack::git::gs_continue(&repo)
        .await
        .map_err(|e| RpcError::internal(format!("gs continue: {e}")))?;

    ctx.events().publish(Event {
        channel: "restack.state".to_string(),
        data: serde_json::json!({
            "continue_exit_code": exit_code,
        }),
    });

    let result = RestackContinueResult { exit_code, stderr };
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
