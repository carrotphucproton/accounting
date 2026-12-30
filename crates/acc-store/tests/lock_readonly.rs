use acc_model::ColumnId;
use acc_store::{AuditEntry, ProjectStore, StoreError};
use rusqlite::Connection;
use serde_json::json;

fn tempdir() -> tempfile::TempDir {
    match tempfile::tempdir() {
        Ok(d) => d,
        Err(e) => panic!("tempdir: {e}"),
    }
}

#[test]
fn second_open_is_rejected_while_locked() {
    let dir = tempdir();
    let db = dir.path().join("project.db");
    let first = match ProjectStore::open(&db) {
        Ok(s) => s,
        Err(e) => panic!("first open: {e}"),
    };
    match ProjectStore::open(&db) {
        Err(StoreError::Locked) => {}
        other => panic!("expected Locked, got {other:?}"),
    }
    drop(first);
    assert!(ProjectStore::open(&db).is_ok());
}

#[test]
fn corrupt_chunk_opens_read_only_and_refuses_writes() {
    let dir = tempdir();
    let db = dir.path().join("project.db");
    {
        let mut store = match ProjectStore::open(&db) {
            Ok(s) => s,
            Err(e) => panic!("open: {e}"),
        };
        let audit_payload = json!({"test": "chunk"});
        if let Err(e) = store.write(
            AuditEntry::new(
                "ImportCommitted",
                "2026-12-30T00:00:00Z",
                "user",
                "0.1.0",
                &audit_payload,
            ),
            |tx| {
                tx.put_chunk(ColumnId::from_u128(5), 0, b"payload")?;
                Ok::<(), StoreError>(())
            },
        ) {
            panic!("write: {e}");
        }
    }
    {
        let raw = match Connection::open(&db) {
            Ok(c) => c,
            Err(e) => panic!("raw open: {e}"),
        };
        if let Err(e) = raw.execute("UPDATE column_chunk SET checksum = X'00'", []) {
            panic!("corrupt: {e}");
        }
    }
    let mut store = match ProjectStore::open(&db) {
        Ok(s) => s,
        Err(e) => panic!("reopen: {e}"),
    };
    assert!(store.is_read_only());
    assert!(
        store
            .read_only_reason()
            .is_some_and(|r| r.contains("chunk"))
    );
    assert!(matches!(
        store.verify_chunks(),
        Err(StoreError::ChunkCorrupt { .. })
    ));
    let audit_payload = json!({"test": "readonly"});
    let write = store.write(
        AuditEntry::new(
            "ImportCommitted",
            "2026-12-30T00:00:00Z",
            "user",
            "0.1.0",
            &audit_payload,
        ),
        |tx| {
            tx.put_setting("x", "y")?;
            Ok::<(), StoreError>(())
        },
    );
    assert!(matches!(write, Err(StoreError::ReadOnly)));
}
