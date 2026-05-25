//! stackd-daemon entry point.
//!
//! M0 Day 1 (Phase 2): brings up the Unix-socket IPC server and a
//! 1 Hz `test_tick` publisher that proves daemon → shell push works.
//!
//! Real subsystems (FS watcher, GitHub poller, merge driver) arrive in
//! M0 Day 2+ and M1+. Today the daemon's job is: accept connections,
//! answer `ping`, deliver `event` notifications to `subscribe`-ers.

use std::fs;
use std::time::Duration;

use anyhow::{Context, Result};
use serde_json::json;
use tokio::time::interval;
use tracing_subscriber::EnvFilter;

mod ipc;
mod paths;

use ipc::{Event, EventBus, Server};

#[tokio::main]
async fn main() -> Result<()> {
    init_tracing();

    let socket_path = paths::socket_path().context("resolve socket path")?;
    if let Some(parent) = socket_path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("create {parent:?}"))?;
    }

    let events = EventBus::default();
    spawn_test_tick(events.clone());

    let server = Server::new(socket_path.clone(), events);
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "stackd-daemon starting");

    // Run the listener until SIGINT / SIGTERM; on Ctrl-C we drop the
    // socket file and exit clean.
    tokio::select! {
        result = server.run() => {
            tracing::error!(?result, "ipc server exited");
            result?;
        }
        _ = tokio::signal::ctrl_c() => {
            tracing::info!("received Ctrl-C, shutting down");
        }
    }

    // Best-effort cleanup; we'll cover the multi-daemon stale-socket
    // case more rigorously in M1 (lock subsystem from DESIGN.md §8).
    let _ = fs::remove_file(&socket_path);
    Ok(())
}

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,stackd_daemon=debug"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(true)
        .with_ansi(true)
        .init();
}

/// 1 Hz test publisher. M0 Day 1 only — replaced by real channel
/// publishers (`stack.updated`, `merge.step`, ...) starting M0 Day 2.
fn spawn_test_tick(events: EventBus) {
    tokio::spawn(async move {
        let mut ticker = interval(Duration::from_secs(1));
        let mut count: u64 = 0;
        loop {
            ticker.tick().await;
            count = count.wrapping_add(1);
            events.publish(Event {
                channel: "test_tick".to_string(),
                data: json!({ "count": count }),
            });
        }
    });
}
