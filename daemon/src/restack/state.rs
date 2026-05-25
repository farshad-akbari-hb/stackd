//! Shape of the restack subsystem's externally-visible state.
//!
//! M0 Day 4 surfaces only what the spike needs: are we in a conflict?
//! If so, which file(s), and what are the three stages? The full FSM
//! arrives in M5 Week 15 (DESIGN.md §7).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RestackState {
    /// Nothing in flight; the working tree is clean.
    Idle,
    /// Rebase is paused on a conflict. The vector lists every file
    /// still in stage form.
    Conflict {
        files: Vec<ConflictFile>,
    },
    /// Last attempt to continue produced an error we couldn't auto-
    /// recover from. The user sees the stderr.
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConflictFile {
    pub path: String,
    pub base: Option<String>,
    pub ours: Option<String>,
    pub theirs: Option<String>,
}
