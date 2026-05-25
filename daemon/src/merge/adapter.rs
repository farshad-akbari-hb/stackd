//! Adapter traits for the subprocess calls a merge op makes.
//!
//! Two traits keep the orchestrator decoupled from the actual gh /
//! git-spice subprocesses, which means:
//!   1. Day 5's happy path is testable without hitting GitHub.
//!   2. M3's full FSM (Weeks 7-10) can layer on retries, journaling,
//!      and rate-limit handling without touching adapter code.
//!
//! Real impls shell out via tokio::process. Mock impls record every
//! call into a shared Vec so tests assert the order of operations
//! (DESIGN.md §12 INV-2).

use std::path::Path;
use std::sync::{Arc, Mutex};

use anyhow::{anyhow, Context, Result};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use tokio::process::Command;

/// One step recorded by the mock. The orchestrator must call these in
/// the exact order specified by IMPLEMENTATION-PLAN.md §2 Day 5; tests
/// assert that ordering by comparing to a fixed Vec<MockCall>.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MockCall {
    GhMerge { number: u32, strategy: String },
    GsRepoSync,
    GhListDependents { base: String },
    GhRetargetPr { number: u32, new_base: String },
    GitDeleteRemoteBranch { branch: String },
    GsStackRestack,
    GsStackSubmit,
}

#[async_trait]
pub trait GhAdapter: Send + Sync {
    /// `gh pr merge <number> --squash|--merge|--rebase`.
    /// We *never* pass --delete-branch — INV-1 in DESIGN.md §12.
    async fn pr_merge(&self, repo: &Path, number: u32, strategy: &str) -> Result<()>;

    /// `gh pr list --base <base> --state open --json number,headRefName`.
    /// Returns PR numbers and head ref names of every dependent that
    /// must be retargeted.
    async fn list_dependents(&self, repo: &Path, base: &str) -> Result<Vec<u32>>;

    /// `gh pr edit <number> --base <new_base>`. Idempotent — running
    /// twice yields the same end state.
    async fn retarget_pr(&self, repo: &Path, number: u32, new_base: &str) -> Result<()>;

    /// `git push origin --delete <branch>`. Tolerates already-gone.
    async fn delete_remote_branch(&self, repo: &Path, branch: &str) -> Result<()>;
}

#[async_trait]
pub trait GsAdapter: Send + Sync {
    /// `gs repo sync`.
    async fn repo_sync(&self, repo: &Path) -> Result<()>;
    /// `gs stack restack`.
    async fn stack_restack(&self, repo: &Path) -> Result<()>;
    /// `gs stack submit`.
    async fn stack_submit(&self, repo: &Path) -> Result<()>;
}

// ----- Real implementations -----------------------------------------------

pub struct RealGh;

#[async_trait]
impl GhAdapter for RealGh {
    async fn pr_merge(&self, repo: &Path, number: u32, strategy: &str) -> Result<()> {
        let flag = match strategy {
            "squash" => "--squash",
            "merge" => "--merge",
            "rebase" => "--rebase",
            other => return Err(anyhow!("unknown merge strategy: {other}")),
        };
        run_quietly(
            "gh",
            &["pr", "merge", &number.to_string(), flag],
            repo,
            "gh pr merge",
        )
        .await
    }

