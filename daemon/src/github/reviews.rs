//! Review-thread + comment operations.
//!
//! Lives next to the GhClient because it shares the same auth path.
//! GraphQL is the right path for reads (REST returns flat comment
//! lists; the threading information lives only in GraphQL's
//! `reviewThreads` connection). Posting uses REST (`pulls/.../reviews`
//! with `event: APPROVE|REQUEST_CHANGES|COMMENT`) since that's where
//! the pending-comments-collection-then-submit semantics live.
//!
//! v0.7 ships the trait + MockReviewClient. Real GraphQL reads land
//! in v1.0 polish — adding octocrab GraphQL queries is mechanical
//! once we have a real PR to test against.

use anyhow::Result;
use async_trait::async_trait;
use stackd_shared::{ReviewComment, ReviewEvent, ReviewThread};

#[async_trait]
pub trait ReviewClient: Send + Sync {
    async fn list_threads(
        &self,
        owner: &str,
        repo: &str,
        pr_number: u32,
    ) -> Result<Vec<ReviewThread>>;

    async fn post_comment(
        &self,
        owner: &str,
        repo: &str,
        pr_number: u32,
        file_path: &str,
        line: u32,
        body: &str,
    ) -> Result<ReviewComment>;

    /// Reply to an existing review thread. Daemon-side is complete;
    /// the React reply UI is M4 deferral D25 (lands in v1.1).
    #[allow(dead_code)]
    async fn reply_to_thread(
        &self,
        owner: &str,
        repo: &str,
        pr_number: u32,
        thread_id: &str,
        body: &str,
    ) -> Result<ReviewComment>;

    async fn submit_review(
        &self,
        owner: &str,
        repo: &str,
        pr_number: u32,
        event: ReviewEvent,
        body: Option<&str>,
    ) -> Result<()>;
}

// ---- Mock ---------------------------------------------------------------

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Default, Clone)]
pub struct MockReviewClient {
    /// (owner, repo, pr_number) → threads.
    threads: Arc<Mutex<HashMap<(String, String, u32), Vec<ReviewThread>>>>,
    /// Recorded review submissions for tests.
    pub submissions: Arc<Mutex<Vec<(String, String, u32, ReviewEvent, Option<String>)>>>,
    counter: Arc<Mutex<u64>>,
}

impl MockReviewClient {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn seed_thread(&self, owner: &str, repo: &str, pr: u32, thread: ReviewThread) {
        self.threads
            .lock()
            .unwrap()
            .entry((owner.into(), repo.into(), pr))
            .or_default()
            .push(thread);
    }
    fn next_id(&self) -> String {
        let mut c = self.counter.lock().unwrap();
        *c += 1;
        format!("mock-{:08x}", *c)
    }
}

#[async_trait]
impl ReviewClient for MockReviewClient {
    async fn list_threads(
        &self,
        owner: &str,
        repo: &str,
        pr_number: u32,
    ) -> Result<Vec<ReviewThread>> {
        Ok(self
            .threads
            .lock()
            .unwrap()
            .get(&(owner.into(), repo.into(), pr_number))
            .cloned()
            .unwrap_or_default())
    }

    async fn post_comment(
        &self,
        owner: &str,
        repo: &str,
        pr_number: u32,
        file_path: &str,
        line: u32,
        body: &str,
    ) -> Result<ReviewComment> {
        let id = self.next_id();
        let comment = ReviewComment {
            id: id.clone(),
            author: "you".into(),
            body: body.into(),
            created_at: "now".into(),
        };
        let thread = ReviewThread {
            id: format!("thr-{id}"),
            file_path: file_path.into(),
            line,
            side: "RIGHT".into(),
            is_resolved: false,
            is_outdated: false,
            comments: vec![comment.clone()],
        };
        self.seed_thread(owner, repo, pr_number, thread);
        Ok(comment)
    }

    async fn reply_to_thread(
        &self,
        owner: &str,
        repo: &str,
        pr_number: u32,
        thread_id: &str,
        body: &str,
    ) -> Result<ReviewComment> {
        let id = self.next_id();
        let comment = ReviewComment {
            id: id.clone(),
            author: "you".into(),
            body: body.into(),
            created_at: "now".into(),
        };
        if let Some(threads) = self
            .threads
            .lock()
            .unwrap()
            .get_mut(&(owner.into(), repo.into(), pr_number))
        {
            if let Some(t) = threads.iter_mut().find(|t| t.id == thread_id) {
                t.comments.push(comment.clone());
            }
        }
        Ok(comment)
    }

    async fn submit_review(
        &self,
        owner: &str,
        repo: &str,
        pr_number: u32,
        event: ReviewEvent,
        body: Option<&str>,
    ) -> Result<()> {
        self.submissions.lock().unwrap().push((
            owner.into(),
            repo.into(),
            pr_number,
            event,
            body.map(|s| s.into()),
        ));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn post_and_list_round_trips() {
        let c = MockReviewClient::new();
        c.post_comment("o", "r", 1, "a.txt", 5, "hi").await.unwrap();
        let threads = c.list_threads("o", "r", 1).await.unwrap();
        assert_eq!(threads.len(), 1);
        assert_eq!(threads[0].comments.len(), 1);
        assert_eq!(threads[0].comments[0].body, "hi");
    }

    #[tokio::test]
    async fn submit_review_is_recorded() {
        let c = MockReviewClient::new();
        c.submit_review("o", "r", 1, ReviewEvent::Approve, Some("LGTM"))
            .await
            .unwrap();
        let s = c.submissions.lock().unwrap().clone();
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].3, ReviewEvent::Approve);
        assert_eq!(s[0].4.as_deref(), Some("LGTM"));
    }
}
