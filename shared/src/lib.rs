//! Types shared between the stackd daemon and the Tauri shell.
//!
//! M0 Day 0 stub. Real IPC types (Stack, Branch, PullRequest, MergeOp,
//! ...) arrive in M0 Day 1+ (Phase 2). See DESIGN.md §3 and
//! IMPLEMENTATION-PLAN.md §3 (Week 1).

/// Crate-level version string, used by the daemon's startup banner and
/// later by the IPC handshake to negotiate compatibility.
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
