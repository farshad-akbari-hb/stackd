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
use chrono::{DateTime, TimeZone, Utc};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use uuid::Uuid;

use super::schema::{
    CREATE_INDEXES_SQL, CREATE_TABLES_SQL, MIGRATE_V1_TO_V2_SQL, MIGRATE_V2_TO_V3_SQL,
    SCHEMA_VERSION,
};
use crate::repos::persistence::id_for_path;

#[derive(Clone)]
pub struct Journal {
    conn: Arc<Mutex<Connection>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MergeOpRecord {
    pub id: String,
    pub repo_path: String,
    /// Stable id (matches `repos::persistence::id_for_path`). Backfilled
    /// for pre-v2 rows during migration.
    #[serde(default)]
    pub repo_id: String,
    pub trunk: String,
    pub strategy: String,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub state: String,
    pub last_error: Option<String>,
    pub requested_cancel: bool,
    /// v3: original branch list serialised as JSON
    /// (`[{"branch":..,"pr_number":..}, ...]`) so we can resume after a
    /// restart without re-asking the GUI. None for pre-v3 rows.
    #[serde(default)]
    pub branches_json: Option<String>,
    /// v3: lock-label identity from the original request. None for
    /// pre-v3 rows.
    #[serde(default)]
    pub username: Option<String>,
    /// v3: the `seq` of the paused branch. Set when state transitions
    /// to `paused`; cleared (back to None) on resume completion. Only
    /// meaningful while state = 'paused'.
    #[serde(default)]
    pub last_paused_seq: Option<i32>,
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

/// One merged PR inside a merge op, surfaced by `list_merge_history`.
/// Only populated for steps that reached `Done`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MergedPrSummary {
    pub seq: i32,
    pub branch: String,
    pub pr_number: Option<u32>,
    pub finished_at: Option<String>,
}

/// What the History view consumes: one merge op + its merged PRs.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MergeHistoryRow {
    pub id: String,
    pub repo_id: String,
    pub repo_path: String,
    pub trunk: String,
    pub strategy: String,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub state: String,
    pub last_error: Option<String>,
    pub prs: Vec<MergedPrSummary>,
}

