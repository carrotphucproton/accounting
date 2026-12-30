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
fn chunk_round_trip_and_corruption_detection() {
    let dir = tempdir();
    let db = dir.path().join("project.db");
    let mut store = match ProjectStore::open(&db) {
        Ok(s) => s,
        Err(e) => panic!("open: {e}"),
    };
    let column = ColumnId::from_u128(11);
    let payload: Vec<u8> = (0..=255u8).cycle().take(100_000).collect();
    let audit_payload = json!({"column": column.0.to_string()});
    if let Err(e) = store.write(
        AuditEntry::new(
            "ImportCommitted",
            "2026-12-30T00:00:00Z",
            "user",
            "0.1.0",
            &audit_payload,
        ),
        |tx| {
            tx.put_chunk(column, 0, &payload)?;
            tx.put_chunk(column, 1, b"correct-chunk")?;
            Ok::<(), StoreError>(())
        },
    ) {
        panic!("write chunks: {e}");
    }
    let read = match store.read_chunk(column, 0) {
        Ok(v) => v,
        Err(e) => panic!("read chunk: {e}"),
    };
    assert_eq!(read, payload);
    assert_eq!(store.verify_chunks().ok(), Some(2));

    {
        let raw = match Connection::open(&db) {
            Ok(c) => c,
            Err(e) => panic!("raw open: {e}"),
        };
        if let Err(e) = raw.execute(
            "UPDATE column_chunk SET data = X'00' WHERE column_id = ?1 AND chunk_no = 0",
            [column.0.to_string()],
        ) {
            panic!("corrupt data: {e}");
        }
    }
    match store.read_chunk(column, 0) {
        Err(StoreError::ChunkCorrupt { .. }) => {}
        other => panic!("expected ChunkCorrupt, got {other:?}"),
    }
    match store.verify_chunks() {
        Err(StoreError::ChunkCorrupt { .. }) => {}
        other => panic!("expected ChunkCorrupt, got {other:?}"),
    }

    {
        let raw = match Connection::open(&db) {
            Ok(c) => c,
            Err(e) => panic!("raw open: {e}"),
        };
        if let Err(e) = raw.execute(
            "UPDATE column_chunk SET checksum = X'00' WHERE column_id = ?1 AND chunk_no = 1",
            [column.0.to_string()],
        ) {
            panic!("corrupt checksum: {e}");
        }
    }
    match store.read_chunk(column, 1) {
        Err(StoreError::ChunkCorrupt { .. }) => {}
        other => panic!("expected ChunkCorrupt, got {other:?}"),
    }
}
