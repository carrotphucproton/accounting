use acc_model::ColumnId;
use acc_model::TaskId;
use acc_store::{AuditEntry, ProjectStore, StoreError, TaskRow};
use serde_json::json;

fn tempdir() -> tempfile::TempDir {
    match tempfile::tempdir() {
        Ok(d) => d,
        Err(e) => panic!("tempdir: {e}"),
    }
}

#[test]
fn audited_write_records_setting_and_chunk_with_event() {
    let dir = tempdir();
    let db = dir.path().join("project.db");
    let mut store = match ProjectStore::open(&db) {
        Ok(s) => s,
        Err(e) => panic!("open: {e}"),
    };
    let payload = json!({"test": "write_api"});
    let result = store.write(
        AuditEntry::new(
            "ImportCommitted",
            "2026-12-30T00:00:00Z",
            "user",
            "0.1.0",
            &payload,
        ),
        |tx| {
            tx.put_setting("setting-key", "value")?;
            tx.put_chunk(ColumnId::from_u128(21), 0, b"chunk")?;
            Ok::<(), StoreError>(())
        },
    );
    if let Err(e) = result {
        panic!("write: {e}");
    }
    assert_eq!(
        store.setting("setting-key").ok().flatten().as_deref(),
        Some("value")
    );
    assert_eq!(
        store.read_chunk(ColumnId::from_u128(21), 0).ok(),
        Some(b"chunk".to_vec())
    );
    assert_eq!(store.verify_audit_chain().ok(), Some(1));
}

#[test]
fn task_state_write_is_explicit_operational_exemption() {
    let dir = tempdir();
    let db = dir.path().join("project.db");
    let mut store = match ProjectStore::open(&db) {
        Ok(s) => s,
        Err(e) => panic!("open: {e}"),
    };
    if let Err(e) = store.upsert_task(&TaskRow {
        id: TaskId::from_u128(7),
        kind: "export".into(),
        state: "queued".into(),
        error: None,
        metrics: None,
    }) {
        panic!("upsert_task: {e}");
    }
    assert_eq!(store.verify_audit_chain().ok(), Some(0));
    assert!(store.task(TaskId::from_u128(7)).ok().flatten().is_some());
}