impl Journal {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("create {parent:?}"))?;
        }
        let mut conn = Connection::open(path).with_context(|| format!("open {path:?}"))?;
        Self::migrate(&mut conn).context("migrate schema")?;
        Ok(Self { conn: Arc::new(Mutex::new(conn)) })
    }

    /// In-memory journal — used by tests + when the daemon is
    /// running with STACKD_EPHEMERAL=1 (M3 W10 dev convenience).
    pub fn in_memory() -> Result<Self> {
        let mut conn = Connection::open_in_memory().context("open in-memory")?;
        Self::migrate(&mut conn).context("migrate schema")?;
        Ok(Self { conn: Arc::new(Mutex::new(conn)) })
    }

    /// Walk the on-disk schema forward to `SCHEMA_VERSION`. Three
    /// steps in order:
    ///   1. CREATE_TABLES_SQL (idempotent — no v2-only column refs).
    ///   2. Per-version migration if the on-disk version trails.
    ///   3. CREATE_INDEXES_SQL (safe now that v2 columns exist).
    fn migrate(conn: &mut Connection) -> Result<()> {
        // Step 1: base tables + schema_version seed.
        conn.execute_batch(CREATE_TABLES_SQL).context("create tables")?;

        let on_disk: i32 = conn
            .query_row("SELECT version FROM schema_version", [], |r| r.get(0))
            .context("read schema_version")?;

        if on_disk > SCHEMA_VERSION {
            anyhow::bail!(
                "journal schema_version {on_disk} is newer than daemon ({SCHEMA_VERSION}); refusing to downgrade"
            );
        }

        if on_disk < SCHEMA_VERSION {
            let tx = conn.transaction().context("begin migration tx")?;

            if on_disk < 2 {
                // v1 had merge_ops without `repo_id` and stored
                // timestamps as `@<unix_seconds>` (driver::now_iso
                // bug). Add the column, backfill from repo_path,
                // rewrite timestamps.
                tx.execute_batch(MIGRATE_V1_TO_V2_SQL)
                    .context("alter merge_ops")?;

                // Backfill repo_id.
                {
                    let mut stmt = tx.prepare("SELECT id, repo_path FROM merge_ops")?;
                    let rows: Vec<(String, String)> = stmt
                        .query_map([], |r| {
                            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
                        })?
                        .collect::<rusqlite::Result<_>>()?;
                    drop(stmt);
                    for (id, repo_path) in rows {
                        let rid = id_for_path(Path::new(&repo_path));
                        tx.execute(
                            "UPDATE merge_ops SET repo_id = ? WHERE id = ?",
                            params![rid, id],
                        )?;
                    }
                }

                // Rewrite any `@<unix>` timestamps to RFC 3339. New
                // rows are already correct.
                rewrite_at_timestamps(
                    &tx,
                    "merge_ops",
                    &["started_at", "finished_at"],
                )?;
                rewrite_at_timestamps(
                    &tx,
                    "per_branch_ops",
                    &["started_at", "finished_at"],
                )?;
                rewrite_at_timestamps(&tx, "audit_log", &["timestamp"])?;
            }

            if on_disk < 3 {
                // v3: pause/resume support. Three new columns on
                // merge_ops, all nullable so historical rows stay
                // valid without a backfill.
                tx.execute_batch(MIGRATE_V2_TO_V3_SQL)
                    .context("alter merge_ops for v3")?;
            }

            tx.execute(
                "UPDATE schema_version SET version = ?",
                params![SCHEMA_VERSION],
            )?;
            tx.commit().context("commit migration")?;
        }

        // Step 3: indexes that reference v2 columns. Always runs (cheap
        // because IF NOT EXISTS).
        conn.execute_batch(CREATE_INDEXES_SQL)
            .context("create indexes")?;
        Ok(())
    }

    pub fn new_op_id() -> String {
        Uuid::new_v4().to_string()
    }

    pub async fn record_op_start(&self, op: &MergeOpRecord) -> Result<()> {
        let conn = self.conn.lock().await;
        conn.execute(
            "INSERT INTO merge_ops
                (id, repo_path, repo_id, trunk, strategy, started_at, state,
                 requested_cancel, branches_json, username, last_paused_seq)
             VALUES (?, ?, ?, ?, ?, ?, ?, 0, ?, ?, ?)",
            params![
                op.id,
                op.repo_path,
                op.repo_id,
                op.trunk,
                op.strategy,
                op.started_at,
                op.state,
                op.branches_json,
                op.username,
                op.last_paused_seq,
            ],
        )?;
        Ok(())
    }

    /// Stamp an op as paused on a specific branch seq. Idempotent —
    /// re-pausing on the same seq is a no-op state-wise.
    pub async fn mark_op_paused(&self, id: &str, paused_seq: i32) -> Result<()> {
        let conn = self.conn.lock().await;
        conn.execute(
            "UPDATE merge_ops
             SET state = 'paused', last_paused_seq = ?
             WHERE id = ?",
            params![paused_seq, id],
        )?;
        Ok(())
    }

    /// Move a paused op back into the `running` state and clear the
    /// pause marker. Called at the top of `resume_paused`.
    pub async fn mark_op_resumed(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().await;
        conn.execute(
            "UPDATE merge_ops
             SET state = 'running', last_paused_seq = NULL
             WHERE id = ?",
            params![id],
        )?;
        Ok(())
    }

    /// Look up the (at most one) paused merge op for a repo. We
    /// permit only one paused op per repo at a time (see
    /// `merge::merge_stack` start-gate) so this returns the most-
    /// recent match if any.
    pub async fn find_paused_op_for_repo(&self, repo_id: &str) -> Result<Option<MergeOpRecord>> {
        let conn = self.conn.lock().await;
        let mut stmt = conn.prepare(
            "SELECT id, repo_path, COALESCE(repo_id, ''), trunk, strategy, started_at,
                    finished_at, state, last_error, requested_cancel,
                    branches_json, username, last_paused_seq
             FROM merge_ops
             WHERE repo_id = ? AND state = 'paused'
             ORDER BY started_at DESC
             LIMIT 1",
        )?;
        let mut rows = stmt.query(params![repo_id])?;
        if let Some(row) = rows.next()? {
            return Ok(Some(row_to_op(row)?));
        }
        Ok(None)
    }

    /// Fetch one op by id. Used by the resume entrypoint to load the
    /// full request context (branch list, trunk, strategy, username).
    pub async fn op_by_id(&self, id: &str) -> Result<Option<MergeOpRecord>> {
        let conn = self.conn.lock().await;
        let mut stmt = conn.prepare(
            "SELECT id, repo_path, COALESCE(repo_id, ''), trunk, strategy, started_at,
                    finished_at, state, last_error, requested_cancel,
                    branches_json, username, last_paused_seq
             FROM merge_ops
             WHERE id = ?",
        )?;
        let mut rows = stmt.query(params![id])?;
        if let Some(row) = rows.next()? {
            return Ok(Some(row_to_op(row)?));
        }
        Ok(None)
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
            "SELECT id, repo_path, COALESCE(repo_id, ''), trunk, strategy, started_at,
                    finished_at, state, last_error, requested_cancel,
                    branches_json, username, last_paused_seq
             FROM merge_ops
             WHERE state NOT IN ('done', 'failed', 'cancelled', 'aborted')
             ORDER BY started_at",
        )?;
        let rows = stmt.query_map([], row_to_op)?;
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

    /// History query: terminal merge ops for one repo, newest first,
    /// with the nested list of PRs that reached `Done`.
    ///
    /// Two SELECTs instead of a join because the per-op row count is
    /// 1..~10 in practice — grouping in Rust is simpler than reshaping
    /// a flat join result and dodges JSON aggregation.
    pub async fn list_merge_history(
        &self,
        repo_id: &str,
        limit: u32,
        offset: u32,
    ) -> Result<Vec<MergeHistoryRow>> {
        let conn = self.conn.lock().await;

        let mut ops_stmt = conn.prepare(
            "SELECT id, repo_path, COALESCE(repo_id, ''), trunk, strategy,
                    started_at, finished_at, state, last_error
             FROM merge_ops
             WHERE repo_id = ?
               AND state IN ('done', 'failed', 'cancelled', 'aborted')
             ORDER BY COALESCE(finished_at, started_at) DESC
             LIMIT ? OFFSET ?",
        )?;
        let ops: Vec<MergeHistoryRow> = ops_stmt
            .query_map(params![repo_id, limit, offset], |row| {
                Ok(MergeHistoryRow {
                    id: row.get(0)?,
                    repo_path: row.get(1)?,
                    repo_id: row.get(2)?,
                    trunk: row.get(3)?,
                    strategy: row.get(4)?,
                    started_at: row.get(5)?,
                    finished_at: row.get(6)?,
                    state: row.get(7)?,
                    last_error: row.get(8)?,
                    prs: Vec::new(),
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        drop(ops_stmt);

        if ops.is_empty() {
            return Ok(ops);
        }

        // One PR query per op. Fine for limit=50 — keeps the prepared
        // statement simple and avoids building an IN (?,?,…) clause.
        let mut prs_stmt = conn.prepare(
            "SELECT seq, branch, pr_number, finished_at
             FROM per_branch_ops
             WHERE merge_op_id = ? AND state = 'done'
             ORDER BY seq",
        )?;

        let mut out = Vec::with_capacity(ops.len());
        for mut op in ops {
            let prs: Vec<MergedPrSummary> = prs_stmt
                .query_map(params![op.id], |row| {
                    Ok(MergedPrSummary {
                        seq: row.get(0)?,
                        branch: row.get(1)?,
                        pr_number: row.get(2)?,
                        finished_at: row.get(3)?,
                    })
                })?
                .collect::<rusqlite::Result<_>>()?;
            op.prs = prs;
            out.push(op);
        }
        Ok(out)
    }

    /// Delete terminal merge ops finished before `before_iso` plus
    /// their per-branch + audit children. Returns deleted op count.
    ///
    /// `before_iso` is compared as text, which works because RFC 3339
    /// sorts lexicographically. NULL `finished_at` rows are kept —
    /// they're either still in flight (shouldn't happen for terminal
    /// states, but safety) or pre-v2 backfill gaps.
    pub async fn prune_history(&self, before_iso: &str) -> Result<u32> {
        let mut conn = self.conn.lock().await;
        let tx = conn.transaction().context("begin prune tx")?;

        let mut stmt = tx.prepare(
            "SELECT id FROM merge_ops
             WHERE state IN ('done', 'failed', 'cancelled', 'aborted')
               AND finished_at IS NOT NULL
               AND finished_at < ?",
        )?;
        let ids: Vec<String> = stmt
            .query_map(params![before_iso], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<_>>()?;
        drop(stmt);

        for id in &ids {
            tx.execute("DELETE FROM per_branch_ops WHERE merge_op_id = ?", params![id])?;
            tx.execute("DELETE FROM audit_log WHERE merge_op_id = ?", params![id])?;
            tx.execute("DELETE FROM merge_ops WHERE id = ?", params![id])?;
        }

        tx.commit().context("commit prune")?;
        Ok(ids.len() as u32)
    }
}

/// Shared row→record mapper for any query that selects the full
/// `merge_ops` column set in the canonical order. Used by `open_ops`,
/// `op_by_id`, and `find_paused_op_for_repo`. Keeping the column order
/// identical across those queries means a single mapper suffices and
/// drift between callers becomes a compile error.
fn row_to_op(row: &rusqlite::Row<'_>) -> rusqlite::Result<MergeOpRecord> {
    Ok(MergeOpRecord {
        id: row.get(0)?,
        repo_path: row.get(1)?,
        repo_id: row.get(2)?,
        trunk: row.get(3)?,
        strategy: row.get(4)?,
        started_at: row.get(5)?,
        finished_at: row.get(6)?,
        state: row.get(7)?,
        last_error: row.get(8)?,
        requested_cancel: {
            let v: i32 = row.get(9)?;
            v != 0
        },
        branches_json: row.get(10)?,
        username: row.get(11)?,
        last_paused_seq: row.get(12)?,
    })
}

/// Translate `@<unix_seconds>` to RFC 3339 in-place for the named
/// columns. Pre-v2 rows used the buggy `now_iso` format; this rewrites
/// them so list/sort queries don't see a mix.
fn rewrite_at_timestamps(
    tx: &rusqlite::Transaction<'_>,
    table: &str,
    columns: &[&str],
) -> Result<()> {
    for col in columns {
        // Select rows whose timestamp starts with '@'. Build the new
        // value in Rust because SQLite's date functions need a known
        // input format and we want a single source of truth.
        let sql = format!("SELECT rowid, {col} FROM {table} WHERE {col} LIKE '@%'");
        let mut stmt = tx.prepare(&sql)?;
        let updates: Vec<(i64, String)> = stmt
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        drop(stmt);
        for (rowid, old) in updates {
            let Some(new) = convert_at_to_rfc3339(&old) else {
                continue;
            };
            let upd = format!("UPDATE {table} SET {col} = ? WHERE rowid = ?");
            tx.execute(&upd, params![new, rowid])?;
        }
    }
    Ok(())
}

/// `@1716595200` → `2024-05-25T00:00:00Z`. Returns None for unparseable
/// inputs — caller leaves the row alone.
fn convert_at_to_rfc3339(raw: &str) -> Option<String> {
    let secs: i64 = raw.strip_prefix('@')?.parse().ok()?;
    let dt: DateTime<Utc> = Utc.timestamp_opt(secs, 0).single()?;
    Some(dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_op(id: &str, repo_path: &str, repo_id: &str) -> MergeOpRecord {
        MergeOpRecord {
            id: id.into(),
            repo_path: repo_path.into(),
            repo_id: repo_id.into(),
            trunk: "main".into(),
            strategy: "squash".into(),
            started_at: "2026-05-25T03:30:00Z".into(),
            finished_at: None,
            state: "running".into(),
            last_error: None,
            requested_cancel: false,
            branches_json: None,
            username: None,
            last_paused_seq: None,
        }
    }

    #[tokio::test]
    async fn round_trips_op_and_steps() {
        let j = Journal::in_memory().expect("open");
        let id = Journal::new_op_id();
        let op = sample_op(&id, "/tmp/r", "repo-aaaa");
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
        assert_eq!(open[0].repo_id, "repo-aaaa");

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
    }

    #[tokio::test]
    async fn list_merge_history_only_returns_terminal_ops_for_repo() {
        let j = Journal::in_memory().unwrap();

        // op1: done, repo A — should show up.
        let id1 = Journal::new_op_id();
        j.record_op_start(&sample_op(&id1, "/repo/a", "repo-a"))
            .await
            .unwrap();
        j.finish_op(&id1, "done", None, "2026-05-25T03:30:10Z")
            .await
            .unwrap();

        // op2: still running, repo A — must NOT appear.
        let id2 = Journal::new_op_id();
        j.record_op_start(&sample_op(&id2, "/repo/a", "repo-a"))
            .await
            .unwrap();

        // op3: failed, repo B — must NOT appear when filtering by repo A.
        let id3 = Journal::new_op_id();
        j.record_op_start(&sample_op(&id3, "/repo/b", "repo-b"))
            .await
            .unwrap();
        j.finish_op(&id3, "failed", Some("nope"), "2026-05-25T03:31:00Z")
            .await
            .unwrap();

        let rows = j.list_merge_history("repo-a", 50, 0).await.unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, id1);
        assert_eq!(rows[0].state, "done");
    }

    #[tokio::test]
    async fn list_merge_history_nests_only_done_prs() {
        let j = Journal::in_memory().unwrap();
        let id = Journal::new_op_id();
        j.record_op_start(&sample_op(&id, "/repo/a", "repo-a"))
            .await
            .unwrap();

        // Two PRs: one Done, one Failed mid-flight.
        for (seq, branch, pr, state) in [
            (1, "feature/a", 10, "done"),
            (2, "feature/b", 11, "failed"),
        ] {
            j.record_branch_step(&PerBranchRecord {
                merge_op_id: id.clone(),
                seq,
                branch: branch.into(),
                pr_number: Some(pr),
                state: state.into(),
                started_at: Some("2026-05-25T03:30:00Z".into()),
                finished_at: Some("2026-05-25T03:30:10Z".into()),
                last_error: None,
            })
            .await
            .unwrap();
        }
        j.finish_op(&id, "failed", Some("stopped"), "2026-05-25T03:30:20Z")
            .await
            .unwrap();

        let rows = j.list_merge_history("repo-a", 50, 0).await.unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].prs.len(), 1, "only the done PR is nested");
        assert_eq!(rows[0].prs[0].branch, "feature/a");
        assert_eq!(rows[0].prs[0].pr_number, Some(10));
    }

    #[tokio::test]
    async fn list_merge_history_orders_by_finished_desc() {
        let j = Journal::in_memory().unwrap();
        for (id, ts) in [
            ("aaaa", "2026-05-20T00:00:00Z"),
            ("bbbb", "2026-05-25T00:00:00Z"),
            ("cccc", "2026-05-22T00:00:00Z"),
        ] {
            j.record_op_start(&sample_op(id, "/repo/a", "repo-a"))
                .await
                .unwrap();
            j.finish_op(id, "done", None, ts).await.unwrap();
        }
        let rows = j.list_merge_history("repo-a", 50, 0).await.unwrap();
        let ids: Vec<&str> = rows.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, vec!["bbbb", "cccc", "aaaa"]);
    }

    #[tokio::test]
    async fn prune_history_drops_terminal_ops_and_children() {
        let j = Journal::in_memory().unwrap();

        let old = Journal::new_op_id();
        j.record_op_start(&sample_op(&old, "/repo/a", "repo-a"))
            .await
            .unwrap();
        j.record_branch_step(&PerBranchRecord {
            merge_op_id: old.clone(),
            seq: 1,
            branch: "feature/old".into(),
            pr_number: Some(1),
            state: "done".into(),
            started_at: None,
            finished_at: Some("2026-01-01T00:00:00Z".into()),
            last_error: None,
        })
        .await
        .unwrap();
        j.append_audit(Some(&old), "merge_done", None, "2026-01-01T00:00:00Z")
            .await
            .unwrap();
        j.finish_op(&old, "done", None, "2026-01-01T00:00:00Z")
            .await
            .unwrap();

        let recent = Journal::new_op_id();
        j.record_op_start(&sample_op(&recent, "/repo/a", "repo-a"))
            .await
            .unwrap();
        j.finish_op(&recent, "done", None, "2026-05-20T00:00:00Z")
            .await
            .unwrap();

        let deleted = j.prune_history("2026-05-01T00:00:00Z").await.unwrap();
        assert_eq!(deleted, 1);

        let rows = j.list_merge_history("repo-a", 50, 0).await.unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, recent);
    }

    #[test]
    fn convert_at_to_rfc3339_basic() {
        // 1716595200 = 2024-05-24T22:40:00Z (sanity check via online tool)
        let got = convert_at_to_rfc3339("@1716595200").unwrap();
        assert!(got.ends_with("Z"));
        assert!(got.starts_with("2024-"));
    }

    #[test]
    fn convert_at_to_rfc3339_rejects_garbage() {
        assert!(convert_at_to_rfc3339("hello").is_none());
        assert!(convert_at_to_rfc3339("@nope").is_none());
    }

    #[tokio::test]
    async fn pause_mark_and_lookup_round_trip() {
        let j = Journal::in_memory().unwrap();
        let id = Journal::new_op_id();
        let mut op = sample_op(&id, "/repo/x", "repo-x");
        op.branches_json = Some(r#"[{"branch":"feat/a","pr_number":10}]"#.to_string());
        op.username = Some("tester".into());
        j.record_op_start(&op).await.unwrap();

        // Initially nothing paused for the repo.
        assert!(j.find_paused_op_for_repo("repo-x").await.unwrap().is_none());

        j.mark_op_paused(&id, 1).await.unwrap();
        let found = j
            .find_paused_op_for_repo("repo-x")
            .await
            .unwrap()
            .expect("paused row");
        assert_eq!(found.id, id);
        assert_eq!(found.state, "paused");
        assert_eq!(found.last_paused_seq, Some(1));
        assert_eq!(found.username.as_deref(), Some("tester"));
        assert!(found.branches_json.as_deref().unwrap().contains("feat/a"));

        // Resume clears the marker and flips state back to running.
        j.mark_op_resumed(&id).await.unwrap();
        let after = j.op_by_id(&id).await.unwrap().unwrap();
        assert_eq!(after.state, "running");
        assert_eq!(after.last_paused_seq, None);
        assert!(j.find_paused_op_for_repo("repo-x").await.unwrap().is_none());
    }

    #[tokio::test]
    async fn open_ops_includes_paused_rows() {
        let j = Journal::in_memory().unwrap();
        let id = Journal::new_op_id();
        j.record_op_start(&sample_op(&id, "/repo/x", "repo-x"))
            .await
            .unwrap();
        j.mark_op_paused(&id, 2).await.unwrap();
        let open = j.open_ops().await.unwrap();
        assert_eq!(open.len(), 1);
        assert_eq!(open[0].state, "paused");
        assert_eq!(open[0].last_paused_seq, Some(2));
    }

    #[tokio::test]
    async fn aborted_state_excluded_from_open_and_included_in_history() {
        let j = Journal::in_memory().unwrap();
        let id = Journal::new_op_id();
        j.record_op_start(&sample_op(&id, "/repo/x", "repo-x"))
            .await
            .unwrap();
        j.finish_op(&id, "aborted", Some("user abort"), "2026-05-25T03:31:00Z")
            .await
            .unwrap();
        // open_ops must drop aborted rows (it's terminal).
        assert!(j.open_ops().await.unwrap().is_empty());
        // History surfaces them so the user can see what they aborted.
        let hist = j.list_merge_history("repo-x", 50, 0).await.unwrap();
        assert_eq!(hist.len(), 1);
        assert_eq!(hist[0].state, "aborted");
    }

    #[tokio::test]
    async fn migration_backfills_repo_id_and_iso_from_v1() {
        // Build a v1-shaped DB by hand: schema_version=1, merge_ops
        // without repo_id, timestamps as @<unix>.
        let path = std::env::temp_dir()
            .join(format!("stackd-journal-test-{}.sqlite", Uuid::new_v4()));
        // Clean up if a prior run left it behind.
        let _ = std::fs::remove_file(&path);
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                r#"
                CREATE TABLE schema_version (version INTEGER NOT NULL);
                INSERT INTO schema_version(version) VALUES (1);
                CREATE TABLE merge_ops (
                    id TEXT PRIMARY KEY,
                    repo_path TEXT NOT NULL,
                    trunk TEXT NOT NULL,
                    strategy TEXT NOT NULL,
                    started_at TEXT NOT NULL,
                    finished_at TEXT,
                    state TEXT NOT NULL,
                    last_error TEXT,
                    requested_cancel INTEGER NOT NULL DEFAULT 0
                );
                CREATE TABLE per_branch_ops (
                    merge_op_id TEXT NOT NULL,
                    seq INTEGER NOT NULL,
                    branch TEXT NOT NULL,
                    pr_number INTEGER,
                    state TEXT NOT NULL,
                    started_at TEXT,
                    finished_at TEXT,
                    last_error TEXT,
                    PRIMARY KEY(merge_op_id, seq)
                );
                CREATE TABLE audit_log (
                    rowid INTEGER PRIMARY KEY AUTOINCREMENT,
                    merge_op_id TEXT,
                    timestamp TEXT NOT NULL,
                    kind TEXT NOT NULL,
                    detail TEXT
                );
                INSERT INTO merge_ops
                    (id, repo_path, trunk, strategy, started_at, finished_at, state)
                VALUES
                    ('op1', '/repo/legacy', 'main', 'squash', '@1716595200', '@1716595210', 'done');
                INSERT INTO per_branch_ops
                    (merge_op_id, seq, branch, pr_number, state, started_at, finished_at)
                VALUES
                    ('op1', 1, 'feature/old', 7, 'done', '@1716595200', '@1716595210');
                "#,
            )
            .unwrap();
        }

        // Re-open via Journal: should migrate to v2.
        let j = Journal::open(&path).expect("migrate");

        // Verify version bumped.
        {
            let conn = Connection::open(&path).unwrap();
            let v: i32 = conn
                .query_row("SELECT version FROM schema_version", [], |r| r.get(0))
                .unwrap();
            assert_eq!(v, SCHEMA_VERSION);
        }

        // repo_id backfilled.
        let rows = j
            .list_merge_history(&id_for_path(Path::new("/repo/legacy")), 50, 0)
            .await
            .unwrap();
        assert_eq!(rows.len(), 1, "old op surfaces with backfilled repo_id");
        assert!(rows[0].finished_at.as_ref().unwrap().starts_with("2024-"));
        assert!(!rows[0].finished_at.as_ref().unwrap().starts_with("@"));

        // Best-effort cleanup.
        drop(j);
        let _ = std::fs::remove_file(&path);
    }
}
