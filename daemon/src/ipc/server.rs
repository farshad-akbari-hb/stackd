//! The Unix-socket listener.
//!
//! Owns the socket file lifecycle: removes a stale socket if found
//! (assumes single daemon per user) and `chmod 0600`s the new one so
//! only the owning uid can connect. Spawns `serve_connection` for each
//! accepted client.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use tokio::net::UnixListener;

use super::connection::serve_connection;
use crate::app::AppState;

pub struct Server {
    socket_path: PathBuf,
    app: Arc<AppState>,
}

impl Server {
    pub fn new(socket_path: PathBuf, app: Arc<AppState>) -> Self {
        Self { socket_path, app }
    }

    /// Bind and serve forever. Cancellation = drop the task.
    pub async fn run(self) -> Result<()> {
        // Make sure parent dir exists. The dir is created by main.rs
        // already, but be defensive in case we're called from a test.
        if let Some(parent) = self.socket_path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("create dir {parent:?}"))?;
        }

        // Remove a stale socket if present. Note: this races with a
        // second daemon starting at the same instant — the
        // advisory-lock label protocol from DESIGN.md §8 handles that
        // at the merge-op layer; here we'd just lose the bind.
        if self.socket_path.exists() {
            fs::remove_file(&self.socket_path)
                .with_context(|| format!("remove stale socket {:?}", self.socket_path))?;
        }

        let listener = UnixListener::bind(&self.socket_path)
            .with_context(|| format!("bind {:?}", self.socket_path))?;

        Self::chmod_socket(&self.socket_path)?;
        tracing::info!(socket = %self.socket_path.display(), "ipc listener up");

        loop {
            let (stream, _addr) = listener
                .accept()
                .await
                .context("accept new connection")?;
            let app = self.app.clone();
            tokio::spawn(async move {
                if let Err(err) = serve_connection(stream, app).await {
                    tracing::warn!(?err, "connection ended with error");
                }
            });
        }
    }

    /// Lock the socket file to the owning user. The advisory but
    /// belt-and-suspenders form of "no other uid can connect" — the
    /// in-process uid check from DESIGN.md §15 will come in M1.
    fn chmod_socket(path: &Path) -> Result<()> {
        let mut perm = fs::metadata(path)
            .with_context(|| format!("stat {path:?}"))?
            .permissions();
        perm.set_mode(0o600);
        fs::set_permissions(path, perm).context("chmod socket")?;
        Ok(())
    }
}
