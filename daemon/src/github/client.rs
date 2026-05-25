//! GitHub client abstraction.
//!
//! `GhClient` is the trait the poller consumes. We ship two impls:
//!   - `MockGhClient` returns a fixture set of PRs; default for the
//!     daemon when STACKD_GITHUB_TOKEN isn't set + when the active
//!     repo has no GitHub remote.
//!   - `OctocrabGhClient` wraps octocrab. Requires an auth token,
//!     pulled from `gh auth token` (or supplied directly for tests).
//!
//! We do not yet implement ETag caching — IMPLEMENTATION-PLAN.md §3
//! Week 2 calls for it; tracked in DECISIONS.md as D11 (pending).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use anyhow::{anyhow, Result};
use async_trait::async_trait;
use octocrab::params::repos::Commitish;
use stackd_shared::{ChecksCounts, CiState, MergeableState, PrState, PullRequest};
use tokio::task::JoinSet;

/// Owner/repo coordinate parsed from a GitHub remote URL.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RepoCoordinate {
    pub owner: String,
    pub repo: String,
}

impl RepoCoordinate {
    /// Parse from a remote URL like:
    ///   - https://github.com/owner/repo.git
    ///   - git@github.com:owner/repo.git
    ///   - ssh://git@github.com/owner/repo
    pub fn parse(url: &str) -> Option<Self> {
        let cleaned = url.trim_end_matches(".git").trim_end_matches('/');
        // Strip a leading scheme + host.
        let tail = if let Some(rest) = cleaned.strip_prefix("https://github.com/") {
            rest
        } else if let Some(rest) = cleaned.strip_prefix("http://github.com/") {
            rest
        } else if let Some(rest) = cleaned.strip_prefix("git@github.com:") {
            rest
        } else if let Some(rest) = cleaned.strip_prefix("ssh://git@github.com/") {
            rest
        } else {
            return None;
        };
        let (owner, repo) = tail.split_once('/')?;
        if owner.is_empty() || repo.is_empty() {
            return None;
        }
        Some(Self { owner: owner.to_string(), repo: repo.to_string() })
    }
}

#[async_trait]
pub trait GhClient: Send + Sync {
    /// Fetch every open PR for `(owner, repo)` keyed by head-ref name.
    /// Implementations must NOT filter by base — the poller needs the
    /// full open-PR table to map each tracked branch.
    async fn list_open_prs(
        &self,
        coord: &RepoCoordinate,
    ) -> Result<HashMap<String, PullRequest>>;
}

// ----- Mock -----------------------------------------------------------------

/// Configurable mock. The default impl returns an empty map (no PRs
/// associated with any branch), suitable for unit tests of the
/// poller's plumbing. `with_prs` lets tests load specific data.
#[derive(Default, Clone)]
pub struct MockGhClient {
    inner: Arc<Mutex<MockInner>>,
}

#[derive(Default)]
struct MockInner {
    /// Keyed by (owner, repo) → head-ref → PullRequest.
    repos: HashMap<RepoCoordinate, HashMap<String, PullRequest>>,
    call_count: u64,
}

impl MockGhClient {
    pub fn new() -> Self {
        Self::default()
    }

    /// Seed PRs for a repo. Call before any `list_open_prs`.
    /// Used by integration tests + future fixture-based dev mode.
    #[allow(dead_code)]
    pub fn with_prs(self, coord: RepoCoordinate, prs: Vec<PullRequest>) -> Self {
        let mut guard = self.inner.lock().unwrap();
        let map = guard.repos.entry(coord).or_default();
        for pr in prs {
            map.insert(pr.head_ref.clone(), pr);
        }
        drop(guard);
        self
    }

    /// How many times list_open_prs has been called — used in the
    /// adaptive-cadence regression test (M1 W2's poller tests).
    #[allow(dead_code)]
    pub fn call_count(&self) -> u64 {
        self.inner.lock().unwrap().call_count
    }
}

#[async_trait]
impl GhClient for MockGhClient {
    async fn list_open_prs(
        &self,
        coord: &RepoCoordinate,
    ) -> Result<HashMap<String, PullRequest>> {
        let mut guard = self.inner.lock().unwrap();
        guard.call_count += 1;
        Ok(guard.repos.get(coord).cloned().unwrap_or_default())
    }
}

