//! Per-repo GitHub poller.
//!
//! Drives one tokio task per active repo. Cadence per
//! IMPLEMENTATION-PLAN.md §3 W2 / DESIGN.md §4.3:
//!   - "active" = the GUI is focused on this repo right now → 15s
//!   - "background" = registered repo, not focused → 60s
//!   - "idle" = nothing in the stack changed in 5 min → 5 min
//!
//! Adaptive cadence is governed by `Pulse::set_active`. The simplest
//! model: each repo holds an `AtomicU64` last-active-ms timestamp;
//! the poller picks an interval based on that timestamp's age each
//! iteration.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, Result};
use serde_json::json;
use stackd_shared::PullRequest;
use tokio::process::Command;
use tokio::sync::Mutex;
use tokio::task::JoinHandle;
use tokio::time::interval;

use super::client::{GhClient, RepoCoordinate};
use crate::ipc::{Event, EventBus};

/// Per-repo pulse tracker. The poller's owning code (RepoEntry in the
/// registry) calls `.set_active()` when the GUI focuses this repo.
#[derive(Clone, Default)]
pub struct Pulse {
    last_active_ms: Arc<AtomicU64>,
}

impl Pulse {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn set_active(&self) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        self.last_active_ms.store(now, Ordering::Relaxed);
    }
    fn age_ms(&self) -> u64 {
        let last = self.last_active_ms.load(Ordering::Relaxed);
        if last == 0 {
            return u64::MAX;
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        now.saturating_sub(last)
    }
}

const ACTIVE_INTERVAL: Duration = Duration::from_secs(15);
const BACKGROUND_INTERVAL: Duration = Duration::from_secs(60);
const IDLE_INTERVAL: Duration = Duration::from_secs(5 * 60);

fn cadence_for_age(age_ms: u64) -> Duration {
    if age_ms < 30_000 {
        ACTIVE_INTERVAL
    } else if age_ms < 5 * 60_000 {
        BACKGROUND_INTERVAL
    } else {
        IDLE_INTERVAL
    }
}

pub struct PollerHandle {
    pub pulse: Pulse,
    task: Option<JoinHandle<()>>,
    /// Latest fetched PR table, keyed by head ref. Updated by the
    /// task; read by stack-refresh code to enrich each `Branch`.
    pub latest: Arc<Mutex<std::collections::HashMap<String, PullRequest>>>,
}

impl PollerHandle {
    /// Spawn the per-repo poller task. If the repo has no GitHub
    /// remote (or remote URL doesn't parse), returns an inert handle
    /// — no polling happens but the data slot exists so call sites
    /// don't have to special-case it.
    pub async fn spawn(
        repo_path: PathBuf,
        client: Arc<dyn GhClient>,
        events: EventBus,
        repo_id: String,
    ) -> Self {
        let pulse = Pulse::new();
        // A just-spawned poller is by definition active — the user
        // just added/activated this repo. Without this, the pulse
        // starts at u64::MAX age and the first poll runs at the
        // 5-minute IDLE cadence, which is jarring on a fresh repo
        // ("I added it 5 seconds ago, where are my PRs?").
        pulse.set_active();
        let latest = Arc::new(Mutex::new(std::collections::HashMap::new()));

        let coord = match origin_url(&repo_path).await {
            Ok(Some(url)) => RepoCoordinate::parse(&url),
            _ => None,
        };
        let coord = match coord {
            Some(c) => c,
            None => {
                tracing::info!(
                    repo = %repo_path.display(),
                    "no parseable github remote — skip poller"
                );
                return Self { pulse, task: None, latest };
            }
        };

        let task = tokio::spawn(run_poller(
            coord,
            client,
            events,
            repo_id,
            pulse.clone(),
            latest.clone(),
        ));
        Self { pulse, task: Some(task), latest }
    }

    /// Snapshot of the most recently fetched PR table. Consumed by
    /// the registry's `active_stack()` directly via `self.latest`
    /// today; the public accessor is kept for tests + future CLI use.
    #[allow(dead_code)]
    pub async fn snapshot(&self) -> std::collections::HashMap<String, PullRequest> {
        self.latest.lock().await.clone()
    }
}

impl Drop for PollerHandle {
    fn drop(&mut self) {
        if let Some(t) = self.task.take() {
            t.abort();
        }
    }
}

async fn run_poller(
    coord: RepoCoordinate,
    client: Arc<dyn GhClient>,
    events: EventBus,
    repo_id: String,
    pulse: Pulse,
    latest: Arc<Mutex<std::collections::HashMap<String, PullRequest>>>,
) {
    // First iteration runs immediately.
    let mut backoff_secs = 0u64;
    loop {
        let cadence = cadence_for_age(pulse.age_ms());
        match client.list_open_prs(&coord).await {
            Ok(map) => {
                tracing::debug!(
                    owner = %coord.owner,
                    repo = %coord.repo,
                    n = map.len(),
                    cadence_ms = cadence.as_millis() as u64,
                    "github poll ok"
                );
                {
                    let mut g = latest.lock().await;
                    *g = map;
                }
                events.publish(Event {
                    channel: "prs.updated".into(),
                    data: json!({
                        "repo_id": repo_id,
                        "owner": coord.owner.clone(),
                        "repo": coord.repo.clone(),
                    }),
                });
                backoff_secs = 0;
            }
            Err(err) => {
                // Exponential backoff up to 5 minutes per plan §10.
                backoff_secs = (backoff_secs.max(1) * 2).min(300);
                tracing::warn!(
                    %err,
                    backoff_secs,
                    "github poll failed; will retry after backoff"
                );
            }
        }

        let wait = if backoff_secs > 0 {
            Duration::from_secs(backoff_secs)
        } else {
            cadence
        };
        let mut ticker = interval(wait);
        ticker.tick().await; // returns immediately
        ticker.tick().await; // actual wait
    }
}

/// `git -C <repo> remote get-url origin`. Returns Ok(None) if there's
/// no `origin` remote.
async fn origin_url(repo: &Path) -> Result<Option<String>> {
    let output = Command::new("git")
        .args(["remote", "get-url", "origin"])
        .current_dir(repo)
        .output()
        .await
        .map_err(|e| anyhow!("spawn git remote: {e}"))?;
    if !output.status.success() {
        return Ok(None);
    }
    let url = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if url.is_empty() {
        Ok(None)
    } else {
        Ok(Some(url))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cadence_picks_active_when_recent() {
        assert_eq!(cadence_for_age(1_000), ACTIVE_INTERVAL);
    }
    #[test]
    fn cadence_picks_background_when_minutes_old() {
        assert_eq!(cadence_for_age(2 * 60_000), BACKGROUND_INTERVAL);
    }
    #[test]
    fn cadence_picks_idle_when_very_old() {
        assert_eq!(cadence_for_age(10 * 60_000), IDLE_INTERVAL);
    }
    #[test]
    fn pulse_starts_with_max_age() {
        assert_eq!(Pulse::new().age_ms(), u64::MAX);
    }
    #[test]
    fn pulse_age_is_small_after_set_active() {
        let p = Pulse::new();
        p.set_active();
        assert!(p.age_ms() < 100, "expected <100ms, got {}", p.age_ms());
    }
}
