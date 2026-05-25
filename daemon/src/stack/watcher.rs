//! Watches `<repo>/.git/refs/heads/` and `<repo>/.git/HEAD` for
//! changes and refreshes the cached stack state.
//!
//! Bursts (a single `git checkout` touches HEAD; `git push` touches
//! many refs) are collapsed by `notify-debouncer-mini` so the
//! adapter is only re-invoked once per quiet window.
//!
//! M0 Day 2 watches one repo at a time. Multi-repo arrives in M1 — a
//! single watcher per repo will be spawned via this same module.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use anyhow::{Context, Result};
use notify::RecursiveMode;
use notify_debouncer_mini::new_debouncer;
use serde_json::json;
use tokio::task::JoinHandle;

use super::adapter::fetch_stack;
use super::state::StackState;
use crate::ipc::{Event, EventBus};

const DEBOUNCE: Duration = Duration::from_millis(200);

pub struct StackWatcher {
    /// JoinHandle for the async refresh task. Aborted on drop.
    refresh_task: Option<JoinHandle<()>>,
    /// JoinHandle for the OS-watcher blocking-thread task.
    bridge_task: Option<JoinHandle<()>>,
}

impl StackWatcher {
    /// Start watching `repo_path`. Triggers an immediate refresh on
    /// startup so the cached stack is populated even before any FS
    /// event arrives.
    pub fn start(repo_path: PathBuf, state: StackState, events: EventBus) -> Result<Self> {
        let git_dir = repo_path.join(".git");
        if !git_dir.exists() {
            return Err(anyhow::anyhow!("not a git repo: {repo_path:?}"));
        }

        // Watch the entire .git dir at non-recursive depth, and the
        // refs/heads subdir recursively (handles per-branch ref
        // files including refs/heads/feature/foo). Two watches keep
        // the event load minimal.
        let refs_heads = git_dir.join("refs").join("heads");
        let head_file = git_dir.join("HEAD");

        // notify-debouncer-mini emits events on a std::sync::mpsc
        // channel. Bridge it into a tokio channel via a blocking task
        // so the async side can `await` updates.
        let (notify_tx, notify_rx) = mpsc::channel();
        let mut debouncer = new_debouncer(DEBOUNCE, notify_tx)
            .context("create FS debouncer")?;
        let watcher = debouncer.watcher();
        watcher
            .watch(&refs_heads, RecursiveMode::Recursive)
            .with_context(|| format!("watch {refs_heads:?}"))?;
        watcher
            .watch(&head_file, RecursiveMode::NonRecursive)
            .with_context(|| format!("watch {head_file:?}"))?;

        let (refresh_tx, mut refresh_rx) = tokio::sync::mpsc::channel::<()>(8);

        let bridge_task = tokio::task::spawn_blocking(move || {
            // Keep the debouncer owned by this thread for its
            // lifetime; dropping it stops the watch.
            let _debouncer = debouncer;
            while let Ok(events) = notify_rx.recv() {
                if events.is_ok() {
                    let _ = refresh_tx.blocking_send(());
                }
            }
        });

        let refresh_path = repo_path.clone();
        let refresh_task = tokio::spawn(async move {
            // Initial population so the UI sees data on connect, even
            // without an FS event.
            run_refresh(&refresh_path, &state, &events).await;
            while refresh_rx.recv().await.is_some() {
                // Drain any backlog so a flurry of events only runs
                // one refresh.
                while refresh_rx.try_recv().is_ok() {}
                run_refresh(&refresh_path, &state, &events).await;
            }
        });

        Ok(Self {
            refresh_task: Some(refresh_task),
            bridge_task: Some(bridge_task),
        })
    }
}

impl Drop for StackWatcher {
    fn drop(&mut self) {
        if let Some(t) = self.refresh_task.take() {
            t.abort();
        }
        if let Some(t) = self.bridge_task.take() {
            t.abort();
        }
    }
}

async fn run_refresh(repo_path: &Path, state: &StackState, events: &EventBus) {
    match fetch_stack(repo_path).await {
        Ok(stack) => {
            state.set_stack(repo_path, stack.clone()).await;
            tracing::debug!(
                repo = %repo_path.display(),
                branches = stack.branches.len(),
                "stack refreshed"
            );
            events.publish(Event {
                channel: "stack.updated".into(),
                data: json!({
                    "repo_path": stack.repo_path,
                    "trunk": stack.trunk,
                    "branch_count": stack.branches.len(),
                }),
            });
        }
        Err(err) => {
            tracing::warn!(?err, repo = %repo_path.display(), "stack refresh failed");
            events.publish(Event {
                channel: "stack.updated".into(),
                data: json!({
                    "repo_path": repo_path.display().to_string(),
                    "error": err.to_string(),
                }),
            });
        }
    }
}
