//! Shells out to `git diff` and `git show` to build FileDiff records.
//!
//! Strategy:
//!   1. `git diff --name-status <range>` gets the file list + status.
//!   2. For each non-binary, non-large file: `git show <ref>:<path>`
//!      twice (old + new) for the side-by-side viewer. We don't parse
//!      unified diff — Monaco computes its own diff client-side from
//!      the two full-file contents, which is what its DiffEditor
//!      expects.
//!   3. Per-file +/- counts come from `git diff --numstat <range>`.
//!
//! Why not gitoxide: the `gix-diff` API was still maturing at the
//! time we evaluated it. Shelling out is robust, slow only on huge
//! repos (and we'll plug gitoxide in M3 once we're certain about
//! the path). Tracked as D15.

use std::collections::HashMap;
use std::path::Path;

use anyhow::{anyhow, Context, Result};
use stackd_shared::{DiffMode, FileDiff, FileStatus};
use tokio::process::Command;

const MAX_FILE_BYTES: usize = 1_000_000; // 1 MB — plan §4 Week 4.

/// Compute the FileDiff list for `head_ref` against either its parent
/// branch (`VsParent`) or the trunk (`Cumulative`).
pub async fn compute_diff(
    repo: &Path,
    head_ref: &str,
    parent_or_trunk: &str,
    mode: DiffMode,
) -> Result<Vec<FileDiff>> {
    let range = format!("{parent_or_trunk}...{head_ref}");
    tracing::debug!(?mode, %range, "computing diff");

    let statuses = list_statuses(repo, &range).await?;
    let stats = list_numstat(repo, &range).await?;

    let mut out = Vec::with_capacity(statuses.len());
    for entry in statuses {
        let (additions, deletions) = stats
            .get(entry.path_for_stats())
            .copied()
            .unwrap_or((0, 0));

        let (old_content, new_content, binary, too_large) = match entry.status {
            FileStatus::Added => {
                let (content, binary, too_large) =
                    read_file(repo, head_ref, &entry.new_path.as_ref().unwrap_or(&entry.old_path)).await;
                (None, content, binary, too_large)
            }
            FileStatus::Deleted => {
                let (content, binary, too_large) =
                    read_file(repo, parent_or_trunk, &entry.old_path).await;
                (content, None, binary, too_large)
            }
            FileStatus::Modified | FileStatus::Renamed | FileStatus::Copied => {
                let (old_c, old_bin, old_large) =
                    read_file(repo, parent_or_trunk, &entry.old_path).await;
                let new_path = entry.new_path.clone().unwrap_or_else(|| entry.old_path.clone());
                let (new_c, new_bin, new_large) =
                    read_file(repo, head_ref, &new_path).await;
                (old_c, new_c, old_bin || new_bin, old_large || new_large)
            }
            FileStatus::ModeOnly => (None, None, false, false),
        };

        out.push(FileDiff {
            old_path: Some(entry.old_path.clone()).filter(|_| !matches!(entry.status, FileStatus::Added)),
            new_path: entry.new_path.clone().or_else(|| {
                if matches!(entry.status, FileStatus::Deleted) {
                    None
                } else {
                    Some(entry.old_path.clone())
                }
            }),
            status: entry.status,
            additions,
            deletions,
            binary,
            too_large,
            old_content,
            new_content,
            language: language_for(&entry),
        });
    }
    Ok(out)
}

#[derive(Debug)]
struct StatusEntry {
    status: FileStatus,
    old_path: String,
    new_path: Option<String>,
}

impl StatusEntry {
    /// Path used to key into numstat output.
    fn path_for_stats(&self) -> &str {
        self.new_path.as_deref().unwrap_or(&self.old_path)
    }
}

