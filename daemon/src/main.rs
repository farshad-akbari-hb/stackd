//! stackd-daemon entry point.
//!
//! M1 W1 brings up the multi-repo registry on startup (replacing the
//! M0 single-repo STACKD_REPO model — kept as a back-compat fallback)
//! and adds daily-rotating file logging at $STACKD_LOG_DIR (defaults
//! to the platform data dir).

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result};
use serde_json::json;
use tokio::time::interval;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt, EnvFilter};

mod app;
mod branches;
mod diff;
mod github;
mod ipc;
mod journal;
mod merge;
mod paths;
mod repos;
mod restack;
mod stack;

use app::AppState;
use ipc::{Event, EventBus, Server};

#[tokio::main]
async fn main() -> Result<()> {
    let _log_guards = init_tracing()?;

    let socket_path = paths::socket_path().context("resolve socket path")?;
    if let Some(parent) = socket_path.parent() {
        fs::create_dir_all(parent).with_context(|| format!("create {parent:?}"))?;
    }

    let events = EventBus::default();
    spawn_test_tick(events.clone());

    let app_state = AppState::new(events).await;

    // Bootstrap repos from the persisted registry (~/.config/.../
    // repos.json). Logged at INFO level so users can debug why a repo
    // is/isn't showing up.
    if let Err(err) = app_state.repos.bootstrap().await {
        tracing::warn!(?err, "registry bootstrap failed; starting empty");
    }

    // Back-compat: STACKD_REPO=... still works. Adds (or re-adds) the
    // path to the registry and marks it active.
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

/// Sets up two logging layers:
///   - stderr (ANSI, INFO+ default) for interactive runs
///   - daily-rotating file at <log_dir>/daemon.log.YYYY-MM-DD
///
/// Returns the non-blocking-writer guards so they stay alive for the
/// process lifetime — dropping them would flush + drop buffered writes.
fn init_tracing() -> Result<Vec<tracing_appender::non_blocking::WorkerGuard>> {
    let log_dir = paths::log_dir().context("resolve log dir")?;
    fs::create_dir_all(&log_dir).with_context(|| format!("create {log_dir:?}"))?;
    let file_appender = tracing_appender::rolling::daily(&log_dir, "daemon.log");
    let (file_writer, file_guard) = tracing_appender::non_blocking(file_appender);

    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,stackd_daemon=debug"));

    tracing_subscriber::registry()
        .with(filter)
        .with(tracing_subscriber::fmt::layer().with_target(true).with_ansi(true))
        .with(
            tracing_subscriber::fmt::layer()
                .with_target(true)
                .with_ansi(false)
                .with_writer(file_writer),
        )
        .try_init()
        .map_err(|e| anyhow::anyhow!("init tracing: {e}"))?;

    tracing::info!(log_dir = %log_dir.display(), "logging initialised");
    Ok(vec![file_guard])
}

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
