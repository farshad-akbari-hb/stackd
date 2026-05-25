//! File-diff types. Mirrors DESIGN.md §6 `FileChange` but slimmer —
//! v0.2 surfaces enough for Monaco to render side-by-side; we can
//! grow this when M4 needs per-line review threads.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, TS)]
#[ts(export, export_to = "gui/src/ipc/generated/FileDiff.ts")]
pub struct FileDiff {
    pub old_path: Option<String>,
    pub new_path: Option<String>,
    pub status: FileStatus,
    pub additions: u32,
    pub deletions: u32,
    pub binary: bool,
    pub too_large: bool,
    /// Old file content (None when added or binary/too_large).
    pub old_content: Option<String>,
    /// New file content (None when deleted or binary/too_large).
    pub new_content: Option<String>,
    /// Language hint (file extension) so the GUI can pick a Monaco
    /// language model without a second pass.
    pub language: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, TS)]
#[ts(export, export_to = "gui/src/ipc/generated/FileStatus.ts")]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FileStatus {
    Added,
    Modified,
    Deleted,
    Renamed,
    Copied,
    /// Mode-only change (e.g. chmod +x). No content diff.
    ModeOnly,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, TS)]
#[ts(export, export_to = "gui/src/ipc/generated/DiffMode.ts")]
#[serde(rename_all = "snake_case")]
pub enum DiffMode {
    /// `git diff <parent_branch>...<head>` — changes introduced by
    /// this PR only.
    VsParent,
    /// `git diff <trunk>...<head>` — cumulative effect of every PR
    /// below this one in the stack, plus this one.
    Cumulative,
}
