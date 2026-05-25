//! SQLite schema bundled into the binary so v1 has zero external
//! migration tooling. Each schema bump adds a new branch in
//! `Journal::open` (see `store.rs`) and bumps `SCHEMA_VERSION`. v1 only
//! needed CREATE TABLE; v2 introduces a real migration step (adding
//! `repo_id` to `merge_ops` and rewriting timestamps to RFC 3339).
//!
//! Schema setup runs in three steps so a v1 database can migrate
//! cleanly:
//!   1. `CREATE_TABLES_SQL` — base tables and the schema_version row.
//!      Safe on a v1 DB because every CREATE is IF NOT EXISTS and
//!      references no v2-only columns.
//!   2. The per-version migration (`MIGRATE_V1_TO_V2_SQL` + backfill in
//!      Rust). Adds `merge_ops.repo_id` on v1 DBs.
//!   3. `CREATE_INDEXES_SQL` — indexes that depend on v2 columns. Only
//!      safe to run after step 2 has guaranteed those columns exist.

/// Latest version. The migration runner in `store.rs` walks from
/// whatever it finds on disk up to this number.
pub const SCHEMA_VERSION: i32 = 2;

/// Step 1: tables + schema_version seed. Idempotent — running on a v1
/// DB is a no-op for the tables (existing rows untouched), and inserts
/// no new schema_version row because one is already present.
pub const CREATE_TABLES_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS schema_version (
    version INTEGER NOT NULL
);
INSERT INTO schema_version(version)
    SELECT 2 WHERE NOT EXISTS(SELECT 1 FROM schema_version);

-- One row per merge_stack invocation. Fresh installs get repo_id
-- directly; v1 DBs grow it via the ALTER in MIGRATE_V1_TO_V2_SQL.
CREATE TABLE IF NOT EXISTS merge_ops (
    id            TEXT PRIMARY KEY,
    repo_path     TEXT NOT NULL,
    repo_id       TEXT,
    trunk         TEXT NOT NULL,
    strategy      TEXT NOT NULL,
    started_at    TEXT NOT NULL,    -- RFC 3339
    finished_at   TEXT,             -- RFC 3339; NULL until DONE/FAILED
    state         TEXT NOT NULL,    -- 'planned'|'running'|'done'|'failed'|'cancelled'
    last_error    TEXT,
    requested_cancel INTEGER NOT NULL DEFAULT 0
);

-- One row per PR-level FSM step.
CREATE TABLE IF NOT EXISTS per_branch_ops (
    merge_op_id TEXT NOT NULL REFERENCES merge_ops(id),
    seq         INTEGER NOT NULL,
    branch      TEXT NOT NULL,
    pr_number   INTEGER,
    state       TEXT NOT NULL,    -- one of FSM state names
    started_at  TEXT,
    finished_at TEXT,
    last_error  TEXT,
    PRIMARY KEY(merge_op_id, seq)
);

-- Append-only audit. Replays answer 'what did the daemon do?' under
-- incident review.
CREATE TABLE IF NOT EXISTS audit_log (
    rowid       INTEGER PRIMARY KEY AUTOINCREMENT,
    merge_op_id TEXT,
    timestamp   TEXT NOT NULL,
    kind        TEXT NOT NULL,
    detail      TEXT
);
"#;

/// Step 2: idempotent v1 → v2 migration. Adds the missing column on
/// pre-v2 DBs. ALTER TABLE ADD COLUMN is permanent — running on a
/// fresh v2 DB would error ("duplicate column"), so the caller only
/// invokes this when the on-disk version is 1.
pub const MIGRATE_V1_TO_V2_SQL: &str = r#"
ALTER TABLE merge_ops ADD COLUMN repo_id TEXT;
"#;

/// Step 3: indexes that may reference v2-only columns. Runs after both
/// CREATE_TABLES_SQL and any pending migration, so `repo_id` is
/// guaranteed to exist regardless of how the DB got here.
pub const CREATE_INDEXES_SQL: &str = r#"
-- Lookup by repo_id is the History view's hot path.
CREATE INDEX IF NOT EXISTS idx_merge_ops_repo_finished
    ON merge_ops(repo_id, finished_at DESC);
"#;