async fn list_statuses(repo: &Path, range: &str) -> Result<Vec<StatusEntry>> {
    let output = Command::new("git")
        .args(["diff", "--name-status", "-z", "--find-renames", range])
        .current_dir(repo)
        .output()
        .await
        .context("spawn git diff --name-status")?;
    if !output.status.success() {
        return Err(anyhow!(
            "git diff --name-status exited {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let stdout = String::from_utf8(output.stdout).context("git diff non-utf8")?;
    Ok(parse_name_status(&stdout))
}

fn parse_name_status(s: &str) -> Vec<StatusEntry> {
    let mut out = Vec::new();
    let mut tokens = s.split('\0').filter(|t| !t.is_empty());
    while let Some(status) = tokens.next() {
        let kind = status.chars().next().unwrap_or('?');
        let (file_status, expect_two_paths) = match kind {
            'A' => (FileStatus::Added, false),
            'D' => (FileStatus::Deleted, false),
            'M' => (FileStatus::Modified, false),
            'R' => (FileStatus::Renamed, true),
            'C' => (FileStatus::Copied, true),
            'T' => (FileStatus::ModeOnly, false),
            _ => continue,
        };
        let old_path = match tokens.next() {
            Some(p) => p.to_string(),
            None => break,
        };
        let new_path = if expect_two_paths {
            tokens.next().map(|s| s.to_string())
        } else {
            None
        };
        out.push(StatusEntry { status: file_status, old_path, new_path });
    }
    out
}

async fn list_numstat(repo: &Path, range: &str) -> Result<HashMap<String, (u32, u32)>> {
    let output = Command::new("git")
        .args(["diff", "--numstat", "--find-renames", range])
        .current_dir(repo)
        .output()
        .await
        .context("spawn git diff --numstat")?;
    if !output.status.success() {
        return Err(anyhow!("git diff --numstat exited {}", output.status));
    }
    let stdout = String::from_utf8(output.stdout).context("numstat non-utf8")?;
    let mut out = HashMap::new();
    for line in stdout.lines() {
        let mut parts = line.split_whitespace();
        let adds = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
        let dels = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
        if let Some(path) = parts.next() {
            // numstat may emit "old => new"; collapse to new.
            let path = path.rsplit("=>").next().unwrap_or(path).trim();
            out.insert(path.to_string(), (adds, dels));
        }
    }
    Ok(out)
}

/// `git show <ref>:<path>`. Returns (content, is_binary, too_large).
async fn read_file(repo: &Path, gitref: &str, path: &str) -> (Option<String>, bool, bool) {
    let spec = format!("{gitref}:{path}");
    let output = match Command::new("git")
        .args(["show", &spec])
        .current_dir(repo)
        .output()
        .await
    {
        Ok(o) => o,
        Err(_) => return (None, false, false),
    };
    if !output.status.success() {
        return (None, false, false);
    }
    if output.stdout.len() > MAX_FILE_BYTES {
        return (None, false, true);
    }
    // Cheap binary check: any NUL byte in the first 8K.
    let head = &output.stdout[..output.stdout.len().min(8192)];
    if head.contains(&0u8) {
        return (None, true, false);
    }
    match String::from_utf8(output.stdout) {
        Ok(s) => (Some(s), false, false),
        // Treat invalid utf-8 as binary.
        Err(_) => (None, true, false),
    }
}

fn language_for(entry: &StatusEntry) -> Option<String> {
    let p = entry.new_path.as_deref().unwrap_or(&entry.old_path);
    let ext = std::path::Path::new(p)
        .extension()
        .and_then(|s| s.to_str())?
        .to_lowercase();
    // Mapping: extension → Monaco language id. Only the common ones;
    // unrecognised extensions become None → Monaco uses "plaintext".
    let lang = match ext.as_str() {
        "ts" | "tsx" => "typescript",
        "js" | "jsx" | "mjs" | "cjs" => "javascript",
        "rs" => "rust",
        "go" => "go",
        "py" => "python",
        "rb" => "ruby",
        "java" => "java",
        "kt" | "kts" => "kotlin",
        "swift" => "swift",
        "cpp" | "cc" | "cxx" | "hpp" | "hxx" | "h" => "cpp",
        "c" => "c",
        "cs" => "csharp",
        "md" | "markdown" => "markdown",
        "json" => "json",
        "yaml" | "yml" => "yaml",
        "toml" => "toml",
        "html" | "htm" => "html",
        "css" => "css",
        "scss" | "sass" => "scss",
        "sh" | "bash" | "zsh" => "shell",
        "sql" => "sql",
        _ => return None,
    };
    Some(lang.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_simple_status_stream() {
        // Real `-z` format uses NUL separators.
        let s = "M\0a.txt\0A\0b.txt\0D\0c.txt\0";
        let entries = parse_name_status(s);
        assert_eq!(entries.len(), 3);
        assert!(matches!(entries[0].status, FileStatus::Modified));
        assert_eq!(entries[0].old_path, "a.txt");
        assert!(matches!(entries[1].status, FileStatus::Added));
        assert_eq!(entries[1].old_path, "b.txt");
        assert!(matches!(entries[2].status, FileStatus::Deleted));
    }

    #[test]
    fn parses_rename_with_two_paths() {
        let s = "R\0old.txt\0new.txt\0";
        let entries = parse_name_status(s);
        assert_eq!(entries.len(), 1);
        assert!(matches!(entries[0].status, FileStatus::Renamed));
        assert_eq!(entries[0].old_path, "old.txt");
        assert_eq!(entries[0].new_path.as_deref(), Some("new.txt"));
    }

    #[test]
    fn maps_extensions_to_monaco_languages() {
        let cases = [
            ("a.rs", Some("rust")),
            ("a.tsx", Some("typescript")),
            ("a.py", Some("python")),
            ("a.unknown", None),
        ];
        for (name, expected) in cases {
            let e = StatusEntry {
                status: FileStatus::Modified,
                old_path: name.to_string(),
                new_path: None,
            };
            assert_eq!(language_for(&e).as_deref(), expected);
        }
    }
}