    async fn list_dependents(&self, repo: &Path, base: &str) -> Result<Vec<u32>> {
        let output = Command::new("gh")
            .args([
                "pr", "list", "--base", base, "--state", "open", "--json", "number",
            ])
            .current_dir(repo)
            .output()
            .await
            .context("spawn gh pr list")?;
        if !output.status.success() {
            return Err(anyhow!(
                "gh pr list exited {}: {}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        #[derive(Deserialize)]
        struct Row {
            number: u32,
        }
        let rows: Vec<Row> =
            serde_json::from_slice(&output.stdout).context("parse gh pr list JSON")?;
        Ok(rows.into_iter().map(|r| r.number).collect())
    }

    async fn retarget_pr(&self, repo: &Path, number: u32, new_base: &str) -> Result<()> {
        run_quietly(
            "gh",
            &["pr", "edit", &number.to_string(), "--base", new_base],
            repo,
            "gh pr edit",
        )
        .await
    }

    async fn delete_remote_branch(&self, repo: &Path, branch: &str) -> Result<()> {
        let output = Command::new("git")
            .args(["push", "origin", "--delete", branch])
            .current_dir(repo)
            .output()
            .await
            .context("spawn git push --delete")?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            // 'remote ref does not exist' = branch already gone. OK.
            if stderr.contains("does not exist") || stderr.contains("not found") {
                tracing::info!(%branch, "remote branch already gone — ignoring");
                return Ok(());
            }
            return Err(anyhow!(
                "git push --delete exited {}: {}",
                output.status,
                stderr.trim()
            ));
        }
        Ok(())
    }
}

pub struct RealGs;

#[async_trait]
impl GsAdapter for RealGs {
    async fn repo_sync(&self, repo: &Path) -> Result<()> {
        run_quietly("git-spice", &["repo", "sync"], repo, "gs repo sync").await
    }

    async fn stack_restack(&self, repo: &Path) -> Result<()> {
        run_quietly("git-spice", &["stack", "restack"], repo, "gs stack restack").await
    }

    async fn stack_submit(&self, repo: &Path) -> Result<()> {
        run_quietly("git-spice", &["stack", "submit"], repo, "gs stack submit").await
    }
}

async fn run_quietly(bin: &str, args: &[&str], cwd: &Path, label: &str) -> Result<()> {
    let output = Command::new(bin)
        .args(args)
        .current_dir(cwd)
        .output()
        .await
        .with_context(|| format!("spawn {label}"))?;
    if !output.status.success() {
        return Err(anyhow!(
            "{label} exited {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(())
}

// ----- Mock implementations (test-only) -----------------------------------

/// Records every adapter call so tests can assert sequence + content.
/// Single Mutex<Vec<...>> is fine — tests don't have contention.
#[derive(Clone, Default)]
pub struct CallRecorder {
    pub calls: Arc<Mutex<Vec<MockCall>>>,
}

impl CallRecorder {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn snapshot(&self) -> Vec<MockCall> {
        self.calls.lock().unwrap().clone()
    }
    fn push(&self, call: MockCall) {
        self.calls.lock().unwrap().push(call);
    }
}

pub struct MockGh {
    rec: CallRecorder,
    dependents: Vec<u32>,
}

impl MockGh {
    pub fn new(rec: CallRecorder, dependents: Vec<u32>) -> Self {
        Self { rec, dependents }
    }
}

#[async_trait]
impl GhAdapter for MockGh {
    async fn pr_merge(&self, _repo: &Path, number: u32, strategy: &str) -> Result<()> {
        self.rec.push(MockCall::GhMerge { number, strategy: strategy.into() });
        Ok(())
    }
    async fn list_dependents(&self, _repo: &Path, base: &str) -> Result<Vec<u32>> {
        self.rec.push(MockCall::GhListDependents { base: base.into() });
        Ok(self.dependents.clone())
    }
    async fn retarget_pr(&self, _repo: &Path, number: u32, new_base: &str) -> Result<()> {
        self.rec.push(MockCall::GhRetargetPr { number, new_base: new_base.into() });
        Ok(())
    }
    async fn delete_remote_branch(&self, _repo: &Path, branch: &str) -> Result<()> {
        self.rec.push(MockCall::GitDeleteRemoteBranch { branch: branch.into() });
        Ok(())
    }
}

pub struct MockGs {
    rec: CallRecorder,
}

impl MockGs {
    pub fn new(rec: CallRecorder) -> Self {
        Self { rec }
    }
}

#[async_trait]
impl GsAdapter for MockGs {
    async fn repo_sync(&self, _repo: &Path) -> Result<()> {
        self.rec.push(MockCall::GsRepoSync);
        Ok(())
    }
    async fn stack_restack(&self, _repo: &Path) -> Result<()> {
        self.rec.push(MockCall::GsStackRestack);
        Ok(())
    }
    async fn stack_submit(&self, _repo: &Path) -> Result<()> {
        self.rec.push(MockCall::GsStackSubmit);
        Ok(())
    }
}
