use acc_model::Sha256;
use acc_store::{AuditEntry, ProjectStore, StoreError, restore_project};
use serde_json::json;

fn tempdir() -> tempfile::TempDir {
    match tempfile::tempdir() {
        Ok(d) => d,
        Err(e) => panic!("tempdir: {e}"),
    }
}

#[test]
fn backup_restores_database_and_sources_verified() {
    let dir = tempdir();
    let db = dir.path().join("project.db");
    let mut store = match ProjectStore::open(&db) {
        Ok(s) => s,
        Err(e) => panic!("open: {e}"),
    };
    let payload = json!({"test": "backup"});
    if let Err(e) = store.write(
        AuditEntry::new(
            "BackupCreated",
            "2026-12-31T00:00:00Z",
            "user",
            "0.1.0",
            &payload,
        ),
        |tx| tx.put_setting("backup-key", "backup-value"),
    ) {
        panic!("write: {e}");
    }
    let source_bytes = b"source-content";
    let source_hash = Sha256::digest(source_bytes);
    let sources_dir = dir.path().join("sources");
    std::fs::create_dir_all(&sources_dir).unwrap_or_else(|e| panic!("sources dir: {e}"));
    std::fs::write(sources_dir.join(source_hash.to_string()), source_bytes)
        .unwrap_or_else(|e| panic!("source write: {e}"));

    let archive = dir.path().join("backup.zip");
    let manifest = match store.backup_to(&archive, "2026-12-31T00:01:00Z", "user", "0.1.0") {
        Ok(m) => m,
        Err(e) => panic!("backup: {e}"),
    };
    assert_eq!(manifest.sources, 1);
    assert!(archive.is_file());

    let restored_dir = dir.path().join("restored");
    if let Err(e) = restore_project(&archive, &restored_dir) {
        panic!("restore: {e}");
    }
    let restored = match ProjectStore::open(restored_dir.join("project.db")) {
        Ok(s) => s,
        Err(e) => panic!("open restored: {e}"),
    };
    assert!(!restored.is_read_only());
    assert_eq!(
        restored.setting("backup-key").ok().flatten().as_deref(),
        Some("backup-value")
    );
    assert_eq!(
        std::fs::read(restored_dir.join("sources").join(source_hash.to_string()))
            .unwrap_or_else(|e| panic!("read restored source: {e}")),
        source_bytes
    );
    assert_eq!(restored.verify_audit_chain().ok(), Some(1));
    assert_eq!(store.verify_audit_chain().ok(), Some(2));

    let bad_archive = dir.path().join("bad.zip");
    std::fs::copy(&archive, &bad_archive).unwrap_or_else(|e| panic!("copy: {e}"));
    let err = restore_project(&archive, &restored_dir).err();
    let err = err.unwrap_or_else(|| panic!("expected existing destination error"));
    assert!(matches!(err, StoreError::Encoding(_)));
}
