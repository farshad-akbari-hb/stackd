//! Repo registry types — persisted to ~/.config/stackd/repos.json and
//! exposed over IPC (`repos.list`).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, TS)]
#[ts(export, export_to = "gui/src/ipc/generated/RepoSummary.ts")]
pub struct RepoSummary {
    /// Stable identifier derived from the absolute path; suitable for
    /// IPC routing (`stack.get(repo_id)` arrives in M1 W2).
    pub id: String,
    pub path: String,
    /// User-visible name (defaults to the repo dir's basename).
    pub display_name: String,
    /// True when the daemon currently has a watcher running on it.
    #[serde(default)]
    pub watching: bool,
    /// Latest stack snapshot (None until first refresh).
    #[serde(default)]
    pub stack: Option<crate::Stack>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, TS)]
#[ts(export, export_to = "gui/src/ipc/generated/RepoList.ts")]
pub struct RepoList {
    pub repos: Vec<RepoSummary>,
    /// `id` of the repo currently in the UI's focus, if any.
    #[serde(default)]
    pub active_id: Option<String>,
}
