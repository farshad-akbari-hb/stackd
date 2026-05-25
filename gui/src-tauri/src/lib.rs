//! Tauri shell entry point.
//!
//! Owns:
//!   - the `DaemonClient` that holds the live Unix-socket connection
//!   - Tauri commands (`daemon_status`, `daemon_ping`, `daemon_subscribe`)
//!     that the React side `invoke()`s
//!   - Tauri events bubbled up to the frontend:
//!       daemon://status  — payload: { status: "connected" | ... }
//!       daemon://event   — payload: { subscription_id, channel, data }
//!
//! The thin Tauri layer just translates between the React `invoke()`
//! contract and the daemon's NDJSON-over-Unix-socket contract.

mod daemon_client;
mod paths;

use std::sync::Arc;

use daemon_client::{DaemonClient, DaemonStatus, EventPayload};
use serde_json::Value;
use tauri::{Emitter, Manager, State};

const EVT_STATUS: &str = "daemon://status";
const EVT_EVENT: &str = "daemon://event";

#[tauri::command]
async fn daemon_status(state: State<'_, DaemonClient>) -> Result<DaemonStatus, String> {
    Ok(state.status().await)
}

#[tauri::command]
async fn daemon_ping(state: State<'_, DaemonClient>) -> Result<Value, String> {
    state.call("ping", None).await
}

#[tauri::command]
async fn daemon_subscribe(
    channel: String,
    state: State<'_, DaemonClient>,
) -> Result<Value, String> {
    let params = serde_json::json!({ "channel": channel });
    state.call("subscribe", Some(params)).await
}

#[tauri::command]
async fn stack_get(state: State<'_, DaemonClient>) -> Result<Value, String> {
    state.call("stack.get", None).await
}

#[tauri::command]
async fn repos_set(path: String, state: State<'_, DaemonClient>) -> Result<Value, String> {
    let params = serde_json::json!({ "path": path });
    state.call("repos.set", Some(params)).await
}

#[tauri::command]
async fn repos_list(state: State<'_, DaemonClient>) -> Result<Value, String> {
    state.call("repos.list", None).await
}

#[tauri::command]
async fn repos_add(path: String, state: State<'_, DaemonClient>) -> Result<Value, String> {
    let params = serde_json::json!({ "path": path });
    state.call("repos.add", Some(params)).await
}

#[tauri::command]
async fn repos_remove(id: String, state: State<'_, DaemonClient>) -> Result<Value, String> {
    let params = serde_json::json!({ "id": id });
    state.call("repos.remove", Some(params)).await
}

#[tauri::command]
async fn repos_set_active(id: String, state: State<'_, DaemonClient>) -> Result<Value, String> {
    let params = serde_json::json!({ "id": id });
    state.call("repos.set_active", Some(params)).await
}

#[tauri::command]
async fn restack_state(state: State<'_, DaemonClient>) -> Result<Value, String> {
    state.call("restack.state", None).await
}

#[tauri::command]
async fn restack_resolve(
    path: String,
    content: String,
    state: State<'_, DaemonClient>,
) -> Result<Value, String> {
    let params = serde_json::json!({ "path": path, "content": content });
    state.call("restack.resolve", Some(params)).await
}

#[tauri::command]
async fn restack_continue(state: State<'_, DaemonClient>) -> Result<Value, String> {
    state.call("restack.continue", None).await
}

#[tauri::command]
async fn branch_create(
    name: String,
    target: Option<String>,
    message: Option<String>,
    state: State<'_, DaemonClient>,
) -> Result<Value, String> {
    let params = serde_json::json!({ "name": name, "target": target, "message": message });
    state.call("branch.create", Some(params)).await
}

#[tauri::command]
async fn branch_checkout(name: String, state: State<'_, DaemonClient>) -> Result<Value, String> {
    state.call("branch.checkout", Some(serde_json::json!({ "name": name }))).await
}

#[tauri::command]
async fn branch_submit(
    name: Option<String>,
    state: State<'_, DaemonClient>,
) -> Result<Value, String> {
    state.call("branch.submit", Some(serde_json::json!({ "name": name }))).await
}

#[tauri::command]
async fn stack_submit(state: State<'_, DaemonClient>) -> Result<Value, String> {
    state.call("stack.submit", None).await
}

#[tauri::command]
async fn restack_start(
    scope: String,
    name: Option<String>,
    state: State<'_, DaemonClient>,
) -> Result<Value, String> {
    state
        .call("restack.start", Some(serde_json::json!({ "scope": scope, "name": name })))
        .await
}

#[tauri::command]
async fn pr_review_threads(
    owner: String,
    repo: String,
    pr_number: u32,
    state: State<'_, DaemonClient>,
) -> Result<Value, String> {
    let params = serde_json::json!({ "owner": owner, "repo": repo, "pr_number": pr_number });
    state.call("pr.review_threads", Some(params)).await
}

