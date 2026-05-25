//! Review threads + comments. Mirrors DESIGN.md §6's ReviewThread.
//! v0.7 ships full read + post; resolve/reply ship at v1.0.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, TS)]
#[ts(export, export_to = "gui/src/ipc/generated/ReviewThread.ts")]
pub struct ReviewThread {
    pub id: String,
    pub file_path: String,
    pub line: u32,
    /// "LEFT" (BASE side) or "RIGHT" (HEAD side).
    pub side: String,
    pub is_resolved: bool,
    pub is_outdated: bool,
    pub comments: Vec<ReviewComment>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, TS)]
#[ts(export, export_to = "gui/src/ipc/generated/ReviewComment.ts")]
pub struct ReviewComment {
    pub id: String,
    pub author: String,
    pub body: String,
    /// ISO-8601.
    pub created_at: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, TS)]
#[ts(export, export_to = "gui/src/ipc/generated/ReviewEvent.ts")]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReviewEvent {
    Approve,
    RequestChanges,
    Comment,
}
