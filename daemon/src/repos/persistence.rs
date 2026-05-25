//! Persistence layer for the repo registry.
//!
//! File format: a single `repos.json` keyed under
//! ~/Library/Application Support/dev.stackd.stackd/ on macOS.
//! Cross-platform via `directories::ProjectDirs`.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::paths;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PersistedRegistry {
    pub repos: Vec<PersistedRepo>,
    #[serde(default)]
    pub active_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PersistedRepo {
    pub id: String,
    pub path: PathBuf,
    pub display_name: String,
}

/// Where the registry lives on disk. Override with $STACKD_REGISTRY.
pub fn registry_path() -> Result<PathBuf> {
    if let Ok(override_path) = std::env::var("STACKD_REGISTRY") {
        return Ok(PathBuf::from(override_path));
    }
    Ok(paths::data_dir()?.join("repos.json"))
}

/// Load the registry from disk, or return a default empty registry if
/// the file doesn't exist. JSON parse errors fail loudly — we'd
/// rather refuse to start than silently lose the user's repo list.
pub async fn load() -> Result<PersistedRegistry> {
    let path = registry_path()?;
    match tokio::fs::read_to_string(&path).await {
        Ok(text) => {
            let registry: PersistedRegistry = serde_json::from_str(&text)
                .with_context(|| format!("parse {path:?}"))?;
            tracing::info!(
                repos = registry.repos.len(),
                path = %path.display(),
                "loaded repo registry"
            );
            Ok(registry)
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            tracing::info!(path = %path.display(), "no registry yet; starting fresh");
            Ok(PersistedRegistry::default())
        }
        Err(err) => Err(err).context("read registry"),
    }
}

/// Atomically write the registry to disk. Writes to a sibling
/// `.tmp` and renames on success — never leaves a half-written
/// registry on crash.
pub async fn save(registry: &PersistedRegistry) -> Result<()> {
    let path = registry_path()?;
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .with_context(|| format!("create dir {parent:?}"))?;
    }
    let json = serde_json::to_vec_pretty(registry).context("serialize registry")?;
    let tmp = path.with_extension("json.tmp");
    tokio::fs::write(&tmp, &json)
        .await
        .with_context(|| format!("write {tmp:?}"))?;
    tokio::fs::rename(&tmp, &path)
        .await
        .with_context(|| format!("rename {tmp:?} -> {path:?}"))?;
    Ok(())
}

/// Deterministic id from an absolute path. We hash with a 64-bit
/// FNV-style to keep ids short + readable; collisions on user repo
/// paths are vanishingly unlikely.
pub fn id_for_path(path: &Path) -> String {
    let s = path.to_string_lossy();
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("repo-{h:016x}")
}
