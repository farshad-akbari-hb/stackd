//! Application-level state shared by all IPC connections.
//!
//! Owns:
//!   - the EventBus (broadcast bus for daemon-pushed events)
//!   - the repos::Registry (multi-repo registry + per-repo watcher +
//!     per-repo GitHub poller)
//!
//! GitHub client selection happens once at boot:
//!   - if `STACKD_GITHUB_TOKEN` is set or `gh auth token` returns a
//!     token → OctocrabGhClient
//!   - else (mock by default for dev, also covers offline runs) →
//!     MockGhClient
//!
//! The choice — including which token source won — is logged at INFO
//! so it's obvious what the daemon is talking to and which quota
//! it's drawing from.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use chrono::{Duration, SecondsFormat, Utc};

use crate::github::{
    auth_token, spawn_rate_limit_poller, GhClient, MockGhClient, MockReviewClient,
    OctocrabGhClient, OctocrabReviewClient, ReviewClient,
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
        let reviews = build_review_client().await;

        // Global rate-limit poller. One task, not per-repo — rate
        // limits are scoped to the token, not the repo. The JoinHandle
        // is intentionally dropped: tokio detaches (does NOT abort)
        // on drop, and the OS reaps on daemon exit. We can keep it
        // around when we add graceful shutdown.
        let _rl_handle = spawn_rate_limit_poller(gh.clone(), events.clone());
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

        // Optional retention sweep: if STACKD_HISTORY_RETAIN_DAYS is set
        // and parses, drop merge_ops older than that many days. Unset or
        // invalid → no-op (the journal keeps everything by default).
        if let Some(days) = retain_days_from_env() {
            let cutoff = Utc::now() - Duration::days(days as i64);
            let cutoff_iso = cutoff.to_rfc3339_opts(SecondsFormat::Secs, true);
            match journal.prune_history(&cutoff_iso).await {
                Ok(0) => {
                    tracing::debug!(
                        retain_days = days,
                        "history retention sweep: nothing to prune"
                    );
                }
                Ok(n) => {
                    tracing::info!(retain_days = days, pruned = n, "history retention sweep");
                }
                Err(err) => {
                    tracing::warn!(?err, retain_days = days, "history retention sweep failed");
                }
            }
        }
        Arc::new(Self {
            repos: Registry::new(events.clone(), gh),
            events,
            journal,
            label_adapter: Arc::new(MockLabelAdapter::new()),
            reviews,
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

/// Parse `STACKD_HISTORY_RETAIN_DAYS` as a positive integer. Returns
/// `None` for unset / empty / non-numeric / zero / negative values so
/// callers can treat "no opt-in" and "bad input" the same way (don't
/// prune).
fn retain_days_from_env() -> Option<u32> {
    let raw = std::env::var("STACKD_HISTORY_RETAIN_DAYS").ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    match trimmed.parse::<u32>() {
        Ok(0) => None,
        Ok(n) => Some(n),
        Err(_) => {
            tracing::warn!(
                value = trimmed,
                "STACKD_HISTORY_RETAIN_DAYS is not a positive integer; ignoring"
            );
            None
        }
    }
}

async fn build_gh_client() -> Arc<dyn GhClient> {
    if std::env::var("STACKD_GITHUB_MOCK").is_ok() {
        tracing::info!("STACKD_GITHUB_MOCK set — using mock github client");
        return Arc::new(MockGhClient::new());
    }
    match auth_token().await {
        Ok(Some((token, source))) => match OctocrabGhClient::new(token) {
            Ok(c) => {
                tracing::info!(source = source.as_str(), "github client: octocrab");
                Arc::new(c)
            }
            Err(err) => {
                tracing::warn!(
                    ?err,
                    source = source.as_str(),
                    "octocrab init failed; falling back to mock"
                );
                Arc::new(MockGhClient::new())
            }
        },
        Ok(None) => {
            tracing::info!(
                "no github token — using mock github client (set STACKD_GITHUB_TOKEN or run `gh auth login` for real data)"
            );
            Arc::new(MockGhClient::new())
        }
        Err(err) => {
            tracing::warn!(?err, "github auth resolution failed; falling back to mock");
            Arc::new(MockGhClient::new())
        }
    }
}

/// Pick a review client the same way `build_gh_client` picks the read
/// client. The two are independent — `STACKD_REVIEWS=mock` is an
/// explicit override even when you have a token (useful for UI dev
/// against a fixture repo where you don't want to spam real PRs with
/// test approvals).
async fn build_review_client() -> Arc<dyn ReviewClient> {
    if std::env::var("STACKD_REVIEWS").as_deref() == Ok("mock") {
        tracing::info!("STACKD_REVIEWS=mock — using mock review client");
        return Arc::new(MockReviewClient::new());
    }
    if std::env::var("STACKD_GITHUB_MOCK").is_ok() {
        // Honor the umbrella read-side mock flag too so we never half-
        // mock (real reviews against mocked PR data is just confusing).
        tracing::info!("STACKD_GITHUB_MOCK set — using mock review client");
        return Arc::new(MockReviewClient::new());
    }
    match auth_token().await {
        Ok(Some((token, source))) => match OctocrabReviewClient::new(token) {
            Ok(c) => {
                tracing::info!(source = source.as_str(), "review client: octocrab");
                Arc::new(c)
            }
            Err(err) => {
                tracing::warn!(
                    ?err,
                    source = source.as_str(),
                    "octocrab review init failed; falling back to mock"
                );
                Arc::new(MockReviewClient::new())
            }
        },
        Ok(None) => {
            tracing::info!(
                "no github token — using mock review client (set STACKD_GITHUB_TOKEN or run `gh auth login` to enable real reviews)"
            );
            Arc::new(MockReviewClient::new())
        }
        Err(err) => {
            tracing::warn!(
                ?err,
                "github auth resolution failed; falling back to mock reviews"
            );
            Arc::new(MockReviewClient::new())
        }
    }
}
