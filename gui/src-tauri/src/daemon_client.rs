//! Tauri-side daemon client.
//!
//! Owns the Unix-socket connection to the daemon. Reconnects with
//! exponential backoff. Exposes:
//!   - `call(method, params)`  — request/response JSON-RPC
//!   - The connection task forwards `event` notifications to the
//!     Tauri app via an emitter callback (set up in lib.rs).
//!
//! Architecturally this is the equivalent of jsonrpsee's client API
//! but hand-rolled for the M0 spike. Lives in the Tauri Rust process,
//! not the daemon — see DESIGN.md §3 for the boundary diagram.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use serde::Deserialize;
use serde_json::Value;
use tauri::async_runtime;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::sync::{mpsc, oneshot, Mutex};
use tokio::time::sleep;

/// Public state shared between Tauri commands and the background
/// connection task.
#[derive(Clone)]
pub struct DaemonClient {
    inner: Arc<Inner>,
}

struct Inner {
    socket_path: PathBuf,
    /// Outbound message queue. Tauri commands push `OutboundCall`s
    /// here; the connection task pops and writes to the socket.
    out_tx: mpsc::Sender<OutboundCall>,
    /// Connection status, updated by the connection task. Cheap to
    /// read from Tauri commands.
    status: Mutex<DaemonStatus>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DaemonStatus {
    Connecting,
    Connected,
    Disconnected,
}

/// One request awaiting its response.
struct OutboundCall {
    method: String,
    params: Option<Value>,
    reply_tx: oneshot::Sender<Result<Value, String>>,
}

/// Callback used by the connection task to deliver pushed notifications
/// (e.g. subscription events) up to the Tauri app. We don't depend on
/// Tauri types here so the module stays testable.
pub type NotificationSink = Arc<dyn Fn(EventPayload) + Send + Sync + 'static>;

/// Status change emitted by the connection task. Tauri app converts
/// this to a Tauri event so the React side can react.
pub type StatusSink = Arc<dyn Fn(DaemonStatus) + Send + Sync + 'static>;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct EventPayload {
    pub subscription_id: String,
    pub channel: String,
    pub data: Value,
}

impl DaemonClient {
    /// Construct + spawn the background connection task. The
    /// returned client is cheap to clone (Arc inside) so Tauri can
    /// keep one instance in `tauri::State` and clone freely.
    pub fn spawn(
        socket_path: PathBuf,
        on_event: NotificationSink,
        on_status: StatusSink,
    ) -> Self {
        let (out_tx, out_rx) = mpsc::channel::<OutboundCall>(64);
        let inner = Arc::new(Inner {
            socket_path: socket_path.clone(),
            out_tx,
            status: Mutex::new(DaemonStatus::Connecting),
        });

        // Connection task lives for the app's lifetime; it loops
        // forever reconnecting on disconnect. Use Tauri's runtime
        // handle so this works regardless of whether the caller is on
        // a tokio thread yet (e.g. inside the `setup` callback).
        let inner_for_task = inner.clone();
        async_runtime::spawn(connection_supervisor(
            inner_for_task,
            out_rx,
            on_event,
            on_status,
        ));

        Self { inner }
    }

    pub async fn status(&self) -> DaemonStatus {
        self.inner.status.lock().await.clone()
    }

    /// Issue an RPC call. Returns the daemon's result value or an
    /// error string (kept simple — Tauri commands surface a String).
    pub async fn call(&self, method: &str, params: Option<Value>) -> Result<Value, String> {
        let (reply_tx, reply_rx) = oneshot::channel();
        let call = OutboundCall {
            method: method.to_string(),
            params,
            reply_tx,
        };
        self.inner
            .out_tx
            .send(call)
            .await
            .map_err(|_| "daemon client task dead".to_string())?;
        reply_rx
            .await
            .map_err(|_| "daemon call dropped before reply".to_string())?
    }
}

/// Re-uses the daemon's protocol module shape, but hand-typed here so
/// the Tauri crate doesn't depend on the daemon binary's modules.
#[derive(Debug, Clone, serde::Serialize)]
struct WireRequest<'a> {
    jsonrpc: &'static str,
    method: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    params: Option<&'a Value>,
    id: u64,
}

