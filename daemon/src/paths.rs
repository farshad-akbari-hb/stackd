//! Filesystem paths the daemon uses. Centralized so tests can override.
//!
//! Default values (per TECH-STACK §3 and DESIGN.md §15):
//!   - socket:    `<data_dir>/stackd/daemon.sock`
//!   - log dir:   `<data_dir>/stackd/logs/`
//!
//! On macOS, `data_dir` is `~/Library/Application Support`. On Linux,
//! `~/.local/share`. On Windows it's `%APPDATA%` (but Windows uses a
//! named pipe instead of a Unix socket; see DESIGN.md §15).

use std::path::PathBuf;

use anyhow::{anyhow, Result};
use directories::ProjectDirs;

const QUALIFIER: &str = "dev";
const ORG: &str = "stackd";
const APP: &str = "stackd";

fn project_dirs() -> Result<ProjectDirs> {
    ProjectDirs::from(QUALIFIER, ORG, APP)
        .ok_or_else(|| anyhow!("could not determine platform data dir"))
}

/// Path to the daemon's Unix socket.
///
/// Override with `STACKD_SOCKET=/tmp/whatever.sock` for tests.
pub fn socket_path() -> Result<PathBuf> {
    if let Ok(override_path) = std::env::var("STACKD_SOCKET") {
        return Ok(PathBuf::from(override_path));
    }
    Ok(project_dirs()?.data_local_dir().join("daemon.sock"))
}

/// Directory the daemon writes logs into. Caller `create_dir_all`s.
pub fn log_dir() -> Result<PathBuf> {
    if let Ok(override_path) = std::env::var("STACKD_LOG_DIR") {
        return Ok(PathBuf::from(override_path));
    }
    Ok(project_dirs()?.data_local_dir().join("logs"))
}

/// Top-level daemon data dir. Used for repos.json, future SQLite
/// journal, etc.
pub fn data_dir() -> Result<PathBuf> {
    if let Ok(override_path) = std::env::var("STACKD_DATA_DIR") {
        return Ok(PathBuf::from(override_path));
    }
    Ok(project_dirs()?.data_local_dir().to_path_buf())
}
