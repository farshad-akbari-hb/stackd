//! Journal storage operations. Wraps a `rusqlite::Connection`
//! behind a `tokio::sync::Mutex` so the daemon's async code can
//! await without holding the connection across .await points.
//!
//! All writes happen *before* the corresponding external call. This
//! is the DESIGN.md §7 contract: on crash mid-step, the next start
//! re-executes from the journal's last recorded state.

use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use uuid::Uuid;

use super::schema::CREATE_SQL;

#[derive(Clone)]
pub struct Journal {
    conn: Arc<Mutex<Connection>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MergeOpRecord {
    pub id: String,
    pub repo_path: String,
    pub trunk: String,
    pub strategy: String,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub state: String,
    pub last_error: Option<String>,
    pub requested_cancel: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PerBranchRecord {
    pub merge_op_id: String,
    pub seq: i32,
    pub branch: String,
    pub pr_number: Option<u32>,
    pub state: String,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
    pub last_error: Option<String>,
}

impl Journal {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("create {parent:?}"))?;
        }
        let conn = Connection::open(path).with_context(|| format!("open {path:?}"))?;
        conn.execute_batch(CREATE_SQL).context("create schema")?;
        Ok(Self { conn: Arc::new(Mutex::new(conn)) })
    }

    /// In-memory journal — used by tests + when the daemon is
    /// running with STACKD_EPHEMERAL=1 (M3 W10 dev convenience).
    pub fn in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory().context("open in-memory")?;
        conn.execute_batch(CREATE_SQL).context("create schema")?;
        Ok(Self { conn: Arc::new(Mutex::new(conn)) })
    }

    pub fn new_op_id() -> String {
        Uuid::new_v4().to_string()
    }

    pub async fn record_op_start(
        &self,
        op: &MergeOpRecord,
    ) -> Result<()> {
        let conn = self.conn.lock().await;
        conn.execute(
            "INSERT INTO merge_ops (id, repo_path, trunk, strategy, started_at, state, requested_cancel)
             VALUES (?, ?, ?, ?, ?, ?, 0)",
            params![op.id, op.repo_path, op.trunk, op.strategy, op.started_at, op.state],
        )?;
        Ok(())
    }

    /// Update the lifecycle state of an in-flight op. Used by M3 W10
    /// reconciliation when a kill-restart finds a row in an
    /// intermediate state (e.g. 'retargeting') and wants to mark it
    /// recovered before re-execution.
    #[allow(dead_code)]
    pub async fn set_op_state(&self, id: &str, state: &str) -> Result<()> {
        let conn = self.conn.lock().await;
        conn.execute(
            "UPDATE merge_ops SET state = ? WHERE id = ?",
            params![state, id],
        )?;
        Ok(())
    }

    pub async fn finish_op(
        &self,
        id: &str,
        final_state: &str,
        error: Option<&str>,
        finished_at: &str,
    ) -> Result<()> {
        let conn = self.conn.lock().await;
        conn.execute(
            "UPDATE merge_ops
             SET state = ?, last_error = ?, finished_at = ?
             WHERE id = ?",
            params![final_state, error, finished_at, id],
        )?;
        Ok(())
    }

    pub async fn record_branch_step(&self, rec: &PerBranchRecord) -> Result<()> {
        let conn = self.conn.lock().await;
        conn.execute(
            "INSERT INTO per_branch_ops
             (merge_op_id, seq, branch, pr_number, state, started_at, finished_at, last_error)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(merge_op_id, seq)
             DO UPDATE SET state = excluded.state,
                           started_at = COALESCE(excluded.started_at, per_branch_ops.started_at),
                           finished_at = excluded.finished_at,
                           last_error = excluded.last_error",
            params![
                rec.merge_op_id,
                rec.seq,
                rec.branch,
                rec.pr_number,
                rec.state,
                rec.started_at,
                rec.finished_at,
                rec.last_error,
            ],
        )?;
        Ok(())
    }

    pub async fn append_audit(
        &self,
        op_id: Option<&str>,
        kind: &str,
        detail: Option<&str>,
        timestamp: &str,
    ) -> Result<()> {
        let conn = self.conn.lock().await;
        conn.execute(
            "INSERT INTO audit_log (merge_op_id, timestamp, kind, detail) VALUES (?, ?, ?, ?)",
            params![op_id, timestamp, kind, detail],
        )?;
        Ok(())
    }

    pub async fn open_ops(&self) -> Result<Vec<MergeOpRecord>> {
        let conn = self.conn.lock().await;
        let mut stmt = conn.prepare(
            "SELECT id, repo_path, trunk, strategy, started_at, finished_at,
                    state, last_error, requested_cancel
             FROM merge_ops
             WHERE state NOT IN ('done', 'failed', 'cancelled')
             ORDER BY started_at",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(MergeOpRecord {
                id: row.get(0)?,
                repo_path: row.get(1)?,
                trunk: row.get(2)?,
                strategy: row.get(3)?,
                started_at: row.get(4)?,
                finished_at: row.get(5)?,
                state: row.get(6)?,
                last_error: row.get(7)?,
                requested_cancel: {
                    let v: i32 = row.get(8)?;
                    v != 0
                },
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub async fn branch_steps(&self, op_id: &str) -> Result<Vec<PerBranchRecord>> {
        let conn = self.conn.lock().await;
        let mut stmt = conn.prepare(
            "SELECT merge_op_id, seq, branch, pr_number, state, started_at,
                    finished_at, last_error
             FROM per_branch_ops
             WHERE merge_op_id = ?
             ORDER BY seq",
        )?;
        let rows = stmt.query_map([op_id], |row| {
            Ok(PerBranchRecord {
                merge_op_id: row.get(0)?,
                seq: row.get(1)?,
                branch: row.get(2)?,
                pr_number: row.get(3)?,
                state: row.get(4)?,
                started_at: row.get(5)?,
                finished_at: row.get(6)?,
                last_error: row.get(7)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn round_trips_op_and_steps() {
        let j = Journal::in_memory().expect("open");
        let id = Journal::new_op_id();
        let op = MergeOpRecord {
            id: id.clone(),
            repo_path: "/tmp/r".into(),
            trunk: "main".into(),
            strategy: "squash".into(),
            started_at: "2026-05-25T03:30:00Z".into(),
            finished_at: None,
            state: "running".into(),
            last_error: None,
            requested_cancel: false,
        };
        j.record_op_start(&op).await.unwrap();

        let step = PerBranchRecord {
            merge_op_id: id.clone(),
            seq: 1,
            branch: "feature/a".into(),
            pr_number: Some(7),
            state: "merging".into(),
            started_at: Some("2026-05-25T03:30:01Z".into()),
            finished_at: None,
            last_error: None,
        };
        j.record_branch_step(&step).await.unwrap();

        let open = j.open_ops().await.unwrap();
        assert_eq!(open.len(), 1);
        assert_eq!(open[0].id, id);

        let steps = j.branch_steps(&id).await.unwrap();
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].branch, "feature/a");

        j.finish_op(&id, "done", None, "2026-05-25T03:30:10Z")
            .await
            .unwrap();
        let open = j.open_ops().await.unwrap();
        assert_eq!(open.len(), 0);
    }

    #[tokio::test]
    async fn audit_appends() {
        let j = Journal::in_memory().expect("open");
        j.append_audit(None, "daemon_start", Some("v0.0.0"), "2026-05-25T00:00:00Z")
            .await
            .unwrap();
        // Smoke — explicit count query would need another fn; we
        // already proved INSERT works.
    }
}
