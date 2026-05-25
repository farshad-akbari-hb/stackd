//! Advisory lock via GitHub PR labels.
//!
//! Per DESIGN.md §8: before starting a merge, add a `stackd-merging:
//! {username}` label to the bottom PR. The label is the lock; a
//! second teammate's daemon sees it and refuses to start until it's
//! gone. We re-read after writing to confirm the label landed in our
//! turn (handles concurrent adds by deterministic tie-break on
//! username — alphabetical lowest wins).
//!
//! All label operations route through the existing `GhAdapter` so
//! tests can drive them without GitHub.

use anyhow::{anyhow, Result};
use async_trait::async_trait;

const PREFIX: &str = "stackd-merging:";

#[async_trait]
pub trait LabelAdapter: Send + Sync {
    async fn list_labels(&self, repo: &str, pr_number: u32) -> Result<Vec<String>>;
    async fn add_label(&self, repo: &str, pr_number: u32, label: &str) -> Result<()>;
    async fn remove_label(&self, repo: &str, pr_number: u32, label: &str) -> Result<()>;
}

/// Try to acquire the lock. Returns:
///   - Ok(()) when we own it
///   - Err with the existing holder when someone else holds it
pub async fn acquire(
    adapter: &dyn LabelAdapter,
    repo: &str,
    pr_number: u32,
    username: &str,
) -> Result<()> {
    let existing = adapter.list_labels(repo, pr_number).await?;
    let existing_holders: Vec<String> = existing
        .iter()
        .filter_map(|l| l.strip_prefix(PREFIX).map(|s| s.to_string()))
        .collect();

    if !existing_holders.is_empty() {
        return Err(anyhow!(
            "merge lock held by {}",
            existing_holders.join(", ")
        ));
    }

    let our_label = format!("{PREFIX}{username}");
    adapter.add_label(repo, pr_number, &our_label).await?;

    // Re-read. If multiple concurrent acquires landed, deterministic
    // tie-break: alphabetically-lowest username wins.
    let after = adapter.list_labels(repo, pr_number).await?;
    let holders: Vec<String> = after
        .iter()
        .filter_map(|l| l.strip_prefix(PREFIX).map(|s| s.to_string()))
        .collect();
    if holders.len() > 1 {
        let mut sorted = holders.clone();
        sorted.sort();
        let winner = &sorted[0];
        if winner != username {
            // We lost — clean up our own label and surface the conflict.
            adapter.remove_label(repo, pr_number, &our_label).await.ok();
            return Err(anyhow!(
                "merge lock race lost to {winner}; existing holders: {}",
                holders.join(", ")
            ));
        }
    }
    Ok(())
}

pub async fn release(
    adapter: &dyn LabelAdapter,
    repo: &str,
    pr_number: u32,
    username: &str,
) -> Result<()> {
    adapter
        .remove_label(repo, pr_number, &format!("{PREFIX}{username}"))
        .await
}

// ---- Mock for tests + offline mode ---------------------------------------

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Default, Clone)]
pub struct MockLabelAdapter {
    pub labels: Arc<Mutex<HashMap<(String, u32), Vec<String>>>>,
}

impl MockLabelAdapter {
    pub fn new() -> Self {
        Self::default()
    }
    /// Seed an existing label for "lock held by someone else"
    /// scenarios in tests. Used by INV-4 — the runtime never calls
    /// this.
    #[allow(dead_code)]
    pub fn preload(&self, repo: &str, pr: u32, label: &str) {
        self.labels
            .lock()
            .unwrap()
            .entry((repo.to_string(), pr))
            .or_default()
            .push(label.to_string());
    }
}

#[async_trait]
impl LabelAdapter for MockLabelAdapter {
    async fn list_labels(&self, repo: &str, pr_number: u32) -> Result<Vec<String>> {
        Ok(self
            .labels
            .lock()
            .unwrap()
            .get(&(repo.to_string(), pr_number))
            .cloned()
            .unwrap_or_default())
    }
    async fn add_label(&self, repo: &str, pr_number: u32, label: &str) -> Result<()> {
        self.labels
            .lock()
            .unwrap()
            .entry((repo.to_string(), pr_number))
            .or_default()
            .push(label.to_string());
        Ok(())
    }
    async fn remove_label(&self, repo: &str, pr_number: u32, label: &str) -> Result<()> {
        if let Some(v) = self
            .labels
            .lock()
            .unwrap()
            .get_mut(&(repo.to_string(), pr_number))
        {
            v.retain(|l| l != label);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn acquires_when_no_label_held() {
        let adapter = MockLabelAdapter::new();
        acquire(&adapter, "o/r", 10, "alice").await.unwrap();
        let labels = adapter.list_labels("o/r", 10).await.unwrap();
        assert_eq!(labels, vec!["stackd-merging:alice".to_string()]);
    }

    #[tokio::test]
    async fn refuses_when_someone_else_holds() {
        let adapter = MockLabelAdapter::new();
        adapter.preload("o/r", 10, "stackd-merging:bob");
        let res = acquire(&adapter, "o/r", 10, "alice").await;
        assert!(res.is_err());
    }

    #[tokio::test]
    async fn release_drops_our_label() {
        let adapter = MockLabelAdapter::new();
        acquire(&adapter, "o/r", 10, "alice").await.unwrap();
        release(&adapter, "o/r", 10, "alice").await.unwrap();
        assert!(adapter.list_labels("o/r", 10).await.unwrap().is_empty());
    }
}
