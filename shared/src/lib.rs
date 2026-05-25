//! Types shared between the stackd daemon and the Tauri shell.
//!
//! Keep this crate dependency-light. Heavy types (PullRequest with
//! GitHub-specific enums, MergeOp FSM states) will land in their own
//! modules. Everything reachable here must derive Serialize +
//! Deserialize since both sides ship JSON.

pub mod stack;

pub use stack::{Branch, Stack};

/// Crate-level version string, used by the daemon's startup banner
/// and later by the IPC handshake to negotiate compatibility.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_non_empty() {
        assert!(!version().is_empty());
    }
}
