use acc_store::{AuditEntry, ProjectStore, StoreError};
use rusqlite::Connection;
use serde_json::json;

fn tempdir() -> tempfile::TempDir {
    match tempfile::tempdir() {
        Ok(d) => d,
        Err(e) => panic!("tempdir: {e}"),
    }
}

fn append_three(store: &mut ProjectStore) {
    for i in 1..=3u32 {
        let payload = json!({"n": i});
        let result = store.write(
            AuditEntry::new(
                "ImportCommitted",
                "2026-12-30T00:00:00Z",
                "user",
                "0.1.0",
                &payload,
            ),
            |tx| {
                tx.put_setting(&format!("k{i}"), "v")?;
                Ok::<(), StoreError>(())
            },
        );
        if let Err(e) = result {
            panic!("write: {e}");
        }
    }
}

#[test]
fn audit_chain_verifies_and_is_append_only() {
    let dir = tempdir();
    let db = dir.path().join("project.db");
    let mut store = match ProjectStore::open(&db) {
        Ok(s) => s,
        Err(e) => panic!("open: {e}"),
    };
    append_three(&mut store);
    assert_eq!(store.verify_audit_chain().ok(), Some(3));

    let raw = match Connection::open(&db) {
        Ok(c) => c,
        Err(e) => panic!("raw open: {e}"),
    };
    let update = raw.execute("UPDATE audit_event SET body = '{}' WHERE seq = 1", []);
    assert!(update.is_err(), "trigger must block audit UPDATE");
    let delete = raw.execute("DELETE FROM audit_event WHERE seq = 1", []);
    assert!(delete.is_err(), "trigger must block audit DELETE");
}

#[test]
fn edited_audit_event_is_detected() {
    let dir = tempdir();
    let db = dir.path().join("project.db");
    let mut store = match ProjectStore::open(&db) {
        Ok(s) => s,
        Err(e) => panic!("open: {e}"),
    };
    append_three(&mut store);
    drop(store);

    let raw = match Connection::open(&db) {
        Ok(c) => c,
        Err(e) => panic!("raw open: {e}"),
    };
    if let Err(e) = raw.execute_batch(
        "DROP TRIGGER audit_event_no_update;
         UPDATE audit_event SET body = '{\"tampered\":true}' WHERE seq = 2;",
    ) {
        panic!("tamper setup: {e}");
    }
    drop(raw);

    let store = match ProjectStore::open(&db) {
        Ok(s) => s,
        Err(e) => panic!("reopen: {e}"),
    };
    match store.verify_audit_chain() {
        Err(StoreError::TamperDetected(_)) => {}
        other => panic!("expected TamperDetected, got {other:?}"),
    }
}

#[test]
fn deleted_audit_event_is_detected() {
    let dir = tempdir();
    let db = dir.path().join("project.db");
    let mut store = match ProjectStore::open(&db) {
        Ok(s) => s,
        Err(e) => panic!("open: {e}"),
    };
    append_three(&mut store);
    drop(store);

    let raw = match Connection::open(&db) {
        Ok(c) => c,
        Err(e) => panic!("raw open: {e}"),
    };
    if let Err(e) = raw.execute_batch(
        "DROP TRIGGER audit_event_no_delete;
         DELETE FROM audit_event WHERE seq = 2;",
    ) {
        panic!("tamper setup: {e}");
    }
    drop(raw);

    let store = match ProjectStore::open(&db) {
        Ok(s) => s,
        Err(e) => panic!("reopen: {e}"),
    };
    match store.verify_audit_chain() {
        Err(StoreError::TamperDetected(_)) => {}
        other => panic!("expected TamperDetected, got {other:?}"),
    }
}

#[test]
fn failed_transaction_rolls_back_data_and_audit_together() {
    let dir = tempdir();
    let db = dir.path().join("project.db");
    let mut store = match ProjectStore::open(&db) {
        Ok(s) => s,
        Err(e) => panic!("open: {e}"),
    };
    let payload = json!({"partial": true});
    let result = store.write(
        AuditEntry::new(
            "ImportCommitted",
            "2026-12-30T00:00:00Z",
            "user",
            "0.1.0",
            &payload,
        ),
        |tx| {
            tx.put_setting("partial", "yes")?;
            Err::<(), StoreError>(StoreError::Encoding("forced failure".into()))
        },
    );
    assert!(result.is_err());
    assert!(store.setting("partial").ok().flatten().is_none());
    assert_eq!(store.verify_audit_chain().ok(), Some(0));
}
#[test]
fn deleted_last_audit_event_is_detected_by_head() {
    let dir = tempdir();
    let db = dir.path().join("project.db");
    let mut store = match ProjectStore::open(&db) {
        Ok(s) => s,
        Err(e) => panic!("open: {e}"),
    };
    append_three(&mut store);
    drop(store);

    let raw = match Connection::open(&db) {
        Ok(c) => c,
        Err(e) => panic!("raw open: {e}"),
    };
    if let Err(e) = raw.execute_batch(
        "DROP TRIGGER audit_event_no_delete;
         DELETE FROM audit_event WHERE seq = 3;",
    ) {
        panic!("tamper setup: {e}");
    }
    drop(raw);

    let store = match ProjectStore::open(&db) {
        Ok(s) => s,
        Err(e) => panic!("reopen: {e}"),
    };
    assert!(store.is_read_only());
    match store.verify_audit_chain() {
        Err(StoreError::TamperDetected(msg)) => {
            assert!(msg.contains("head"), "unexpected reason: {msg}")
        }
        other => panic!("expected TamperDetected, got {other:?}"),
    }
}
