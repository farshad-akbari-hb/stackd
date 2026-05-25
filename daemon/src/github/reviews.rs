//! Review-thread + comment operations.
//!
//! Lives next to the GhClient because it shares the same auth path.
//! GraphQL is the right path for reads (REST returns flat comment
//! lists; the threading information lives only in GraphQL's
//! `reviewThreads` connection). Posting uses REST (`pulls/.../reviews`
//! with `event: APPROVE|REQUEST_CHANGES|COMMENT`) since that's where
//! the pending-comments-collection-then-submit semantics live.
//!
//! v0.7 shipped the trait + MockReviewClient. v1.1 (this commit) adds
//! `OctocrabReviewClient` — a thin REST-via-octocrab impl that covers
//! the three write paths users actually exercise:
//!
//!   * `submit_review` (Approve / Request changes / Comment) with
//!     optional bundled inline comments — one POST creates the review
//!     and all its comments atomically, which is what GitHub's own UI
//!     does and what produces a single notification rather than N.
//!   * `post_comment` for standalone one-off comments via the
//!     Conversation form. Requires the PR head SHA, fetched lazily.
//!   * `list_threads` reconstructs threads from REST's flat comment
//!     list by walking `in_reply_to_id`. Lacks resolved/outdated state
//!     (GraphQL-only); a v1.2 follow-up swaps in GraphQL for reads.

use anyhow::{anyhow, Result};
use async_trait::async_trait;
use stackd_shared::{DraftComment, ReviewComment, ReviewEvent, ReviewThread};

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

    /// Submit a review with optional bundled inline comments. Passing
    /// an empty `comments` vec is fine — gives you a verdict-only
    /// review (Approve with no notes, for example).
    ///
    /// All comments in `comments` post atomically with the review, so
    /// the reviewee gets one notification. The pending-review UI in
    /// the GUI accumulates drafts client-side and hands them all here.
    async fn submit_review(
        &self,
        owner: &str,
        repo: &str,
        pr_number: u32,
        event: ReviewEvent,
        body: Option<&str>,
        comments: Vec<DraftComment>,
    ) -> Result<()>;
}

// ---- Mock ---------------------------------------------------------------

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// One recorded `submit_review` call, kept around for test
/// introspection. Mirrors the trait's parameters verbatim. Fields are
/// pub so tests can pattern-match on them; the dead-code allow is
/// because non-test builds don't traverse them.
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct RecordedSubmission {
    pub owner: String,
    pub repo: String,
    pub pr_number: u32,
    pub event: ReviewEvent,
    pub body: Option<String>,
    pub comments: Vec<DraftComment>,
}

#[derive(Default, Clone)]
pub struct MockReviewClient {
    /// (owner, repo, pr_number) → threads.
    threads: Arc<Mutex<HashMap<(String, String, u32), Vec<ReviewThread>>>>,
    /// Recorded review submissions for tests.
    pub submissions: Arc<Mutex<Vec<RecordedSubmission>>>,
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
        comments: Vec<DraftComment>,
    ) -> Result<()> {
        // Echo each draft comment into the threads map so a follow-up
        // list_threads sees them — this is what the real GitHub does
        // after submit_review with bundled comments, and the test
        // fixture needs to mirror that.
        for c in &comments {
            let id = self.next_id();
            let comment = ReviewComment {
                id: id.clone(),
                author: "you".into(),
                body: c.body.clone(),
                created_at: "now".into(),
            };
            let thread = ReviewThread {
                id: format!("thr-{id}"),
                file_path: c.path.clone(),
                line: c.line,
                side: c.side.clone(),
                is_resolved: false,
                is_outdated: false,
                comments: vec![comment],
            };
            self.seed_thread(owner, repo, pr_number, thread);
        }
        self.submissions.lock().unwrap().push(RecordedSubmission {
            owner: owner.into(),
            repo: repo.into(),
            pr_number,
            event,
            body: body.map(|s| s.into()),
            comments,
        });
        Ok(())
    }
}

// ---- Real (octocrab) ----------------------------------------------------

/// REST-backed review client. Posts via raw `octocrab::_post`/`_get`
/// for shape control — octocrab's typed pulls handler doesn't cover
/// the bundle-with-comments review-submission endpoint as cleanly.
pub struct OctocrabReviewClient {
    client: octocrab::Octocrab,
}

impl OctocrabReviewClient {
    pub fn new(token: String) -> Result<Self> {
        let client = octocrab::Octocrab::builder()
            .personal_token(token)
            .build()
            .map_err(|e| anyhow!("octocrab build: {e}"))?;
        Ok(Self { client })
    }

