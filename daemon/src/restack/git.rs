//! Thin tokio wrappers over the git CLI commands the restack flow
//! needs. Kept narrow on purpose — M5 swaps these for gitoxide where
//! that crate's coverage is solid.

use std::path::Path;

use anyhow::{anyhow, Context, Result};
use tokio::process::Command;

/// Read a file from a specific merge stage (1 = base, 2 = ours,
/// 3 = theirs). Returns `Ok(None)` if git has no blob for that stage
/// (e.g. the file was added on one side only).
pub async fn show_stage(repo: &Path, stage: u8, path: &str) -> Result<Option<String>> {
    let spec = format!(":{stage}:{path}");
    let output = Command::new("git")
        .args(["show", &spec])
        .current_dir(repo)
        .output()
        .await
        .context("spawn git show")?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        // Git returns code 128 with "exists on disk, but not in stage"
        // when the stage is absent. Treat anything from git show with
        // non-zero exit as "not present".
        tracing::debug!(stage, path, stderr = %stderr.trim(), "git show stage absent");
        return Ok(None);
    }
    let s = String::from_utf8(output.stdout).context("git show stage not utf-8")?;
    Ok(Some(s))
}

/// List files currently in unmerged (conflict) state. One path per
/// line.
pub async fn list_unmerged(repo: &Path) -> Result<Vec<String>> {
    let output = Command::new("git")
        .args(["diff", "--name-only", "--diff-filter=U"])
        .current_dir(repo)
        .output()
        .await
        .context("spawn git diff")?;
    if !output.status.success() {
        return Err(anyhow!(
            "git diff --diff-filter=U exited {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let s = String::from_utf8(output.stdout).context("git diff output not utf-8")?;
    Ok(s.lines().filter(|l| !l.is_empty()).map(str::to_string).collect())
}

/// Write the resolved content to disk + `git add` to mark the
/// conflict resolved.
pub async fn write_resolved(repo: &Path, path: &str, content: &str) -> Result<()> {
    let abs = repo.join(path);
    if let Some(parent) = abs.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .with_context(|| format!("create {parent:?}"))?;
    }
    tokio::fs::write(&abs, content)
        .await
        .with_context(|| format!("write {abs:?}"))?;

    let status = Command::new("git")
        .args(["add", "--", path])
        .current_dir(repo)
        .status()
        .await
        .context("spawn git add")?;
    if !status.success() {
        return Err(anyhow!("git add {path} exited {status}"));
    }
    Ok(())
}

/// True when a rebase/merge is in progress.
pub async fn in_rebase(repo: &Path) -> bool {
    tokio::fs::metadata(repo.join(".git").join("rebase-merge"))
        .await
        .is_ok()
        || tokio::fs::metadata(repo.join(".git").join("rebase-apply"))
            .await
            .is_ok()
}

/// Continue a paused gs restack. Returns the subprocess exit status
/// + captured stderr so the caller can decide how to react (success,
/// another conflict, fatal error).
pub async fn gs_continue(repo: &Path) -> Result<(i32, String)> {
    let output = Command::new("git-spice")
        .args(["rebase", "continue"])
        .current_dir(repo)
        .env("GIT_EDITOR", "true") // never prompt
        .output()
        .await
        .context("spawn git-spice rebase continue")?;
    let code = output.status.code().unwrap_or(-1);
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    Ok((code, stderr))
}
