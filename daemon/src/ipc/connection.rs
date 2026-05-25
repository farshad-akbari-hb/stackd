//! Per-connection NDJSON read/write loops.
//!
//! Each accepted Unix-socket connection runs two coroutines:
//!   - `reader_loop`: parses NDJSON requests, dispatches them to
//!     `methods::dispatch`, sends responses back via the writer channel.
//!   - `writer_loop`: owns the write half of the socket and serializes
//!     `Response`/`Notification` frames out as they arrive.
//!
//! The split lets subscription-fanout tasks (spawned by `subscribe`)
//! push notifications onto the same channel the reader uses for
//! responses — preserves write ordering and avoids interleaving.

use std::sync::Arc;

use anyhow::{Context, Result};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::sync::mpsc;

use super::events::EventBus;
use super::methods::{dispatch, MethodCtx};
use super::protocol::{Notification, Request, Response, RpcError};

/// Single outbound frame on the writer channel.
#[derive(Debug)]
enum Outbound {
    Response(Response),
    Notification(Notification),
}

/// Drive one accepted connection until either side closes.
pub async fn serve_connection(stream: UnixStream, events: EventBus) -> Result<()> {
    let (read_half, write_half) = stream.into_split();
    let reader = BufReader::new(read_half);

    // Channel from any number of producers (reader task + subscription
    // forwarders) into the single writer task.
    let (out_tx, out_rx) = mpsc::channel::<Outbound>(64);

    // A separate sender that the methods module sees — only allows
    // notifications. Keeps the API tidy.
    let (notif_tx, mut notif_rx) = mpsc::channel::<Notification>(64);
    let out_tx_for_notif = out_tx.clone();
    tokio::spawn(async move {
        while let Some(n) = notif_rx.recv().await {
            if out_tx_for_notif.send(Outbound::Notification(n)).await.is_err() {
                break;
            }
        }
    });

    let ctx = Arc::new(MethodCtx { events, out_tx: notif_tx });

    let writer_handle = tokio::spawn(writer_loop(write_half, out_rx));
    let reader_result = reader_loop(reader, out_tx, ctx).await;
    // Drop happened on either side; writer will see channel close and exit.
    let _ = writer_handle.await;
    reader_result
}

async fn reader_loop<R>(
    mut reader: BufReader<R>,
    out_tx: mpsc::Sender<Outbound>,
    ctx: Arc<MethodCtx>,
) -> Result<()>
where
    R: tokio::io::AsyncRead + Unpin,
{
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader.read_line(&mut line).await.context("read from socket")?;
        if n == 0 {
            // EOF.
            return Ok(());
        }
        let trimmed = line.trim_end_matches(|c| c == '\n' || c == '\r');
        if trimmed.is_empty() {
            continue;
        }

        let response = match serde_json::from_str::<Request>(trimmed) {
            Ok(req) => handle_request(req, ctx.clone()).await,
            Err(err) => Response::err(None, RpcError::parse_error(err.to_string())),
        };

        if out_tx.send(Outbound::Response(response)).await.is_err() {
            // Writer task gone; bail.
            return Ok(());
        }
    }
}

async fn handle_request(req: Request, ctx: Arc<MethodCtx>) -> Response {
    let id = req.id;
    let method = req.method.clone();
    tracing::debug!(?id, method = %method, "handling request");

    match dispatch(&req.method, req.params, ctx).await {
        Ok(value) => Response::ok(id, value),
        Err(err) => {
            tracing::warn!(?id, method = %method, error = %err.message, "method error");
            Response::err(id, err)
        }
    }
}

async fn writer_loop<W>(mut write_half: W, mut out_rx: mpsc::Receiver<Outbound>) -> Result<()>
where
    W: tokio::io::AsyncWrite + Unpin,
{
    while let Some(frame) = out_rx.recv().await {
        let bytes = match frame {
            Outbound::Response(r) => serde_json::to_vec(&r)?,
            Outbound::Notification(n) => serde_json::to_vec(&n)?,
        };
        write_half.write_all(&bytes).await.context("write frame")?;
        write_half.write_all(b"\n").await.context("write delimiter")?;
        write_half.flush().await.ok();
    }
    Ok(())
}
