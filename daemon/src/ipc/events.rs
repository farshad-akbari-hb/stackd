//! Server-side event bus.
//!
//! Each subscription is one task that reads from a `broadcast::Receiver`
//! and writes `event` notifications onto its connection's send queue.
//! For M0 Day 1 we have a single channel — `test_tick` — emitting a
//! counter once per second. Real channels (`stack.updated`, etc.)
//! arrive in M0 Day 2.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::broadcast;

/// An event ready to be fanned out to subscribers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Event {
    pub channel: String,
    pub data: Value,
}

/// The single bus the daemon uses. Cloneable; senders write, the
/// subscription task wraps each recipient in its own `Receiver`.
#[derive(Debug, Clone)]
pub struct EventBus {
    sender: broadcast::Sender<Event>,
}

impl EventBus {
    /// `capacity` is the broadcast channel's slow-consumer buffer.
    /// 256 covers ~4 minutes of `test_tick` (1/sec) before a slow
    /// subscriber misses messages — fine for M0.
    pub fn new(capacity: usize) -> Self {
        let (sender, _) = broadcast::channel(capacity);
        Self { sender }
    }

    pub fn publish(&self, event: Event) {
        // Returns Err if there are no subscribers — that's fine, just drop.
        let _ = self.sender.send(event);
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.sender.subscribe()
    }
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new(256)
    }
}