    /// Fetch the PR's head SHA — required by GitHub's review-comment
    /// endpoint as `commit_id` to anchor the comment to a specific
    /// revision. We don't cache it; one round-trip per standalone
    /// comment isn't worth a stale-data bug.
    async fn pr_head_sha(&self, owner: &str, repo: &str, pr_number: u32) -> Result<String> {
        let pr = self
            .client
            .pulls(owner, repo)
            .get(pr_number as u64)
            .await
            .map_err(|e| anyhow!("get PR {pr_number}: {e}"))?;
        Ok(pr.head.sha)
    }
}

/// Raw shape returned by `GET /repos/{o}/{r}/pulls/{n}/comments`. We
/// only deserialize the fields we need; serde drops the rest.
#[derive(Debug, serde::Deserialize)]
struct RestReviewComment {
    id: u64,
    user: Option<RestUser>,
    body: String,
    path: String,
    /// Newer line-based anchoring. Either `line` or `position` is set.
    line: Option<u32>,
    /// Side: "LEFT" or "RIGHT". Defaults to "RIGHT" if absent.
    side: Option<String>,
    /// Set when this comment replies to another. None ↔ thread root.
    in_reply_to_id: Option<u64>,
    created_at: String,
}

#[derive(Debug, serde::Deserialize)]
struct RestUser {
    login: String,
}

#[async_trait]
impl ReviewClient for OctocrabReviewClient {
    async fn list_threads(
        &self,
        owner: &str,
        repo: &str,
        pr_number: u32,
    ) -> Result<Vec<ReviewThread>> {
        // GET paginated; 100 per page is the GitHub max.
        let mut all: Vec<RestReviewComment> = Vec::new();
        let mut page: u32 = 1;
        loop {
            let route = format!(
                "/repos/{owner}/{repo}/pulls/{pr_number}/comments?per_page=100&page={page}"
            );
            let batch: Vec<RestReviewComment> = self
                .client
                .get(&route, None::<&()>)
                .await
                .map_err(|e| anyhow!("list review comments page {page}: {e}"))?;
            let len = batch.len();
            all.extend(batch);
            if len < 100 {
                break;
            }
            page += 1;
        }

        // Group by root: an inline comment with no in_reply_to_id is a
        // thread root; replies attach to it. We collapse chained
        // replies onto the original root (GitHub's UI does the same).
        //
        // Map values are *indices* into `all` (not references) so the
        // borrow checker doesn't try to outlive the local `all` vec.
        let mut by_id: HashMap<u64, usize> = HashMap::new();
        for (i, c) in all.iter().enumerate() {
            by_id.insert(c.id, i);
        }
        let resolve_root_id = |start: &RestReviewComment| -> u64 {
            let mut cur = start;
            while let Some(parent_id) = cur.in_reply_to_id {
                match by_id.get(&parent_id).copied() {
                    Some(pi) => cur = &all[pi],
                    None => break,
                }
            }
            cur.id
        };

        let mut threads: HashMap<u64, ReviewThread> = HashMap::new();
        for c in &all {
            let root_id = resolve_root_id(c);
            let root_idx = by_id
                .get(&root_id)
                .copied()
                .expect("root must exist in by_id");
            let root = &all[root_idx];
            let thread = threads.entry(root_id).or_insert_with(|| ReviewThread {
                id: root_id.to_string(),
                file_path: root.path.clone(),
                line: root.line.unwrap_or(0),
                side: root.side.clone().unwrap_or_else(|| "RIGHT".to_string()),
                // REST doesn't expose these; GraphQL would. Default
                // both to false; v1.2 swap fills them in for real.
                is_resolved: false,
                is_outdated: false,
                comments: Vec::new(),
            });
            thread.comments.push(ReviewComment {
                id: c.id.to_string(),
                author: c
                    .user
                    .as_ref()
                    .map(|u| u.login.clone())
                    .unwrap_or_else(|| "ghost".into()),
                body: c.body.clone(),
                created_at: c.created_at.clone(),
            });
        }
        // Stable order: by created_at of the root comment.
        let mut out: Vec<ReviewThread> = threads.into_values().collect();
        out.sort_by(|a, b| {
            a.comments
                .first()
                .map(|c| c.created_at.as_str())
                .unwrap_or("")
                .cmp(
                    b.comments
                        .first()
                        .map(|c| c.created_at.as_str())
                        .unwrap_or(""),
                )
        });
        Ok(out)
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
        let commit_id = self.pr_head_sha(owner, repo, pr_number).await?;
        let route = format!("/repos/{owner}/{repo}/pulls/{pr_number}/comments");
        let payload = serde_json::json!({
            "body": body,
            "commit_id": commit_id,
            "path": file_path,
            "line": line,
            "side": "RIGHT",
        });
        let resp: RestReviewComment = self
            .client
            .post(&route, Some(&payload))
            .await
            .map_err(|e| anyhow!("post_comment: {e}"))?;
        Ok(ReviewComment {
            id: resp.id.to_string(),
            author: resp
                .user
                .as_ref()
                .map(|u| u.login.clone())
                .unwrap_or_else(|| "you".into()),
            body: resp.body,
            created_at: resp.created_at,
        })
    }