// ----- Real (octocrab) ------------------------------------------------------

/// Live GitHub client. Uses octocrab v0.51 with a bearer token.
pub struct OctocrabGhClient {
    client: octocrab::Octocrab,
}

impl OctocrabGhClient {
    pub fn new(token: String) -> Result<Self> {
        let client = octocrab::Octocrab::builder()
            .personal_token(token)
            .build()
            .map_err(|e| anyhow!("octocrab build: {e}"))?;
        Ok(Self { client })
    }
}

#[async_trait]
impl GhClient for OctocrabGhClient {
    async fn list_open_prs(
        &self,
        coord: &RepoCoordinate,
    ) -> Result<HashMap<String, PullRequest>> {
        // M1 W2 uses the REST `/pulls?state=open&per_page=100`
        // endpoint, paginated. The GraphQL single-query optimization
        // from the plan §3 Week 2 is deferred — REST is plenty for a
        // few-PR stack and easier to debug. Tracked as D12.
        let mut out = HashMap::new();
        // (head_ref, head_sha) pairs we'll fan out the per-PR
        // check-run fetches over after the list completes.
        let mut to_fetch_checks: Vec<(String, String)> = Vec::new();
        let mut page: u32 = 1;
        loop {
            let prs = self
                .client
                .pulls(&coord.owner, &coord.repo)
                .list()
                .state(octocrab::params::State::Open)
                .per_page(100)
                .page(page)
                .send()
                .await
                .map_err(|e| anyhow!("octocrab pulls.list page {page}: {e}"))?;
            let items_len = prs.items.len();
            for pr in prs.items.into_iter() {
                let head_ref = pr.head.ref_field.clone();
                let head_sha = pr.head.sha.clone();
                if let Some(mapped) = map_octocrab_pr(pr, coord) {
                    out.insert(head_ref.clone(), mapped);
                    to_fetch_checks.push((head_ref, head_sha));
                }
            }
            if items_len < 100 {
                break;
            }
            page += 1;
        }

        // Parallel fan-out of per-PR check-run fetches. Each adds one
        // REST request; for an N-PR stack at the 15s active cadence
        // that's N+1 requests per poll. GitHub's authenticated rate
        // limit is 5000/hr so we're well within budget even for
        // double-digit stacks. Errors are non-fatal: a failed fetch
        // leaves the PR's ChecksCounts at default (zeros), which the
        // UI hides.
        let mut tasks: JoinSet<(String, ChecksCounts)> = JoinSet::new();
        for (head_ref, sha) in to_fetch_checks {
            let client = self.client.clone();
            let owner = coord.owner.clone();
            let repo = coord.repo.clone();
            tasks.spawn(async move {
                let counts = fetch_checks(&client, &owner, &repo, &sha).await;
                (head_ref, counts)
            });
        }
        while let Some(joined) = tasks.join_next().await {
            if let Ok((head_ref, counts)) = joined {
                if let Some(pr) = out.get_mut(&head_ref) {
                    pr.checks = counts;
                }
            }
        }
        Ok(out)
    }
}

/// `GET /repos/{owner}/{repo}/commits/{sha}/check-runs` → ChecksCounts.
/// On any error returns `ChecksCounts::default()` so the caller can
/// keep going.
async fn fetch_checks(
    client: &octocrab::Octocrab,
    owner: &str,
    repo: &str,
    sha: &str,
) -> ChecksCounts {
    let result = client
        .checks(owner, repo)
        .list_check_runs_for_git_ref(Commitish(sha.to_string()))
        .per_page(100u8)
        .send()
        .await;
    match result {
        Ok(list) => aggregate_checks(&list.check_runs),
        Err(err) => {
            tracing::debug!(%err, sha, "check-runs fetch failed");
            ChecksCounts::default()
        }
    }
}

