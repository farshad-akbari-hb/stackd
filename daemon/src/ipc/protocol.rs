//! Wire protocol for daemon ↔ shell IPC.
//!
//! Framing: newline-delimited JSON (NDJSON) over a Unix socket. One
//! JSON value per line; lines never contain literal `\n`.
//!
//! Message shape mirrors JSON-RPC 2.0 but is intentionally minimal —
//! we hand-roll for the M0 spike. Migration to jsonrpsee is tracked in
//! IMPLEMENTATION-PLAN.md §12 / M0-RESULTS.md.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A request from the shell to the daemon.
///
/// `id == None` means the message is a notification (no response
/// expected). We currently always use ids, but keep the field optional
/// so client implementations can omit it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Request {
    pub jsonrpc: String,
    pub method: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<u64>,
}

/// A response to a `Request`. Either `result` or `error` is present.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Response {
    pub jsonrpc: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcError>,
    pub id: Option<u64>,
}

/// A server-initiated notification (no response expected).
///
/// Used for subscription deliveries: `method = "event"`, params carry
/// `{ subscription_id, data }`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Notification {
    pub jsonrpc: String,
    pub method: String,
    pub params: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcError {
    pub code: i32,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl RpcError {
    pub fn method_not_found(method: &str) -> Self {
        Self {
            code: -32601,
            message: format!("Method not found: {method}"),
            data: None,
        }
    }

    pub fn invalid_params(msg: impl Into<String>) -> Self {
        Self {
            code: -32602,
            message: msg.into(),
            data: None,
        }
    }

    pub fn internal(msg: impl Into<String>) -> Self {
        Self {
            code: -32603,
            message: msg.into(),
            data: None,
        }
    }

    pub fn parse_error(msg: impl Into<String>) -> Self {
        Self {
            code: -32700,
            message: msg.into(),
            data: None,
        }
    }
}

impl Response {
    pub fn ok(id: Option<u64>, result: Value) -> Self {
        Self {
            jsonrpc: "2.0".into(),
            result: Some(result),
            error: None,
            id,
        }
    }

    pub fn err(id: Option<u64>, error: RpcError) -> Self {
        Self {
            jsonrpc: "2.0".into(),
            result: None,
            error: Some(error),
            id,
        }
    }
}

impl Notification {
    pub fn new(method: impl Into<String>, params: Value) -> Self {
        Self {
            jsonrpc: "2.0".into(),
            method: method.into(),
            params,
        }
    }
}

// ----- Method-specific param/result types ---------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PingResult {
    /// Server-side timestamp in milliseconds since epoch; lets the
    /// client compute round-trip without timezone fuss.
    pub server_time_ms: u64,
    /// Daemon version banner.
    pub daemon_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubscribeParams {
    pub channel: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubscribeResult {
    pub subscription_id: String,
}

/// Payload of the `event` notification.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventNotification {
    pub subscription_id: String,
    pub channel: String,
    pub data: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReposSetParams {
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReposSetResult {
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReposAddParams {
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReposRemoveParams {
    pub id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReposSetActiveParams {
    pub id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MergeStartStackParams {
    /// Bottom-up sequence of branches to merge. Each entry pairs the
    /// branch name with its PR number.
    pub branches: Vec<MergeStackBranch>,
    /// Trunk branch name (usually "main").
    #[serde(default = "default_trunk")]
    pub trunk: String,
    /// One of "squash" | "merge" | "rebase".
    #[serde(default = "default_strategy")]
    pub strategy: String,
    /// Identity to record in the lock label. Defaults to the
    /// daemon-side `$USER` when omitted.
    #[serde(default)]
    pub username: Option<String>,
    /// Drive with mocks (no real gh/gs calls). Default true for v0.5
    /// safety; flip to false once you've verified the flow on a
    /// real repo.
    #[serde(default = "default_use_mock")]
    pub use_mock: bool,
    /// Mock-mode-only: dependents the mock GH client returns.
    #[serde(default)]
    pub mock_dependents: Vec<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MergeStackBranch {
    pub branch: String,
    pub pr_number: u32,
}

fn default_use_mock() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchCreateParams {
    pub name: String,
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchCheckoutParams {
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchUpDownParams {
    #[serde(default = "default_count")]
    pub count: u32,
}

fn default_count() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchSubmitParams {
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestackStartParams {
    /// "branch" or "stack". Branch mode requires `name`.
    pub scope: String,
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchOpResultJson {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrReviewThreadsParams {
    pub owner: String,
    pub repo: String,
    pub pr_number: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrPostCommentParams {
    pub owner: String,
    pub repo: String,
    pub pr_number: u32,
    pub file_path: String,
    pub line: u32,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrSubmitReviewParams {
    pub owner: String,
    pub repo: String,
    pub pr_number: u32,
    /// "approve" | "request_changes" | "comment"
    pub event: String,
    #[serde(default)]
    pub body: Option<String>,
    /// Bundled inline comments. Empty for verdict-only reviews; the
    /// pending-review UI populates this from its local draft buffer
    /// so submitting bundles every draft into one atomic POST.
    #[serde(default)]
    pub comments: Vec<stackd_shared::DraftComment>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchCommitsParams {
    /// Branch ref to read (`{branch}` in `git log {parent}..{branch}`).
    pub branch: String,
    /// Parent ref to diff against (`{parent}`). Pick from the active
    /// stack — usually the branch's `parent` field, falling back to
    /// the trunk for direct children.
    pub parent: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrDiffParams {
    /// Branch name to diff. The PR number is informational only —
    /// we diff by branch ref, which is faster + works without a
    /// remote.
    pub branch: String,
    /// Either the parent branch (for vs_parent) or the trunk
    /// (for cumulative).
    pub against: String,
    /// "vs_parent" or "cumulative".
    pub mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestackResolveParams {
    pub path: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestackResolveResult {
    pub remaining_conflicts: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestackContinueResult {
    /// Exit status of `git-spice rebase continue`.
    pub exit_code: i32,
    /// Stderr captured from the subprocess (informational; rebase
    /// continue may write progress here even on success).
    pub stderr: String,
    /// True when, after the continue, we detected a parked stack-
    /// merge op for this repo and spawned its resume task. The GUI
    /// uses this to stay in the MergeProgress sheet (showing
    /// "Resuming…") instead of routing back to plain restack UX.
    #[serde(default)]
    pub resumed_merge_op: Option<String>,
}

/// Params for `merge.abort`. The user has clicked the in-app Abort
/// button on a paused stack-merge.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MergeAbortParams {
    pub op_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MergeAbortResult {
    /// True if the journal flip happened. Always true on Ok response;
    /// the field is here for forward compatibility (future: distinguish
    /// "nothing to abort" responses).
    pub aborted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MergeRunHappyPathParams {
    pub bottom_pr_number: u32,
    pub bottom_branch: String,
    #[serde(default = "default_trunk")]
    pub trunk: String,
    #[serde(default = "default_strategy")]
    pub strategy: String,
    /// When true, drives the orchestrator with `MockGh` / `MockGs` so
    /// no network hits and no subprocesses. Day 5 spike default.
    #[serde(default)]
    pub use_mock: bool,
    /// Only honoured when `use_mock` is true. Configures the dependents
    /// the mock returns from `list_dependents`. M0 Day 5 covers
    /// single-PR; multiple dependents arrive when the FSM lands in M3.
    #[serde(default)]
    pub mock_dependents: Vec<u32>,
}

fn default_trunk() -> String {
    "main".into()
}

fn default_strategy() -> String {
    "squash".into()
}

/// `history.list_merges` — returns terminal merge ops for one repo.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryListMergesParams {
    /// Repo to filter on. When None, the daemon uses the active repo
    /// (defaulting to "" if nothing's active — yields an empty list).
    #[serde(default)]
    pub repo_id: Option<String>,
    /// Max rows to return. Capped server-side at 200 to keep responses
    /// bounded; defaults to 50.
    #[serde(default)]
    pub limit: Option<u32>,
    /// Skip the first N rows. Defaults to 0.
    #[serde(default)]
    pub offset: Option<u32>,
}

/// `history.prune` — deletes terminal merge ops finished before
/// `before_iso` (RFC 3339). Returns `{ deleted: u32 }`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryPruneParams {
    pub before_iso: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryPruneResult {
    pub deleted: u32,
}
