//! Merge subsystem — M0 Day 5 happy path.
//!
//! Module split:
//!   adapter      — GhAdapter + GsAdapter traits, real + mock impls.
//!   orchestrator — the Day 5 happy-path sequence (no FSM, no
//!                  journal — those land in M3).
//!
//! Re-exports keep the call site at `merge::*`.

pub mod adapter;
pub mod driver;
pub mod fsm;
pub mod lock;
pub mod orchestrator;

#[cfg(test)]
mod invariants;

pub use adapter::{CallRecorder, MockGh, MockGs, RealGh, RealGs};
pub use driver::{
    abort_paused, merge_stack, recover_in_flight, resume_paused, CancelToken,
    StackMergeRequest,
};
// `StackMergeOutcome` is used implicitly by IPC serialization (via
// `serde_json::json!`) — no caller names the type today. Kept on the
// re-export surface for the v1.1 CLI and external consumers.
#[allow(unused_imports)]
pub use driver::StackMergeOutcome;
pub use orchestrator::{run_happy_path, MergeRequest};

// Forward-looking re-exports — consumed by tests + the CLI in v1.1.
#[allow(unused_imports)]
pub use adapter::{GhAdapter, GsAdapter, MockCall};
#[allow(unused_imports)]
pub use orchestrator::MergeReport;
