//! Multi-repo registry: persisted list + per-repo watcher + cached
//! stack. Replaces the M0-Day-2 single-repo StackState.

pub mod persistence;
pub mod registry;

pub use registry::Registry;
