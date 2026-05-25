//! Application-level state shared by all IPC connections.
//!
//! Single owner of the active StackWatcher slot so `repos.set` can
//! swap watchers under a mutex without leaking the previous one. The
//! IPC layer passes `Arc<AppState>` into every `MethodCtx`.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use tokio::sync::Mutex;

use crate::ipc::EventBus;
use crate::stack::{StackState, StackWatcher};

pub struct AppState {
    pub events: EventBus,
    pub stack: StackState,
    watcher: Mutex<Option<StackWatcher>>,
}

impl AppState {
    pub fn new(events: EventBus) -> Arc<Self> {
        Arc::new(Self {
            events,
            stack: StackState::new(),
            watcher: Mutex::new(None),
        })
    }

    /// Point the daemon at `repo_path`, replacing whatever was active.
    /// Dropping the old `StackWatcher` aborts its tasks; the new one
    /// kicks off an immediate refresh.
    pub async fn set_active_repo(&self, repo_path: PathBuf) -> Result<()> {
        let watcher = StackWatcher::start(
            repo_path.clone(),
            self.stack.clone(),
            self.events.clone(),
        )?;
        self.stack.set_active(repo_path).await;

        let mut guard = self.watcher.lock().await;
        *guard = Some(watcher); // dropping the old one cancels its tasks.
        Ok(())
    }
}
