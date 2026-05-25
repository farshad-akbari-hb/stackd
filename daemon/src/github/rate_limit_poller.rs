//! Periodic GitHub rate-limit poller.
//!
//! One global task (not per-repo — rate limits are per-token, not
//! per-repo). Calls `GhClient::rate_limits()` every `INTERVAL` and
//! publishes the snapshot on the `rate_limit.updated` channel for the
//! GUI's RateLimitChip to consume.
//!
//! `GET /rate_limit` is itself exempt from rate limits (per the
//! GitHub REST docs), so this never adds back-pressure to the very
//! quotas it's reporting.
//!
//! Fail-soft: if a poll errors we log at debug and try again next
//! tick. We do NOT publish stale data — the GUI keeps the last good
//! snapshot until a fresh one lands.
//!
//! No "low remaining" event channel here in v1: the chip itself
//! changes color based on remaining, so the warning is visible
//! without a toast. If a toast library lands later, the threshold
//! crossing is trivial to add as a second event.

use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use tokio::task::JoinHandle;
use tokio::time::interval;

use super::client::GhClient;
use crate::ipc::{Event, EventBus};

/// How often to poll `GET /rate_limit`. The endpoint is free, but
/// hammering it would still generate needless HTTPS traffic. 60s
/// matches GitHub's own UI cadence and is plenty for catching a
/// quota dip in time to react.
const INTERVAL: Duration = Duration::from_secs(60);

/// Spawn the rate-limit poller. Returns a handle so the daemon can
/// abort on shutdown (currently unused — the daemon is single-bin
/// and the OS reaps on exit — but kept for symmetry with the per-
/// repo PR poller).
pub fn spawn_rate_limit_poller(client: Arc<dyn GhClient>, events: EventBus) -> JoinHandle<()> {
    tokio::spawn(async move {
        // The interval ticks immediately on first poll() so the GUI
        // gets a snapshot as soon as it subscribes — no 60s blind
        // window after startup.
        let mut ticker = interval(INTERVAL);
        loop {
            ticker.tick().await;
            match client.rate_limits().await {
                Ok(report) => {
                    // serde_json::to_value can only fail if the type
                    // serializes badly — RateLimitReport derives
                    // Serialize so it won't.
                    let data = json!(report);
                    events.publish(Event {
                        channel: "rate_limit.updated".to_string(),
                        data,
                    });
                }
                Err(err) => {
                    // Don't spam at warn — transient network blips
                    // shouldn't fill the daemon log. The GUI's
                    // "fetched X ago" label is the user-visible
                    // signal that polls have stopped landing.
                    tracing::debug!(%err, "rate_limit poll failed");
                }
            }
        }
    })
}
