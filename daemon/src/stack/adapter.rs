//! Shells out to `git-spice log short --all --json` and parses the
//! NDJSON stream into our `Stack` model.
//!
//! Why shell out vs. linking gs: there is no Rust binding. Per
//! TECH-STACK §3 we treat `gs` as a subprocess with structured JSON
//! I/O. Pin a min version in M1 via gs --version check.

use std::path::Path;
use std::process::Stdio;

use anyhow::{anyhow, Context, Result};
use serde::Deserialize;
use stackd_shared::{Branch, Stack};
use tokio::process::Command;

/// Raw JSON record emitted by `git-spice log short --json`. One per
/// branch, ordering unspecified.
#[derive(Debug, Deserialize)]
struct GsLogRecord {
    name: String,
    #[serde(default)]
    current: bool,
    /// Direct parent. Missing for the trunk.
    #[serde(default)]
    down: Option<GsLogRef>,
    /// Direct children. Missing for leaves.
    #[serde(default)]
    ups: Vec<GsLogRef>,
}

#[derive(Debug, Deserialize)]
struct GsLogRef {
    name: String,
}

/// Run `git-spice log short --all --json` in `repo_path` and parse.
pub async fn fetch_stack(repo_path: &Path) -> Result<Stack> {
    let output = Command::new("git-spice")
        .args(["log", "short", "--all", "--json"])
        .current_dir(repo_path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .await
        .context("spawn git-spice")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(anyhow!(
            "git-spice log short --json exited {}: {}",
            output.status,
            stderr.trim()
        ));
    }

    let stdout = std::str::from_utf8(&output.stdout)
        .context("git-spice produced non-utf8 stdout")?;

    parse_gs_log(repo_path, stdout)
}

fn parse_gs_log(repo_path: &Path, stdout: &str) -> Result<Stack> {
    let records: Vec<GsLogRecord> = stdout
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()
        .context("parse gs log NDJSON line")?;

    if records.is_empty() {
        return Err(anyhow!("git-spice returned no branches"));
    }

    // Identify the trunk: the branch with no `down` field.
    let trunk = records
        .iter()
        .find(|r| r.down.is_none())
        .map(|r| r.name.clone())
        .ok_or_else(|| anyhow!("no trunk branch found in gs log output"))?;

    let branches = records
        .into_iter()
        .map(|r| Branch {
            name: r.name,
            parent: r.down.map(|d| d.name),
            children: r.ups.into_iter().map(|u| u.name).collect(),
            is_current: r.current,
            pr: None,
        })
        .collect();

    Ok(Stack {
        repo_path: repo_path.to_string_lossy().into_owned(),
        trunk,
        branches,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fix(s: &str) -> Stack {
        parse_gs_log(&PathBuf::from("/tmp/x"), s).expect("parse fixture")
    }

    #[test]
    fn parses_three_branch_stack() {
        // The exact output captured from running gs log against the
        // M0 Day 0 fixture (gs 0.28).
        let s = r#"{"name":"feature/a","down":{"name":"main"},"ups":[{"name":"feature/b"}]}
{"name":"feature/b","down":{"name":"feature/a"},"ups":[{"name":"feature/c"}]}
{"name":"feature/c","current":true,"down":{"name":"feature/b"}}
{"name":"main","ups":[{"name":"feature/a"}]}"#;
        let stack = fix(s);
        assert_eq!(stack.trunk, "main");
        assert_eq!(stack.branches.len(), 4);
        assert_eq!(stack.current().unwrap().name, "feature/c");

        let c = stack.find("feature/c").unwrap();
        assert_eq!(c.parent.as_deref(), Some("feature/b"));
        assert!(c.children.is_empty());

        let main = stack.find("main").unwrap();
        assert!(main.parent.is_none());
        assert_eq!(main.children, vec!["feature/a"]);
    }

    #[test]
    fn rejects_empty_output() {
        let result = parse_gs_log(&PathBuf::from("/tmp/x"), "");
        assert!(result.is_err());
    }

    #[test]
    fn rejects_output_without_trunk() {
        // Every record has `down` set — pathological case.
        let s = r#"{"name":"a","down":{"name":"b"}}
{"name":"b","down":{"name":"a"}}"#;
        let result = parse_gs_log(&PathBuf::from("/tmp/x"), s);
        assert!(result.is_err());
    }
}