#[tauri::command]
async fn pr_post_comment(
    owner: String,
    repo: String,
    pr_number: u32,
    file_path: String,
    line: u32,
    body: String,
    state: State<'_, DaemonClient>,
) -> Result<Value, String> {
    let params = serde_json::json!({
        "owner": owner, "repo": repo, "pr_number": pr_number,
        "file_path": file_path, "line": line, "body": body,
    });
    state.call("pr.post_comment", Some(params)).await
}

#[tauri::command]
async fn pr_submit_review(
    owner: String,
    repo: String,
    pr_number: u32,
    event: String,
    body: Option<String>,
    // Optional bundled inline comments (Phase A: shape mirrors
    // shared::DraftComment — path/line/side/body). Empty array gives
    // a verdict-only review.
    #[allow(non_snake_case)] comments: Option<Vec<serde_json::Value>>,
    state: State<'_, DaemonClient>,
) -> Result<Value, String> {
    let params = serde_json::json!({
        "owner": owner, "repo": repo, "pr_number": pr_number,
        "event": event, "body": body,
        "comments": comments.unwrap_or_default(),
    });
    state.call("pr.submit_review", Some(params)).await
}

#[tauri::command]
async fn merge_start_stack(
    branches: Vec<serde_json::Value>,
    trunk: String,
    strategy: String,
    use_mock: bool,
    mock_dependents: Vec<u32>,
    state: State<'_, DaemonClient>,
) -> Result<Value, String> {
    let params = serde_json::json!({
        "branches": branches,
        "trunk": trunk,
        "strategy": strategy,
        "use_mock": use_mock,
        "mock_dependents": mock_dependents,
    });
    state.call("merge.start_stack", Some(params)).await
}

#[tauri::command]
async fn merge_abort(op_id: String, state: State<'_, DaemonClient>) -> Result<Value, String> {
    state
        .call("merge.abort", Some(serde_json::json!({ "op_id": op_id })))
        .await
}

#[tauri::command]
async fn pr_diff(
    branch: String,
    against: String,
    mode: String,
    state: State<'_, DaemonClient>,
) -> Result<Value, String> {
    let params = serde_json::json!({
        "branch": branch,
        "against": against,
        "mode": mode,
    });
    state.call("pr.diff", Some(params)).await
}

#[tauri::command]
async fn branch_commits(
    branch: String,
    parent: String,
    state: State<'_, DaemonClient>,
) -> Result<Value, String> {
    let params = serde_json::json!({
        "branch": branch,
        "parent": parent,
    });
    state.call("branch.commits", Some(params)).await
}

#[tauri::command]
async fn merge_run_happy_path(
    bottom_pr_number: u32,
    bottom_branch: String,
    trunk: String,
    strategy: String,
    use_mock: bool,
    mock_dependents: Vec<u32>,
    state: State<'_, DaemonClient>,
) -> Result<Value, String> {
    let params = serde_json::json!({
        "bottom_pr_number": bottom_pr_number,
        "bottom_branch": bottom_branch,
        "trunk": trunk,
        "strategy": strategy,
        "use_mock": use_mock,
        "mock_dependents": mock_dependents,
    });
    state.call("merge.run_happy_path", Some(params)).await
}

#[tauri::command]
async fn history_list_merges(
    repo_id: Option<String>,
    limit: Option<u32>,
    offset: Option<u32>,
    state: State<'_, DaemonClient>,
) -> Result<Value, String> {
    let params = serde_json::json!({
        "repo_id": repo_id,
        "limit": limit,
        "offset": offset,
    });
    state.call("history.list_merges", Some(params)).await
}

#[tauri::command]
async fn history_prune(
    before_iso: String,
    state: State<'_, DaemonClient>,
) -> Result<Value, String> {
    let params = serde_json::json!({ "before_iso": before_iso });
    state.call("history.prune", Some(params)).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            // Single shared handle. Tauri emits events globally via
            // app_handle; each callback clones what it needs.
            let app_handle = app.handle().clone();

            let socket_path = paths::socket_path()
                .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;

            let event_handle = app_handle.clone();
            let on_event = Arc::new(move |payload: EventPayload| {
                if let Err(err) = event_handle.emit(EVT_EVENT, payload) {
                    tracing::warn!(?err, "emit daemon event failed");
                }
            });

            let status_handle = app_handle.clone();
            let on_status = Arc::new(move |status: DaemonStatus| {
                if let Err(err) = status_handle.emit(EVT_STATUS, status) {
                    tracing::warn!(?err, "emit daemon status failed");
                }
            });

            let client = DaemonClient::spawn(socket_path, on_event, on_status);
            app.manage(client);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            daemon_status,
            daemon_ping,
            daemon_subscribe,
            stack_get,
            repos_set,
            repos_list,
            repos_add,
            repos_remove,
            repos_set_active,
            restack_state,
            restack_resolve,
            restack_continue,
            merge_run_happy_path,
            merge_start_stack,
            merge_abort,
            pr_diff,
            branch_commits,
            pr_review_threads,
            pr_post_comment,
            pr_submit_review,
            branch_create,
            branch_checkout,
            branch_submit,
            stack_submit,
            restack_start,
            history_list_merges,
            history_prune
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
