//! SQLite schema bundled into the binary so v1 has zero external
//! migration tooling. We do migrations by version-bumping
//! `SCHEMA_VERSION` and adding an `ALTER` line below. For v1 the
//! schema is small and stable; for v2+ this gets a proper migration
//! framework.

/// Read at runtime by the migration check that lands with v2 schema
/// changes. v1 ships with this baked in via CREATE TABLE.
#[allow(dead_code)]
pub const SCHEMA_VERSION: i32 = 1;

pub const CREATE_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS schema_version (
    version INTEGER NOT NULL
);
INSERT INTO schema_version(version)
    SELECT 1 WHERE NOT EXISTS(SELECT 1 FROM schema_version);

-- One row per merge_stack invocation.
CREATE TABLE IF NOT EXISTS merge_ops (
    id            TEXT PRIMARY KEY,
    repo_path     TEXT NOT NULL,
    trunk         TEXT NOT NULL,
    strategy      TEXT NOT NULL,
    started_at    TEXT NOT NULL,    -- ISO 8601
    finished_at   TEXT,             -- NULL until DONE/FAILED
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
