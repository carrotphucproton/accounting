use crate::StoreError;
use rusqlite::{Connection, params};
use std::path::Path;

pub const LATEST_SCHEMA_VERSION: u32 = 2;

pub fn current_version(conn: &Connection) -> Result<u32, StoreError> {
    let version: i32 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    u32::try_from(version).map_err(|_| StoreError::Encoding("negative user_version".into()))
}

pub fn open_and_migrate(path: &Path) -> Result<Connection, StoreError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let existed = path.exists() && std::fs::metadata(path).is_ok_and(|m| m.len() > 0);
    let mut conn = Connection::open(path)?;
    conn.execute_batch(
        "PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;",
    )?;

    let version = current_version(&conn)?;
    if version > LATEST_SCHEMA_VERSION {
        return Err(StoreError::NewerSchema {
            found: version,
            supported: LATEST_SCHEMA_VERSION,
        });
    }
    if version == LATEST_SCHEMA_VERSION {
        return Ok(conn);
    }

    if existed {
        backup_before_migration(&conn, path, version)?;
    }

    let tx = conn.transaction()?;
    if version < 1 {
        tx.execute_batch(V1)?;
    }
    if version < 2 {
        tx.execute_batch(V2)?;
    }
    tx.pragma_update(None, "user_version", LATEST_SCHEMA_VERSION)?;
    tx.commit()?;
    conn.execute_batch("PRAGMA foreign_keys=ON;")?;
    Ok(conn)
}

fn backup_before_migration(conn: &Connection, path: &Path, version: u32) -> Result<(), StoreError> {
    let dir = path
        .parent()
        .map_or_else(|| Path::new(".").to_path_buf(), |p| p.join("backups"));
    std::fs::create_dir_all(&dir)?;
    let backup = dir.join(format!("project-pre-migration-v{version}.db"));
    if backup.exists() {
        std::fs::remove_file(&backup)?;
    }
    let backup_str = backup
        .to_str()
        .ok_or_else(|| StoreError::Encoding("backup path is not UTF-8".into()))?;
    conn.execute("VACUUM INTO ?1", params![backup_str])?;
    Ok(())
}

const V1: &str = r#"
CREATE TABLE source_file(
  id TEXT PRIMARY KEY, sha256 BLOB NOT NULL, name TEXT, origin_path TEXT,
  size INTEGER, format TEXT, parser_version TEXT, status TEXT, parse_report TEXT
);
CREATE TABLE worksheet(
  id TEXT PRIMARY KEY, file_id TEXT REFERENCES source_file, name TEXT, idx INTEGER, hidden INTEGER
);
CREATE TABLE dataset(
  id TEXT PRIMARY KEY, sheet_id TEXT REFERENCES worksheet, region TEXT, spec TEXT,
  base_hash BLOB NOT NULL, row_count INTEGER, head_revision INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE data_column(
  id TEXT PRIMARY KEY, dataset_id TEXT REFERENCES dataset, source_col INTEGER, header TEXT, spec TEXT
);
CREATE TABLE column_chunk(
  column_id TEXT NOT NULL, chunk_no INTEGER NOT NULL, data BLOB NOT NULL, checksum BLOB NOT NULL,
  PRIMARY KEY(column_id, chunk_no)
);
CREATE TABLE row_record(
  dataset_id TEXT NOT NULL, row_id INTEGER NOT NULL, source_row INTEGER, row_class TEXT, reason TEXT,
  PRIMARY KEY(dataset_id, row_id)
);
CREATE TABLE patch_set(
  id TEXT PRIMARY KEY, dataset_id TEXT, revision INTEGER, kind TEXT, origin TEXT, reverts TEXT,
  UNIQUE(dataset_id, revision)
);
CREATE TABLE patch_op(
  patch_set_id TEXT REFERENCES patch_set, seq INTEGER, body TEXT, PRIMARY KEY(patch_set_id, seq)
);
CREATE TABLE quality_run(
  id TEXT PRIMARY KEY, dataset_id TEXT, revision INTEGER, ruleset_hash BLOB, status TEXT
);
CREATE TABLE finding(
  id TEXT PRIMARY KEY, run_id TEXT, rule_id TEXT, rule_version INTEGER, severity TEXT, body TEXT
);
CREATE TABLE suggestion(
  id TEXT PRIMARY KEY, run_id TEXT, status TEXT, origin TEXT, body TEXT, patch_set_id TEXT
);
CREATE TABLE recon_run(
  id TEXT PRIMARY KEY, config TEXT, config_hash BLOB, engine_version TEXT, status TEXT, result_hash BLOB
);
CREATE TABLE recon_input(
  run_id TEXT, side TEXT, dataset_id TEXT, revision INTEGER, PRIMARY KEY(run_id, side)
);
CREATE TABLE match_group(
  id TEXT PRIMARY KEY, run_id TEXT, outcome TEXT, kind TEXT, state TEXT, proof TEXT, diffs TEXT
);
CREATE TABLE match_member(
  run_id TEXT, side TEXT, row_id INTEGER, group_id TEXT, outcome TEXT NOT NULL, reason TEXT, flags TEXT,
  PRIMARY KEY(run_id, side, row_id)
);
CREATE TABLE candidate(
  run_id TEXT, a_row INTEGER, b_row INTEGER, score REAL, signals TEXT
);
CREATE TABLE review_decision(
  seq INTEGER PRIMARY KEY, run_id TEXT, body TEXT
);
CREATE TABLE ruleset(
  hash BLOB PRIMARY KEY, body TEXT NOT NULL
);
CREATE TABLE run_group(
  id TEXT PRIMARY KEY, reference_dataset TEXT, created_seq INTEGER
);
CREATE TABLE run_group_member(
  group_id TEXT REFERENCES run_group, run_id TEXT REFERENCES recon_run, PRIMARY KEY(group_id, run_id)
);
CREATE TABLE run_diagnostic(
  run_id TEXT, kind TEXT, body TEXT
);
CREATE TABLE rejection(
  a_ref TEXT, b_ref TEXT, a_match_hash BLOB, b_match_hash BLOB, decision_seq INTEGER
);
CREATE TABLE audit_event(
  seq INTEGER PRIMARY KEY, at TEXT NOT NULL, type TEXT NOT NULL, body TEXT NOT NULL,
  prev_hash BLOB NOT NULL, hash BLOB NOT NULL
);
CREATE TRIGGER audit_event_no_update BEFORE UPDATE ON audit_event
BEGIN
  SELECT RAISE(ABORT, 'audit_event is append-only');
END;
CREATE TRIGGER audit_event_no_delete BEFORE DELETE ON audit_event
BEGIN
  SELECT RAISE(ABORT, 'audit_event is append-only');
END;
CREATE TABLE task(
  id TEXT PRIMARY KEY, kind TEXT, state TEXT, error TEXT, metrics TEXT
);
CREATE TABLE setting(
  key TEXT PRIMARY KEY, value TEXT
);
"#;

const V2: &str = r#"
CREATE TABLE audit_head(
  singleton INTEGER PRIMARY KEY CHECK(singleton = 1),
  seq INTEGER NOT NULL,
  hash BLOB NOT NULL
);
INSERT INTO audit_head(singleton, seq, hash)
  SELECT 1, seq, hash FROM audit_event ORDER BY seq DESC LIMIT 1;
"#;
