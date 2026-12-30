use acc_store::{AuditEntry, ProjectStore, StoreError};
use serde_json::json;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};

fn tempdir() -> tempfile::TempDir {
    match tempfile::tempdir() {
        Ok(d) => d,
        Err(e) => panic!("tempdir: {e}"),
    }
}

#[test]
fn killed_writer_leaves_no_partial_data() {
    let dir = tempdir();
    let db = dir.path().join("project.db");
    {
        let mut store = match ProjectStore::open(&db) {
            Ok(s) => s,
            Err(e) => panic!("open: {e}"),
        };
        let payload = json!({"baseline": true});
        if let Err(e) = store.write(
            AuditEntry::new(
                "ProjectCreated",
                "2026-12-30T00:00:00Z",
                "user",
                "0.1.0",
                &payload,
            ),
            |tx| {
                tx.put_setting("baseline", "committed")?;
                Ok::<(), StoreError>(())
            },
        ) {
            panic!("baseline write: {e}");
        }
    }

    let exe = env!("CARGO_BIN_EXE_kill_writer");
    let mut child = match Command::new(exe).arg(&db).stdout(Stdio::piped()).spawn() {
        Ok(c) => c,
        Err(e) => panic!("spawn child: {e}"),
    };
    let stdout = match child.stdout.take() {
        Some(s) => s,
        None => panic!("child stdout missing"),
    };
    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    match reader.read_line(&mut line) {
        Ok(_) => {}
        Err(e) => panic!("read child output: {e}"),
    }
    assert!(
        line.contains("READY"),
        "child did not reach mid-write point: {line:?}"
    );
    // Child is still alive inside an uncommitted transaction: another
    // connection must not see its rows.
    {
        let other = match rusqlite::Connection::open(&db) {
            Ok(c) => c,
            Err(e) => panic!("observer open: {e}"),
        };
        let settings: i64 =
            match other.query_row("SELECT COUNT(*) FROM setting", [], |row| row.get(0)) {
                Ok(v) => v,
                Err(e) => panic!("observer count: {e}"),
            };
        let audits: i64 =
            match other.query_row("SELECT COUNT(*) FROM audit_event", [], |row| row.get(0)) {
                Ok(v) => v,
                Err(e) => panic!("observer audit count: {e}"),
            };
        let chunks: i64 =
            match other.query_row("SELECT COUNT(*) FROM column_chunk", [], |row| row.get(0)) {
                Ok(v) => v,
                Err(e) => panic!("observer chunk count: {e}"),
            };
        assert_eq!(settings, 1, "uncommitted settings leaked before kill");
        assert_eq!(audits, 1, "uncommitted audit leaked before kill");
        assert_eq!(chunks, 0, "uncommitted chunks leaked before kill");
    }
    if let Err(e) = child.kill() {
        panic!("kill child: {e}");
    }
    let _ = child.wait();

    let mut store = match ProjectStore::open(&db) {
        Ok(s) => s,
        Err(e) => panic!("reopen after kill: {e}"),
    };
    assert_eq!(
        store.setting("baseline").ok().flatten().as_deref(),
        Some("committed")
    );
    assert_eq!(store.setting_count().ok(), Some(1));
    assert_eq!(store.setting("kill-key-0").ok().flatten(), None);
    assert_eq!(store.verify_audit_chain().ok(), Some(1));
    assert_eq!(store.verify_chunks().ok(), Some(0));
    assert!(store.integrity_check().is_ok());
    let payload = json!({"afterRecovery": true});
    if let Err(e) = store.write(
        AuditEntry::new(
            "ImportCommitted",
            "2026-12-30T00:00:00Z",
            "user",
            "0.1.0",
            &payload,
        ),
        |tx| {
            tx.put_setting("after-recovery", "ok")?;
            Ok::<(), StoreError>(())
        },
    ) {
        panic!("write after recovery: {e}");
    }
    assert_eq!(
        store.setting("after-recovery").ok().flatten().as_deref(),
        Some("ok")
    );
}
