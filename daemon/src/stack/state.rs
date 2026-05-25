//! Per-repo cached stack state.
//!
//! Two modes, picked at construction:
//!   - Standalone — `StackState::new()` holds its own
//!     `Option<Stack>`. Used for ad-hoc/test invocations.
//!   - Callback   — `StackState::with_callback(f)` forwards every
//!     refresh to the closure. The repos::Registry uses this so the
//!     watcher updates land in the right entry in the multi-repo map.

use std::path::PathBuf;
use std::sync::Arc;

use stackd_shared::Stack;
use tokio::sync::Mutex;

#[derive(Clone)]
pub struct StackState {
    inner: Arc<StackStateInner>,
}

struct StackStateInner {
    standalone: Mutex<Option<StandaloneEntry>>,
    callback: Option<Box<dyn Fn(&std::path::Path, Stack) + Send + Sync>>,
}

#[derive(Debug, Clone)]
struct StandaloneEntry {
    path: PathBuf,
    stack: Option<Stack>,
}

impl Default for StackState {
    fn default() -> Self {
        Self::new()
    }
}

impl StackState {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(StackStateInner {
                standalone: Mutex::new(None),
                callback: None,
            }),
        }
    }

    pub fn with_callback<F>(callback: F) -> Self
    where
        F: Fn(&std::path::Path, Stack) + Send + Sync + 'static,
    {
        Self {
            inner: Arc::new(StackStateInner {
                standalone: Mutex::new(None),
                callback: Some(Box::new(callback)),
            }),
        }
    }

    /// Standalone-mode getter. Returns None when the callback variant
    /// is in use (the registry owns the cache then). The methods.rs
    /// stack.get handler now reads from the registry instead, so this
    /// is kept for back-compat + tests only.
    #[allow(dead_code)]
    pub async fn snapshot(&self) -> Option<Stack> {
        self.inner.standalone.lock().await.as_ref().and_then(|e| e.stack.clone())
    }

    /// Standalone-mode path getter.
    #[allow(dead_code)]
    pub async fn active_path(&self) -> Option<PathBuf> {
        self.inner.standalone.lock().await.as_ref().map(|e| e.path.clone())
    }

    /// Standalone-mode bootstrap. Only used by tests.
    #[allow(dead_code)]
    pub async fn set_active(&self, path: PathBuf) {
        let mut guard = self.inner.standalone.lock().await;
        *guard = Some(StandaloneEntry { path, stack: None });
    }

    /// Apply a refresh. In standalone mode this updates the cached
    /// entry; in callback mode it forwards to the closure.
    pub async fn set_stack(&self, path: &std::path::Path, stack: Stack) {
        if let Some(cb) = self.inner.callback.as_ref() {
            cb(path, stack);
            return;
        }
        let mut guard = self.inner.standalone.lock().await;
        if let Some(entry) = guard.as_mut() {
            if entry.path == path {
                entry.stack = Some(stack);
            }
        }
    }
}