fn aggregate_checks(runs: &[octocrab::models::checks::CheckRun]) -> ChecksCounts {
    let mut c = ChecksCounts::default();
    for r in runs {
        // octocrab 0.51's CheckRun doesn't carry the raw `status`
        // string — we infer from `completed_at`. No completion ↔ still
        // running. With completion, fall through to `conclusion`.
        if r.completed_at.is_none() {
            c.pending = c.pending.saturating_add(1);
            continue;
        }
        // conclusion ∈ {success, failure, neutral, cancelled,
        // skipped, timed_out, action_required, null}. Mirror GitHub's
        // UI: neutral + skipped are treated as pass; null on a
        // completed run is rare and we keep it as pending so the UI
        // doesn't flash green incorrectly.
        let Some(conclusion) = r.conclusion.as_deref() else {
            c.pending = c.pending.saturating_add(1);
            continue;
        };
        match conclusion {
            "failure" | "timed_out" | "cancelled" | "action_required" => {
                c.fail = c.fail.saturating_add(1);
            }
            _ => {
                c.pass = c.pass.saturating_add(1);
            }
        }
    }
    c
}

/// Translate octocrab's PullRequest into the shared shape.
///
/// We accept any null/missing field as "use a default" — octocrab's
/// types are widely Optional and the REST API is occasionally
/// sparse. Returning `Option` lets us skip PRs that lack essentials
/// (no head ref → can't key by branch).
fn map_octocrab_pr(
    pr: octocrab::models::pulls::SimplePullRequest,
    coord: &RepoCoordinate,
) -> Option<PullRequest> {
    // octocrab v0.51 `SimplePullRequest`:
    //   state: IssueState (Open|Closed, non-optional)
    //   title: String
    //   html_url: Url
    //   updated_at: DateTime<Utc>
    //   base.ref_field, head.ref_field: String
    use octocrab::models::IssueState;
    let state = match pr.state {
        IssueState::Closed if pr.merged_at.is_some() => PrState::Merged,
        IssueState::Closed => PrState::Closed,
        IssueState::Open if pr.draft.unwrap_or(false) => PrState::Draft,
        _ => PrState::Open,
    };

    let mergeable = MergeableState::Unknown; // SimplePullRequest doesn't carry it.

    Some(PullRequest {
        number: pr.number as u32,
        title: pr.title,
        url: pr.html_url.to_string(),
        state,
        base_ref: pr.base.ref_field.clone(),
        head_ref: pr.head.ref_field.clone(),
        // Review decision + CI rollup are GraphQL-only; deferred (D12).
        review_decision: None,
        ci_state: CiState::None,
        mergeable,
        last_updated: pr.updated_at.to_rfc3339(),
        body: pr.body,
        // Filled in by list_open_prs after the per-PR check-runs
        // fetch; default zeros let the UI hide the row gracefully
        // until the fetch lands.
        checks: ChecksCounts::default(),
        // (owner, repo) come from the poller's RepoCoordinate; the
        // GUI uses them to address write operations (reviews,
        // comments) without having to plumb the active-repo state
        // through every consumer.
        owner: coord.owner.clone(),
        repo: coord.repo.clone(),
    })
}

// ----- Auth helpers ---------------------------------------------------------

/// Run `gh auth token` and return the trimmed token. Returns
/// `Ok(None)` if `gh` isn't installed or isn't authenticated, so the
/// daemon can fall back to the mock client.
pub async fn auth_token_from_gh() -> Result<Option<String>> {
    if let Ok(env_token) = std::env::var("STACKD_GITHUB_TOKEN") {
        if !env_token.is_empty() {
            return Ok(Some(env_token));
        }
    }
    let output = match tokio::process::Command::new("gh")
        .args(["auth", "token"])
        .output()
        .await
    {
        Ok(o) => o,
        Err(_) => return Ok(None),
    };
    if !output.status.success() {
        return Ok(None);
    }
    let token = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if token.is_empty() {
        Ok(None)
    } else {
        Ok(Some(token))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_https_remote() {
        let c = RepoCoordinate::parse("https://github.com/farshadakbarin/stackd.git").unwrap();
        assert_eq!(c.owner, "farshadakbarin");
        assert_eq!(c.repo, "stackd");
    }

    #[test]
    fn parses_ssh_remote() {
        let c = RepoCoordinate::parse("git@github.com:abhinav/git-spice.git").unwrap();
        assert_eq!(c.owner, "abhinav");
        assert_eq!(c.repo, "git-spice");
    }

    #[test]
    fn rejects_non_github() {
        assert!(RepoCoordinate::parse("https://gitlab.com/foo/bar.git").is_none());
    }
}
