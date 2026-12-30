use acc_store::{LATEST_SCHEMA_VERSION, ProjectStore, StoreError};
use rusqlite::Connection;

fn tempdir() -> tempfile::TempDir {
    match tempfile::tempdir() {
        Ok(d) => d,
        Err(e) => panic!("tempdir: {e}"),
    }
}

#[test]
fn fresh_database_is_migrated_to_latest() {
    let dir = tempdir();
    let db = dir.path().join("project.db");
    let store = match ProjectStore::open(&db) {
        Ok(s) => s,
        Err(e) => panic!("open: {e}"),
    };
    assert_eq!(store.schema_version().ok(), Some(LATEST_SCHEMA_VERSION));
    assert!(store.integrity_check().is_ok());
}

#[test]
fn newer_schema_is_refused() {
    let dir = tempdir();
    let db = dir.path().join("project.db");
    {
        let conn = match Connection::open(&db) {
            Ok(c) => c,
            Err(e) => panic!("open raw: {e}"),
        };
        if let Err(e) = conn.execute_batch("PRAGMA user_version = 99;") {
            panic!("set version: {e}");
        }
    }
    match ProjectStore::open(&db) {
        Err(StoreError::NewerSchema { found, supported }) => {
            assert_eq!(found, 99);
            assert_eq!(supported, LATEST_SCHEMA_VERSION);
        }
        other => panic!("expected NewerSchema, got {other:?}"),
    }
}

#[test]
fn migration_backs_up_existing_database() {
    let dir = tempdir();
    let db = dir.path().join("project.db");
    {
        let conn = match Connection::open(&db) {
            Ok(c) => c,
            Err(e) => panic!("open raw: {e}"),
        };
        if let Err(e) = conn.execute_batch(
            "CREATE TABLE legacy_meta(key TEXT PRIMARY KEY, value TEXT); PRAGMA user_version = 0;",
        ) {
            panic!("setup v0: {e}");
        }
    }
    let store = match ProjectStore::open(&db) {
        Ok(s) => s,
        Err(e) => panic!("migrate: {e}"),
    };
    assert_eq!(store.schema_version().ok(), Some(LATEST_SCHEMA_VERSION));
    let backup = dir
        .path()
        .join("backups")
        .join("project-pre-migration-v0.db");
    assert!(backup.exists(), "backup missing: {}", backup.display());
}
