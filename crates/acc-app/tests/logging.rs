use acc_app::{JobSpec, OrchestratorConfig, TaskOrchestrator, init_logging};
use acc_model::TaskKind;
use acc_store::ProjectStore;
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn tempdir() -> tempfile::TempDir {
    match tempfile::tempdir() {
        Ok(d) => d,
        Err(e) => panic!("tempdir: {e}"),
    }
}

#[test]
fn log_file_never_contains_cell_values_headers_paths_or_panic_message() {
    let dir = tempdir();
    let logs = dir.path().join("logs");
    let guard = match init_logging(&logs) {
        Ok(g) => g,
        Err(e) => panic!("init logging: {e}"),
    };
    let db = dir.path().join("project.db");
    let store = match ProjectStore::open(&db) {
        Ok(s) => s,
        Err(e) => panic!("open: {e}"),
    };
    let store = Arc::new(Mutex::new(store));
    let cfg = OrchestratorConfig::new(dir.path().join("tmp"));
    let orch = match TaskOrchestrator::new(store, cfg) {
        Ok(o) => o,
        Err(e) => panic!("orchestrator: {e}"),
    };
    let job = JobSpec::new(TaskKind::ImportBuild, |_ctx| {
        panic!("SECRET_CELL_VALUE_9f2 MARKER_HEADER_7a1 /home/secret/full/path.xlsx");
    });
    let id = match orch.submit(job) {
        Ok(id) => id,
        Err(e) => panic!("submit: {e}"),
    };
    let mut final_row = None;
    for _ in 0..400 {
        if let Ok(Some(row)) = orch.status(id)
            && row.state == "failed"
        {
            final_row = Some(row);
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let row = match final_row {
        Some(r) => r,
        None => panic!("task did not fail"),
    };
    assert!(row.error.as_deref().is_some_and(|e| e.contains("INT-9001")));
    drop(orch);
    drop(guard);

    let mut content = String::new();
    if let Ok(entries) = std::fs::read_dir(&logs) {
        for entry in entries.flatten() {
            if let Ok(text) = std::fs::read_to_string(entry.path()) {
                content.push_str(&text);
            }
        }
    }
    assert!(!content.is_empty(), "no log output captured");
    assert!(content.contains("INT-9001"), "panic code missing from logs");
    for marker in [
        "SECRET_CELL_VALUE_9f2",
        "MARKER_HEADER_7a1",
        "/home/secret/full/path.xlsx",
    ] {
        assert!(!content.contains(marker), "log leaked marker: {marker}");
    }
}
