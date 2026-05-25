//! In-memory repo registry — wraps `PersistedRegistry` with a
//! per-repo `RepoState` (cached stack + active watcher).
//!
//! Concurrency: single `tokio::sync::Mutex<RegistryInner>`. The
//! registry is touched at a low rate (user clicks "add repo" once in
//! a while; watcher refreshes per-second at most) so contention is
//! immaterial.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{anyhow, Result};
use stackd_shared::{RepoList, RepoSummary, Stack};
use tokio::sync::Mutex;

use super::persistence::{self, PersistedRegistry, PersistedRepo};
use crate::github::{GhClient, PollerHandle};
use crate::ipc::EventBus;
use crate::stack::StackWatcher;

#[derive(Clone)]
pub struct Registry {
    inner: Arc<Mutex<RegistryInner>>,
    events: EventBus,
    /// Shared GitHub client. Trait object so the daemon can swap
    /// between Mock and Octocrab without per-call branching. Cheap
    /// `Arc::clone` per spawned poller.
    gh: Arc<dyn GhClient>,
}

struct RegistryInner {
    repos: HashMap<String, RepoEntry>,
    /// Insertion order so the UI lists repos consistently.
    order: Vec<String>,
    active_id: Option<String>,
}

struct RepoEntry {
    persisted: PersistedRepo,
    stack: Option<Stack>,
    /// Drop = abort watcher tasks.
    watcher: Option<StackWatcher>,
    /// Per-repo GitHub poller. None when there's no parseable remote.
    poller: Option<PollerHandle>,
}

