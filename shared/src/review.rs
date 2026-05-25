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

/// A pending inline-review comment, ready to be bundled into a review
/// submission. Mirrors GitHub's draft-review-comment shape one-to-one:
/// `path` is repo-relative, `line` is the line in the file the comment
/// anchors to, `side` is "LEFT" for BASE/old or "RIGHT" for HEAD/new.
///
/// The GUI's pending-review buffer holds a `Vec<DraftComment>`;
/// `ReviewClient::submit_review` accepts the same vec and forwards it
/// to GitHub's `POST /pulls/{n}/reviews` endpoint, which atomically
/// creates the review with all comments attached (one notification
/// for the reviewee, not one per comment).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, TS)]
#[ts(export, export_to = "gui/src/ipc/generated/DraftComment.ts")]
pub struct DraftComment {
    pub path: String,
    pub line: u32,
    pub side: String,
    pub body: String,
}
