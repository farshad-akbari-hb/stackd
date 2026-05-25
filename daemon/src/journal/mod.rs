//! Journal subsystem — SQLite-backed durable log of every merge_op
//! and its per-branch FSM transitions.

pub mod schema;
pub mod store;

pub use store::{Journal, MergeOpRecord, PerBranchRecord};