impl Registry {
    pub fn new(events: EventBus, gh: Arc<dyn GhClient>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(RegistryInner {
                repos: HashMap::new(),
                order: Vec::new(),
                active_id: None,
            })),
            events,
            gh,
        }
    }

    /// Load the persisted registry and spawn watchers for each repo.
    /// Errors loading a single repo are logged + the repo is dropped
    /// from the live registry; the bad entry remains on disk for
    /// inspection.
    pub async fn bootstrap(&self) -> Result<()> {
        let persisted = persistence::load().await?;
        let mut guard = self.inner.lock().await;
        for entry in persisted.repos.iter() {
            match StackWatcher::start(
                entry.path.clone(),
                stack_state_for(entry.id.clone(), self.clone()),
                self.events.clone(),
            ) {
                Ok(watcher) => {
                    let poller = PollerHandle::spawn(
                        entry.path.clone(),
                        self.gh.clone(),
                        self.events.clone(),
                        entry.id.clone(),
                    )
                    .await;
                    guard.repos.insert(
                        entry.id.clone(),
                        RepoEntry {
                            persisted: entry.clone(),
                            stack: None,
                            watcher: Some(watcher),
                            poller: Some(poller),
                        },
                    );
                    guard.order.push(entry.id.clone());
                }
                Err(err) => {
                    tracing::warn!(?err, path = %entry.path.display(), "skip bad registry entry");
                }
            }
        }
        guard.active_id = persisted.active_id.filter(|id| guard.repos.contains_key(id));
        if guard.active_id.is_none() {
            guard.active_id = guard.order.first().cloned();
        }
        Ok(())
    }

    /// Add a repo to the registry. Verifies `.git/` exists. Persists
    /// to disk. Spawns a watcher. Idempotent: adding the same path
    /// twice just returns the existing id.
    pub async fn add(&self, path: PathBuf) -> Result<RepoSummary> {
        let canonical = path
            .canonicalize()
            .map_err(|e| anyhow!("canonicalize {:?}: {e}", path))?;
        if !canonical.join(".git").exists() {
            return Err(anyhow!("not a git repo: {canonical:?}"));
        }
        let id = persistence::id_for_path(&canonical);
        let display_name = canonical
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "repo".into());
        let persisted = PersistedRepo {
            id: id.clone(),
            path: canonical.clone(),
            display_name: display_name.clone(),
        };

        {
            let mut guard = self.inner.lock().await;
            if guard.repos.contains_key(&id) {
                return Ok(self.summary_locked(&id, &guard));
            }
            let watcher = StackWatcher::start(
                canonical.clone(),
                stack_state_for(id.clone(), self.clone()),
                self.events.clone(),
            )?;
            let poller = PollerHandle::spawn(
                canonical.clone(),
                self.gh.clone(),
                self.events.clone(),
                id.clone(),
            )
            .await;
            guard.repos.insert(
                id.clone(),
                RepoEntry {
                    persisted: persisted.clone(),
                    stack: None,
                    watcher: Some(watcher),
                    poller: Some(poller),
                },
            );
            guard.order.push(id.clone());
            if guard.active_id.is_none() {
                guard.active_id = Some(id.clone());
            }
        }
        self.persist().await?;
        Ok(RepoSummary {
            id,
            path: canonical.to_string_lossy().into_owned(),
            display_name,
            watching: true,
            stack: None,
        })
    }

    pub async fn remove(&self, id: &str) -> Result<()> {
        {
            let mut guard = self.inner.lock().await;
            guard.repos.remove(id);
            guard.order.retain(|x| x != id);
            if guard.active_id.as_deref() == Some(id) {
                guard.active_id = guard.order.first().cloned();
            }
        }
        self.persist().await?;
        Ok(())
    }

    pub async fn set_active(&self, id: &str) -> Result<()> {
        let mut guard = self.inner.lock().await;
        if !guard.repos.contains_key(id) {
            return Err(anyhow!("unknown repo id: {id}"));
        }
        // Bump the new active repo's pulse so the poller switches to
        // the 15s cadence.
        if let Some(entry) = guard.repos.get(id) {
            if let Some(p) = entry.poller.as_ref() {
                p.pulse.set_active();
            }
        }
        guard.active_id = Some(id.to_string());
        drop(guard);
        self.persist().await
    }

    pub async fn list(&self) -> RepoList {
        let guard = self.inner.lock().await;
        let repos = guard
            .order
            .iter()
            .filter_map(|id| guard.repos.get(id).map(|e| self.summary_from_entry(id, e)))
            .collect();
        RepoList { repos, active_id: guard.active_id.clone() }
    }

    pub async fn active_path(&self) -> Option<PathBuf> {
        let guard = self.inner.lock().await;
        let id = guard.active_id.as_ref()?;
        guard.repos.get(id).map(|e| e.persisted.path.clone())
    }

    /// Treat "the UI just asked for the active repo's stack" as a
    /// signal that the user is looking at it — bump the poller's
    /// pulse so polling stays at ACTIVE cadence. Without this, the
    /// pulse decays from set_active and the poller backs off to
    /// BACKGROUND/IDLE even while the user is staring at the tree.
    pub async fn bump_active_pulse(&self) {
        let guard = self.inner.lock().await;
        let Some(id) = guard.active_id.as_ref() else { return };
        if let Some(entry) = guard.repos.get(id) {
            if let Some(p) = entry.poller.as_ref() {
                p.pulse.set_active();
            }
        }
    }

    pub async fn active_stack(&self) -> Option<Stack> {
        let (mut stack, prs) = {
            let guard = self.inner.lock().await;
            let id = guard.active_id.as_ref()?;
            let entry = guard.repos.get(id)?;
            let prs_handle = entry.poller.as_ref().map(|p| p.latest.clone());
            (entry.stack.clone()?, prs_handle)
        };
        if let Some(prs_mu) = prs {
            let prs = prs_mu.lock().await;
            for branch in stack.branches.iter_mut() {
                if let Some(pr) = prs.get(&branch.name).cloned() {
                    branch.pr = Some(pr);
                }
            }
        }
        Some(stack)
    }

    /// Called by `StackWatcher` after a refresh. Replaces the cached
    /// stack iff the path still matches (the repo may have been
    /// removed concurrently).
    pub async fn set_stack(&self, id: &str, path: &Path, stack: Stack) {
        let mut guard = self.inner.lock().await;
        if let Some(entry) = guard.repos.get_mut(id) {
            if entry.persisted.path == path {
                entry.stack = Some(stack);
            }
        }
    }

    async fn persist(&self) -> Result<()> {
        let guard = self.inner.lock().await;
        let persisted = PersistedRegistry {
            repos: guard.order.iter().filter_map(|id| guard.repos.get(id).map(|e| e.persisted.clone())).collect(),
            active_id: guard.active_id.clone(),
        };
        drop(guard);
        persistence::save(&persisted).await
    }

    fn summary_locked(&self, id: &str, guard: &RegistryInner) -> RepoSummary {
        let e = guard.repos.get(id).expect("id present");
        self.summary_from_entry(id, e)
    }

    fn summary_from_entry(&self, id: &str, e: &RepoEntry) -> RepoSummary {
        RepoSummary {
            id: id.to_string(),
            path: e.persisted.path.to_string_lossy().into_owned(),
            display_name: e.persisted.display_name.clone(),
            watching: e.watcher.is_some(),
            stack: e.stack.clone(),
        }
    }
}

/// Adapter shim so the existing `StackWatcher` API (which expects a
/// `StackState` trait with `set_stack`) can route updates back into
/// the registry. M1 W2 cleans this up by collapsing StackState into
/// Registry.
pub(crate) fn stack_state_for(id: String, registry: Registry) -> crate::stack::StackState {
    crate::stack::StackState::with_callback(move |path, stack| {
        let registry = registry.clone();
        let id = id.clone();
        let path = path.to_path_buf();
        tokio::spawn(async move {
            registry.set_stack(&id, &path, stack).await;
        });
    })
}
