//! Application-level state shared by all IPC connections.
//!
//! Owns:
//!   - the EventBus (broadcast bus for daemon-pushed events)
//!   - the repos::Registry (multi-repo registry + per-repo watcher)
//!
//! `set_active_repo` was kept as a shortcut for the old single-repo
//! callers (restack module + ConflictView's daemon backend) so M0's
//! verified surface still works; underneath it just calls into the
//! registry.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;

use crate::ipc::EventBus;
use crate::repos::Registry;

pub struct AppState {
    pub events: EventBus,
    pub repos: Registry,
}

impl AppState {
    pub fn new(events: EventBus) -> Arc<Self> {
        Arc::new(Self {
            repos: Registry::new(events.clone()),
            events,
        })
    }

    /// Convenience for the legacy single-repo callers (restack module,
    /// merge orchestrator). Adds the path to the registry if needed
    /// and marks it active.
    pub async fn set_active_repo(&self, repo_path: PathBuf) -> Result<()> {
        let summary = self.repos.add(repo_path).await?;
        self.repos.set_active(&summary.id).await
    }

    /// Path of the currently-active repo (or None).
    pub async fn active_repo_path(&self) -> Option<PathBuf> {
        self.repos.active_path().await
    }
}
