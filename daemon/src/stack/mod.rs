//! Stack subsystem.
//!
//! Module split:
//!   - `adapter`  shells out to `git-spice log short --json` and
//!                parses the result into our shared `Stack`.
//!   - `state`    holds the in-memory cached stack for the active repo.
//!   - `watcher`  notify-debouncer that triggers refreshes on FS
//!                changes under `.git/`.

pub mod adapter;
pub mod state;
pub mod watcher;

pub use state::StackState;
pub use watcher::StackWatcher;
