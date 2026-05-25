//! git-spice branch operations as subprocess wrappers.
//!
//! Each call streams stderr back to the caller (returned in the
//! result) so the UI can show meaningful errors. We don't bundle gs
//! into the daemon — TECH-STACK §3 picked subprocess-with-JSON-IO,
//! and that path stays consistent across M0 → M5.

use std::path::Path;

use anyhow::{anyhow, Context, Result};
use tokio::process::Command;

/// Outcome of any branch op. `stderr` is informational on success
/// (gs writes progress there); on failure it's the human-readable
/// reason.
#[derive(Debug, Clone)]
pub struct BranchOpResult {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
}

/// `gs branch create <name> [-m <message>] [--target <branch>]`.
pub async fn branch_create(
    repo: &Path,
    name: &str,
    target: Option<&str>,
    message: Option<&str>,
) -> Result<BranchOpResult> {
    let mut args = vec!["branch", "create", name];
    if let Some(t) = target {
        args.push("--target");
        args.push(t);
    }
    if let Some(m) = message {
        args.push("-m");
        args.push(m);
    }
    run_gs(repo, &args).await
}

/// `gs branch track [<name>] [--base <branch>]`. Marks an
/// existing-but-untracked branch as part of the stack. IPC method
/// wiring is v1.1 — M5 ships without it (command palette covers the
/// common cases).
#[allow(dead_code)]
pub async fn branch_track(
    repo: &Path,
    name: Option<&str>,
    base: Option<&str>,
) -> Result<BranchOpResult> {
    let mut args = vec!["branch", "track"];
    if let Some(n) = name {
        args.push(n);
    }
    if let Some(b) = base {
        args.push("--base");
        args.push(b);
    }
    run_gs(repo, &args).await
}

/// `gs branch checkout <name>` — switches to a branch in the stack.
pub async fn branch_checkout(repo: &Path, name: &str) -> Result<BranchOpResult> {
    run_gs(repo, &["branch", "checkout", name]).await
}

/// `gs up [<count>]` — move N branches upstack.
pub async fn up(repo: &Path, count: u32) -> Result<BranchOpResult> {
    let count_str = count.to_string();
    let args: Vec<&str> = vec!["up", &count_str];
    run_gs(repo, &args).await
}

/// `gs down [<count>]` — move N branches downstack.
pub async fn down(repo: &Path, count: u32) -> Result<BranchOpResult> {
    let count_str = count.to_string();
    let args: Vec<&str> = vec!["down", &count_str];
    run_gs(repo, &args).await
}

/// `gs branch submit [<name>]` — push + create/update PR for one
/// branch. Doesn't go through the merge driver — that's a separate,
/// stronger flow.
pub async fn branch_submit(repo: &Path, name: Option<&str>) -> Result<BranchOpResult> {
    let mut args = vec!["branch", "submit"];
    if let Some(n) = name {
        args.push(n);
    }
    run_gs(repo, &args).await
}

/// `gs stack submit` — push + create/update PRs for every branch.
pub async fn stack_submit(repo: &Path) -> Result<BranchOpResult> {
    run_gs(repo, &["stack", "submit"]).await
}

/// `gs branch restack [<name>]` or `gs stack restack`. Used by the
/// M0 Day 4 conflict spike + the M5 W16 polish.
pub async fn restack(repo: &Path, scope: RestackScope) -> Result<BranchOpResult> {
    match scope {
        RestackScope::Branch(name) => {
            run_gs(repo, &["branch", "restack", &name]).await
        }
        RestackScope::Stack => run_gs(repo, &["stack", "restack"]).await,
    }
}

pub enum RestackScope {
    Branch(String),
    Stack,
}

/// `git log {parent}..{branch}` → a flat list of BranchCommits.
///
/// One subprocess; output bounded by the depth of the branch above
/// its parent (a typical stack PR is 1-5 commits). Format uses NUL
/// separators between fields and an ASCII RS (0x1e) between records,
/// so messages containing tabs or newlines survive intact.
pub async fn branch_commits(
    repo: &Path,
    branch: &str,
    parent: &str,
) -> Result<Vec<stackd_shared::BranchCommit>> {
    let range = format!("{parent}..{branch}");
    let output = Command::new("git")
        .args([
            "log",
            "--pretty=format:%h%x00%s%x00%an%x00%aI%x1e",
            "--no-color",
            &range,
        ])
        .current_dir(repo)
        .output()
        .await
        .with_context(|| format!("spawn git log {range}"))?;
    if !output.status.success() {
        return Err(anyhow!(
            "git log {range} exited {}: {}",
            output.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let raw = String::from_utf8_lossy(&output.stdout);
    let mut commits = Vec::new();
    for record in raw.split('\u{1e}') {
        let record = record.trim_start_matches('\n');
        if record.is_empty() {
            continue;
        }
        let mut parts = record.splitn(4, '\u{0}');
        let Some(sha) = parts.next() else { continue };
        let Some(message) = parts.next() else { continue };
        let Some(author) = parts.next() else { continue };
        let Some(time) = parts.next() else { continue };
        commits.push(stackd_shared::BranchCommit {
            sha: sha.to_string(),
            message: message.to_string(),
            author: author.to_string(),
            time: time.to_string(),
        });
    }
    Ok(commits)
}

async fn run_gs(repo: &Path, args: &[&str]) -> Result<BranchOpResult> {
    let output = Command::new("git-spice")
        .args(args)
        .current_dir(repo)
        .env("GIT_EDITOR", "true") // never prompt
        .output()
        .await
        .with_context(|| format!("spawn git-spice {args:?}"))?;
    let exit_code = output.status.code().unwrap_or(-1);
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    if exit_code != 0 {
        return Err(anyhow!(
            "git-spice {args:?} exited {exit_code}: {}",
            stderr.trim()
        ));
    }
    Ok(BranchOpResult { exit_code, stdout, stderr })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restack_scope_variants_compile() {
        let _: RestackScope = RestackScope::Stack;
        let _: RestackScope = RestackScope::Branch("feature/a".into());
    }
}