#[derive(Debug, Clone, Deserialize)]
struct WireFrame {
    #[serde(default)]
    method: Option<String>,
    #[serde(default)]
    params: Option<Value>,
    #[serde(default)]
    result: Option<Value>,
    #[serde(default)]
    error: Option<WireError>,
    #[serde(default)]
    id: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
struct WireError {
    #[allow(dead_code)]
    code: i32,
    message: String,
}

/// Outer reconnect loop. Inner `run_connection` returns on EOF or
/// I/O error; we sleep, then try again.
async fn connection_supervisor(
    inner: Arc<Inner>,
    mut out_rx: mpsc::Receiver<OutboundCall>,
    on_event: NotificationSink,
    on_status: StatusSink,
) {
    let mut backoff = Duration::from_millis(250);
    let max_backoff = Duration::from_secs(5);

    loop {
        set_status(&inner, &on_status, DaemonStatus::Connecting).await;
        match UnixStream::connect(&inner.socket_path).await {
            Ok(stream) => {
                set_status(&inner, &on_status, DaemonStatus::Connected).await;
                backoff = Duration::from_millis(250);
                tracing::info!(socket = %inner.socket_path.display(), "connected to daemon");
                let outcome = run_connection(stream, &mut out_rx, on_event.clone()).await;
                tracing::warn!(?outcome, "daemon connection ended");
                set_status(&inner, &on_status, DaemonStatus::Disconnected).await;
            }
            Err(err) => {
                tracing::debug!(?err, "connect failed; will retry");
                set_status(&inner, &on_status, DaemonStatus::Disconnected).await;
            }
        }

        sleep(backoff).await;
        backoff = (backoff * 2).min(max_backoff);
    }
}

async fn set_status(inner: &Arc<Inner>, on_status: &StatusSink, status: DaemonStatus) {
    let mut current = inner.status.lock().await;
    if *current != status {
        *current = status.clone();
        drop(current);
        on_status(status);
    }
}

/// Drives a single live connection. Owns the in-flight call table and
/// pumps the read/write halves.
async fn run_connection(
    stream: UnixStream,
    out_rx: &mut mpsc::Receiver<OutboundCall>,
    on_event: NotificationSink,
) -> Result<()> {
    let (read_half, mut write_half) = stream.into_split();
    let mut reader = BufReader::new(read_half);
    let mut next_id: u64 = 1;
    let mut pending: HashMap<u64, oneshot::Sender<Result<Value, String>>> = HashMap::new();

    let mut line = String::new();
    let read_timeout_check = Instant::now();
    let _ = read_timeout_check;

    loop {
        tokio::select! {
            // Outbound: serialize and send a request.
            maybe_call = out_rx.recv() => {
                let Some(call) = maybe_call else {
                    // Channel closed — host shutting down.
                    return Ok(());
                };
                let id = next_id;
                next_id += 1;
                let req = WireRequest {
                    jsonrpc: "2.0",
                    method: &call.method,
                    params: call.params.as_ref(),
                    id,
                };
                let bytes = serde_json::to_vec(&req).context("encode request")?;
                if let Err(err) = write_half.write_all(&bytes).await {
                    let _ = call.reply_tx.send(Err(format!("write: {err}")));
                    return Err(anyhow!(err));
                }
                if let Err(err) = write_half.write_all(b"\n").await {
                    let _ = call.reply_tx.send(Err(format!("write delim: {err}")));
                    return Err(anyhow!(err));
                }
                pending.insert(id, call.reply_tx);
            }

            // Inbound: parse a frame and route it.
            res = reader.read_line(&mut line) => {
                let n = res.context("socket read")?;
                if n == 0 {
                    // EOF; fail all pending.
                    for (_id, tx) in pending.drain() {
                        let _ = tx.send(Err("daemon disconnected".to_string()));
                    }
                    return Ok(());
                }
                let trimmed = line.trim_end_matches(|c| c == '\n' || c == '\r').to_string();
                line.clear();
                if trimmed.is_empty() { continue; }

                match serde_json::from_str::<WireFrame>(&trimmed) {
                    Ok(frame) => route_frame(frame, &mut pending, on_event.clone()),
                    Err(err) => {
                        tracing::warn!(%err, "malformed frame from daemon");
                    }
                }
            }
        }
    }
}

fn route_frame(
    frame: WireFrame,
    pending: &mut HashMap<u64, oneshot::Sender<Result<Value, String>>>,
    on_event: NotificationSink,
) {
    if let Some(method) = frame.method.as_deref() {
        // Server-initiated notification.
        if method == "event" {
            match frame.params.and_then(|p| serde_json::from_value::<EventPayload>(p).ok()) {
                Some(payload) => on_event(payload),
                None => tracing::warn!("event with no/invalid params"),
            }
        } else {
            tracing::debug!(%method, "unknown notification method");
        }
        return;
    }

    // Else it's a response. Match by id.
    if let Some(id) = frame.id {
        if let Some(tx) = pending.remove(&id) {
            if let Some(err) = frame.error {
                let _ = tx.send(Err(err.message));
            } else {
                let _ = tx.send(Ok(frame.result.unwrap_or(Value::Null)));
            }
        }
    }
}
