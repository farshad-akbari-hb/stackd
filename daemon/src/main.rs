//! stackd-daemon entry point.
//!
//! M0 Day 2 brings up the stack subsystem alongside the IPC server:
//! the daemon now owns a `StackWatcher` that refreshes the cached
//! `Stack` whenever `.git/refs/heads/` or `.git/HEAD` change, and
//! publishes `stack.updated` events.
//!
//! The active repo is picked from `STACKD_REPO` at startup, or set
//! later via the `repos.set` IPC method.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result};
use serde_json::json;
use tokio::time::interval;
use tracing_subscriber::EnvFilter;

mod app;
mod ipc;
mod merge;
mod paths;
mod restack;
mod stack;

use app::AppState;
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

    let app_state = AppState::new(events);

    // If STACKD_REPO is set at startup, point the watcher at it
    // immediately. Otherwise wait for repos.set IPC.
    if let Ok(repo_env) = std::env::var("STACKD_REPO") {
        let repo_path = PathBuf::from(&repo_env);
        match app_state.set_active_repo(repo_path.clone()).await {
            Ok(()) => tracing::info!(repo = %repo_path.display(), "active repo set from STACKD_REPO"),
            Err(err) => tracing::warn!(?err, repo = %repo_path.display(), "STACKD_REPO invalid"),
        }
    }

    let server = Server::new(socket_path.clone(), app_state);
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "stackd-daemon starting");

    tokio::select! {
        result = server.run() => {
            tracing::error!(?result, "ipc server exited");
            result?;
        }
        _ = tokio::signal::ctrl_c() => {
            tracing::info!("received Ctrl-C, shutting down");
        }
    }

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

/// 1 Hz test publisher. M0 Day 1 only — kept around so the existing
/// test_tick subscription in the GUI still has a stream. Will be
/// removed in M1 once real channel publishers cover the testing need.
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
