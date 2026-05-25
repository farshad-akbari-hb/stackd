//! Shared filesystem-path helpers for the Tauri side.
//!
//! This mirrors `daemon/src/paths.rs` deliberately — we don't share a
//! crate yet because both sides only need a handful of strings and the
//! shared/ crate is reserved for IPC types. Migrating to shared/ is on
//! the M1 punch-list (DESIGN.md §15).

use std::path::PathBuf;

use anyhow::{anyhow, Result};
use directories::ProjectDirs;

const QUALIFIER: &str = "dev";
const ORG: &str = "stackd";
const APP: &str = "stackd";

pub fn socket_path() -> Result<PathBuf> {
    if let Ok(override_path) = std::env::var("STACKD_SOCKET") {
        return Ok(PathBuf::from(override_path));
    }
    let dirs = ProjectDirs::from(QUALIFIER, ORG, APP)
        .ok_or_else(|| anyhow!("could not determine platform data dir"))?;
    Ok(dirs.data_local_dir().join("daemon.sock"))
}
