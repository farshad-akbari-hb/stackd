//! Application-level state shared by all IPC connections.
//!
//! Owns:
//!   - the EventBus (broadcast bus for daemon-pushed events)
//!   - the repos::Registry (multi-repo registry + per-repo watcher +
//!     per-repo GitHub poller)
//!
//! GitHub client selection happens once at boot:
//!   - if `gh auth token` returns a token → OctocrabGhClient
//!   - else (mock by default for dev, also covers offline runs) →
//!     MockGhClient
//!
//! The choice is logged at INFO so it's obvious what the daemon is
//! talking to.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;

use crate::github::{auth_token_from_gh, GhClient, MockGhClient, OctocrabGhClient};
use crate::ipc::EventBus;
use crate::repos::Registry;

pub struct AppState {
    pub events: EventBus,
    pub repos: Registry,
}

impl AppState {
    pub async fn new(events: EventBus) -> Arc<Self> {
        let gh = build_gh_client().await;
        Arc::new(Self {
            repos: Registry::new(events.clone(), gh),
            events,
        })
    }

    /// Convenience for the legacy single-repo callers.
    pub async fn set_active_repo(&self, repo_path: PathBuf) -> Result<()> {
        let summary = self.repos.add(repo_path).await?;
        self.repos.set_active(&summary.id).await
    }

    /// Path of the currently-active repo (or None).
    pub async fn active_repo_path(&self) -> Option<PathBuf> {
        self.repos.active_path().await
    }
}

async fn build_gh_client() -> Arc<dyn GhClient> {
    if std::env::var("STACKD_GITHUB_MOCK").is_ok() {
        tracing::info!("STACKD_GITHUB_MOCK set — using mock github client");
        return Arc::new(MockGhClient::new());
    }
    match auth_token_from_gh().await {
        Ok(Some(token)) => match OctocrabGhClient::new(token) {
            Ok(c) => {
                tracing::info!("github client: octocrab (gh auth token)");
                Arc::new(c)
            }
            Err(err) => {
                tracing::warn!(?err, "octocrab init failed; falling back to mock");
                Arc::new(MockGhClient::new())
            }
        },
        Ok(None) => {
            tracing::info!(
                "no gh auth token — using mock github client (set STACKD_GITHUB_TOKEN or run `gh auth login` for real data)"
            );
            Arc::new(MockGhClient::new())
        }
        Err(err) => {
            tracing::warn!(?err, "gh auth token failed; falling back to mock");
            Arc::new(MockGhClient::new())
        }
    }
}
