//! Stack and Branch model. Mirrored into TypeScript via ts-rs.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::PullRequest;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, TS)]
#[ts(export, export_to = "gui/src/ipc/generated/Stack.ts")]
pub struct Stack {
    pub repo_path: String,
    pub trunk: String,
    pub branches: Vec<Branch>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, TS)]
#[ts(export, export_to = "gui/src/ipc/generated/Branch.ts")]
pub struct Branch {
    pub name: String,
    pub parent: Option<String>,
    #[serde(default)]
    pub children: Vec<String>,
    #[serde(default)]
    pub is_current: bool,
    /// GitHub PR for this branch, if any. Populated by the M1 W2
    /// poller. Older Stack snapshots without this field deserialize
    /// fine thanks to #[serde(default)].
    #[serde(default)]
    pub pr: Option<PullRequest>,
}

impl Stack {
    pub fn find(&self, name: &str) -> Option<&Branch> {
        self.branches.iter().find(|b| b.name == name)
    }
    pub fn current(&self) -> Option<&Branch> {
        self.branches.iter().find(|b| b.is_current)
    }
}
