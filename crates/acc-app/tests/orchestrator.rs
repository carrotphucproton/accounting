use acc_app::{CancelOutcome, JobError, JobSpec, OrchestratorConfig, TaskOrchestrator};
use acc_model::{TaskId, TaskKind};
use acc_store::{AuditEntry, ProjectStore, StoreError};
use serde_json::json;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn tempdir() -> tempfile::TempDir {
    match tempfile::tempdir() {
        Ok(d) => d,
        Err(e) => panic!("tempdir: {e}"),
    }
}

fn setup(capacity: usize) -> (tempfile::TempDir, TaskOrchestrator) {
    let dir = tempdir();
    let db = dir.path().join("project.db");
    let store = match ProjectStore::open(&db) {
        Ok(s) => s,
        Err(e) => panic!("open: {e}"),
    };
    let store = Arc::new(Mutex::new(store));
    let mut cfg = OrchestratorConfig::new(dir.path().join("tmp"));
    cfg.queue_capacity = capacity;
    cfg.rayon_threads = 1;
    let orch = match TaskOrchestrator::new(store, cfg) {
        Ok(o) => o,
        Err(e) => panic!("orchestrator: {e}"),
    };
    (dir, orch)
}

fn wait_state(orch: &TaskOrchestrator, id: TaskId, target: &str) -> acc_store::TaskRow {
    for _ in 0..400 {
        if let Ok(Some(row)) = orch.status(id)
            && row.state == target
        {
            return row;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("timeout waiting for state {target}");
}

#[test]
fn cancel_midway_commits_nothing() {
    let (_dir, orch) = setup(2);
    let (started_tx, started_rx) = mpsc::channel();
    let job = JobSpec::new(TaskKind::ImportBuild, move |ctx| {
        let _ = std::fs::write(ctx.tmp_dir().join("staged.bin"), b"partial");
        let _ = started_tx.send(());
        loop {
            match ctx.checkpoint() {
                Ok(()) => std::thread::sleep(Duration::from_millis(5)),
                Err(e) => return Err(e),
            }
        }
    });
    let id = match orch.submit(job) {
        Ok(id) => id,
        Err(e) => panic!("submit: {e}"),
    };
    match started_rx.recv_timeout(Duration::from_secs(2)) {
        Ok(()) => {}
        Err(e) => panic!("job did not start: {e}"),
    }
    match orch.cancel(id) {
        Ok(CancelOutcome::Cancelled) => {}
        other => panic!("expected Cancelled, got {other:?}"),
    }
    wait_state(&orch, id, "cancelled");
    assert!(!_dir.path().join("tmp").join(id.0.to_string()).exists());
}

#[test]
fn cancel_after_commit_begins_is_too_late() {
    let (_dir, orch) = setup(2);
    let (inside_tx, inside_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let job = JobSpec::new(TaskKind::ImportBuild, move |ctx| {
        ctx.commit(|store| {
            let _ = inside_tx.send(());
            let _ = release_rx.recv();
            let payload = json!({"test": "commit"});
            store.write(
                AuditEntry::new(
                    "ImportCommitted",
                    "2026-12-30T00:00:00Z",
                    "user",
                    "0.1.0",
                    &payload,
                ),
                |tx| {
                    tx.put_setting("committed", "yes")?;
                    Ok::<(), StoreError>(())
                },
            )
        })?;
        Ok(())
    });
    let id = match orch.submit(job) {
        Ok(id) => id,
        Err(e) => panic!("submit: {e}"),
    };
    match inside_rx.recv_timeout(Duration::from_secs(2)) {
        Ok(()) => {}
        Err(e) => panic!("commit did not start: {e}"),
    }
    match orch.cancel(id) {
        Ok(CancelOutcome::TooLate) => {}
        other => panic!("expected TooLate, got {other:?}"),
    }
    let _ = release_tx.send(());
    wait_state(&orch, id, "succeeded");
}

#[test]
fn panic_becomes_failed_int_9001_and_next_job_runs() {
    let (_dir, orch) = setup(2);
    let panic_job = JobSpec::new(TaskKind::QualityRun, move |_ctx| {
        panic!("boom");
    });
    let id = match orch.submit(panic_job) {
        Ok(id) => id,
        Err(e) => panic!("submit: {e}"),
    };
    let row = wait_state(&orch, id, "failed");
    assert!(row.error.as_deref().is_some_and(|e| e.contains("INT-9001")));

    let (done_tx, done_rx) = mpsc::channel();
    let next_job = JobSpec::new(TaskKind::Export, move |ctx| {
        ctx.commit(|store| {
            let payload = json!({"test": "next"});
            store.write(
                AuditEntry::new(
                    "ImportCommitted",
                    "2026-12-30T00:00:00Z",
                    "user",
                    "0.1.0",
                    &payload,
                ),
                |tx| {
                    tx.put_setting("next_job", "ran")?;
                    Ok::<(), StoreError>(())
                },
            )
        })?;
        let _ = done_tx.send(());
        Ok(())
    });
    let next_id = match orch.submit(next_job) {
        Ok(id) => id,
        Err(e) => panic!("submit next: {e}"),
    };
    match done_rx.recv_timeout(Duration::from_secs(2)) {
        Ok(()) => {}
        Err(e) => panic!("next job did not run: {e}"),
    }
    wait_state(&orch, next_id, "succeeded");
}

#[test]
fn queue_full_returns_res_6002() {
    let (_dir, orch) = setup(1);
    let (started_tx, started_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let blocking = JobSpec::new(TaskKind::ImportBuild, move |_ctx| {
        let _ = started_tx.send(());
        let _ = release_rx.recv();
        Ok(())
    });
    let id1 = match orch.submit(blocking) {
        Ok(id) => id,
        Err(e) => panic!("submit 1: {e}"),
    };
    match started_rx.recv_timeout(Duration::from_secs(2)) {
        Ok(()) => {}
        Err(e) => panic!("first job did not start: {e}"),
    }
    let queued = JobSpec::new(TaskKind::Export, |_ctx| Ok(()));
    let queued_id = match orch.submit(queued) {
        Ok(id) => Some(id),
        Err(e) => panic!("second submit should fit in queue: {e}"),
    };
    let third = JobSpec::new(TaskKind::Export, |_ctx| Ok(()));
    match orch.submit(third) {
        Err(e) => assert_eq!(e.code().as_str(), "RES-6002"),
        Ok(_) => panic!("third submit should have failed with RES-6002"),
    }
    let _ = release_tx.send(());
    wait_state(&orch, id1, "succeeded");
    if let Some(id) = queued_id {
        wait_state(&orch, id, "succeeded");
    }
}

#[test]
fn only_one_heavy_job_runs_at_a_time() {
    let (_dir, orch) = setup(4);
    let active = Arc::new(AtomicUsize::new(0));
    let max_seen = Arc::new(AtomicUsize::new(0));
    let mut ids = Vec::new();
    for _ in 0..3 {
        let active = Arc::clone(&active);
        let max_seen = Arc::clone(&max_seen);
        let job = JobSpec::new(TaskKind::QualityRun, move |_ctx| {
            let now = active.fetch_add(1, Ordering::SeqCst) + 1;
            max_seen.fetch_max(now, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(30));
            active.fetch_sub(1, Ordering::SeqCst);
            Ok(())
        });
        match orch.submit(job) {
            Ok(id) => ids.push(id),
            Err(e) => panic!("submit: {e}"),
        }
    }
    for id in ids {
        wait_state(&orch, id, "succeeded");
    }
    assert_eq!(max_seen.load(Ordering::SeqCst), 1);
}

#[test]
fn restart_marks_running_interrupted_and_cleans_tmp() {
    let dir = tempdir();
    let db = dir.path().join("project.db");
    let tmp_root: PathBuf = dir.path().join("tmp");
    {
        let mut store = match ProjectStore::open(&db) {
            Ok(s) => s,
            Err(e) => panic!("open: {e}"),
        };
        let id = TaskId::from_u128(42);
        if let Err(e) = store.upsert_task(&acc_store::TaskRow {
            id,
            kind: "import_build".into(),
            state: "running".into(),
            error: None,
            metrics: None,
        }) {
            panic!("seed task: {e}");
        }
        if let Err(e) = std::fs::create_dir_all(tmp_root.join(id.0.to_string())) {
            panic!("tmp dir: {e}");
        }
        if let Err(e) = std::fs::write(tmp_root.join(id.0.to_string()).join("junk"), b"x") {
            panic!("tmp file: {e}");
        }
    }
    let store = match ProjectStore::open(&db) {
        Ok(s) => Arc::new(Mutex::new(s)),
        Err(e) => panic!("reopen: {e}"),
    };
    let cfg = OrchestratorConfig::new(&tmp_root);
    let orch = match TaskOrchestrator::new(store, cfg) {
        Ok(o) => o,
        Err(e) => panic!("orchestrator: {e}"),
    };
    let row = match orch.status(TaskId::from_u128(42)) {
        Ok(Some(r)) => r,
        other => panic!("status: {other:?}"),
    };
    assert_eq!(row.state, "failed");
    assert_eq!(row.error.as_deref(), Some("Interrupted"));
    assert!(tmp_root.exists());
    let remaining: Vec<_> = match std::fs::read_dir(&tmp_root) {
        Ok(rd) => rd.filter_map(Result::ok).collect(),
        Err(e) => panic!("read tmp: {e}"),
    };
    assert!(remaining.is_empty());
}

#[test]
fn job_error_failure_sets_task_failed() {
    let (_dir, orch) = setup(2);
    let job = JobSpec::new(TaskKind::Export, |_ctx| {
        Err(JobError::Failure {
            code: "EXP-7001",
            message_key: "error.export.destination",
        })
    });
    let id = match orch.submit(job) {
        Ok(id) => id,
        Err(e) => panic!("submit: {e}"),
    };
    let row = wait_state(&orch, id, "failed");
    assert_eq!(row.error.as_deref(), Some("EXP-7001"));
}
