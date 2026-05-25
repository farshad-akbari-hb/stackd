//! Per-repo cached stack state.
//!
//! For M0 Day 2 we hold a single `Option<RepoEntry>` — multi-repo
//! arrives in M1 Week 1. Wrapped in `Arc<Mutex<...>>` so IPC handlers
//! and the FS watcher refresh task can both touch it.

use std::path::PathBuf;
use std::sync::Arc;

use stackd_shared::Stack;
use tokio::sync::Mutex;

#[derive(Debug, Clone)]
pub struct RepoEntry {
    pub path: PathBuf,
    /// Latest known stack. None until the first successful refresh.
    pub stack: Option<Stack>,
}

#[derive(Debug, Clone, Default)]
pub struct StackState {
    active: Arc<Mutex<Option<RepoEntry>>>,
}

impl StackState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Path of the active repo, if one is set. Used by the multi-
    /// repo `repos.list` path landing in M1.
    #[allow(dead_code)]
    pub async fn active_path(&self) -> Option<PathBuf> {
        self.active.lock().await.as_ref().map(|e| e.path.clone())
    }

    pub async fn snapshot(&self) -> Option<Stack> {
        self.active
            .lock()
            .await
            .as_ref()
            .and_then(|e| e.stack.clone())
    }

    pub async fn set_active(&self, path: PathBuf) {
        let mut guard = self.active.lock().await;
        *guard = Some(RepoEntry { path, stack: None });
    }

    /// Replace the cached `Stack`. Path must match the currently
    /// active repo, otherwise the update is silently dropped (the
    /// user switched mid-refresh).
    pub async fn set_stack(&self, path: &std::path::Path, stack: Stack) {
        let mut guard = self.active.lock().await;
        if let Some(entry) = guard.as_mut() {
            if entry.path == path {
                entry.stack = Some(stack);
            }
        }
    }
}
