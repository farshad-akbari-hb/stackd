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

use crate::github::{
    auth_token_from_gh, GhClient, MockGhClient, MockReviewClient, OctocrabGhClient, ReviewClient,
};
use crate::ipc::EventBus;
use crate::journal::Journal;
use crate::merge::{self, lock::MockLabelAdapter};
use crate::repos::Registry;

pub struct AppState {
    pub events: EventBus,
    pub repos: Registry,
    pub journal: Journal,
    pub label_adapter: Arc<dyn crate::merge::lock::LabelAdapter>,
    /// Review client. M4 ships with MockReviewClient as the default;
    /// the GraphQL-backed real client is D23 (deferred to v1.0).
    pub reviews: Arc<dyn ReviewClient>,
}

impl AppState {
    pub async fn new(events: EventBus) -> Arc<Self> {
        let gh = build_gh_client().await;
        let journal_path = crate::paths::data_dir()
            .expect("data_dir")
            .join("journal.sqlite");
        let journal = match Journal::open(&journal_path) {
            Ok(j) => {
                tracing::info!(path = %journal_path.display(), "opened journal");
                j
            }
            Err(err) => {
                tracing::error!(?err, "journal open failed; falling back to in-memory");
                Journal::in_memory().expect("in-memory journal must open")
            }
        };
        // Recover any in-flight merge ops from a previous run.
        if let Err(err) = merge::recover_in_flight(&journal, &events).await {
            tracing::warn!(?err, "in-flight recovery failed");
        }
        Arc::new(Self {
            repos: Registry::new(events.clone(), gh),
            events,
            journal,
            label_adapter: Arc::new(MockLabelAdapter::new()),
            reviews: Arc::new(MockReviewClient::new()),
        })
    }

    /// Convenience for the legacy single-repo callers.
    pub async fn set_active_repo(&self, repo_path: PathBuf) -> Result<()> {
        let summary = self.repos.add(repo_path).await?;
        self.repos.set_active(&summary.id).await
    }

    /// Path of the currently-active repo (or None). Kept around for
    /// the v1.1 CLI which wants this without going through the IPC
    /// roundtrip.
    #[allow(dead_code)]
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