    async fn reply_to_thread(
        &self,
        owner: &str,
        repo: &str,
        pr_number: u32,
        thread_id: &str,
        body: &str,
    ) -> Result<ReviewComment> {
        // GitHub's reply route takes the *parent comment id*, not a
        // synthetic thread id. We use the root comment's id as the
        // thread id in list_threads, so this is just numeric.
        let comment_id: u64 = thread_id
            .parse()
            .map_err(|_| anyhow!("invalid thread_id (expected numeric): {thread_id}"))?;
        let route = format!(
            "/repos/{owner}/{repo}/pulls/{pr_number}/comments/{comment_id}/replies"
        );
        let payload = serde_json::json!({ "body": body });
        let resp: RestReviewComment = self
            .client
            .post(&route, Some(&payload))
            .await
            .map_err(|e| anyhow!("reply: {e}"))?;
        Ok(ReviewComment {
            id: resp.id.to_string(),
            author: resp
                .user
                .as_ref()
                .map(|u| u.login.clone())
                .unwrap_or_else(|| "you".into()),
            body: resp.body,
            created_at: resp.created_at,
        })
    }

    async fn submit_review(
        &self,
        owner: &str,
        repo: &str,
        pr_number: u32,
        event: ReviewEvent,
        body: Option<&str>,
        comments: Vec<DraftComment>,
    ) -> Result<()> {
        let route = format!("/repos/{owner}/{repo}/pulls/{pr_number}/reviews");
        let event_str = match event {
            ReviewEvent::Approve => "APPROVE",
            ReviewEvent::RequestChanges => "REQUEST_CHANGES",
            ReviewEvent::Comment => "COMMENT",
        };
        let comments_json: Vec<serde_json::Value> = comments
            .iter()
            .map(|c| {
                serde_json::json!({
                    "path": c.path,
                    "line": c.line,
                    "side": c.side,
                    "body": c.body,
                })
            })
            .collect();
        let mut payload = serde_json::Map::new();
        payload.insert("event".into(), serde_json::Value::String(event_str.into()));
        if let Some(b) = body {
            payload.insert("body".into(), serde_json::Value::String(b.into()));
        }
        if !comments_json.is_empty() {
            payload.insert(
                "comments".into(),
                serde_json::Value::Array(comments_json),
            );
        }
        // Discard the response — we just need to know it succeeded.
        let _: serde_json::Value = self
            .client
            .post(&route, Some(&serde_json::Value::Object(payload)))
            .await
            .map_err(|e| anyhow!("submit_review: {e}"))?;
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
        c.submit_review(
            "o",
            "r",
            1,
            ReviewEvent::Approve,
            Some("LGTM"),
            vec![],
        )
        .await
        .unwrap();
        let s = c.submissions.lock().unwrap().clone();
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].event, ReviewEvent::Approve);
        assert_eq!(s[0].body.as_deref(), Some("LGTM"));
        assert_eq!(s[0].comments.len(), 0);
    }

    #[tokio::test]
    async fn submit_review_with_bundled_comments_also_seeds_threads() {
        let c = MockReviewClient::new();
        c.submit_review(
            "o",
            "r",
            1,
            ReviewEvent::Comment,
            None,
            vec![DraftComment {
                path: "src/foo.ts".into(),
                line: 12,
                side: "RIGHT".into(),
                body: "nit".into(),
            }],
        )
        .await
        .unwrap();
        let threads = c.list_threads("o", "r", 1).await.unwrap();
        assert_eq!(threads.len(), 1);
        assert_eq!(threads[0].file_path, "src/foo.ts");
        assert_eq!(threads[0].line, 12);
        assert_eq!(threads[0].comments[0].body, "nit");
    }
}
