//! Redacted structured logging. Events carry only ids, counts, stages and
//! error codes; never cell values, headers or full paths.

use acc_model::TaskId;
use std::path::Path;
use tracing_appender::non_blocking::WorkerGuard;

#[derive(Debug)]
pub struct LogGuard {
    _worker: WorkerGuard,
}

pub fn init_logging(log_dir: &Path) -> std::io::Result<LogGuard> {
    std::fs::create_dir_all(log_dir)?;
    let appender = tracing_appender::rolling::daily(log_dir, "app.log");
    let (non_blocking, guard) = tracing_appender::non_blocking(appender);
    let subscriber = tracing_subscriber::fmt()
        .json()
        .with_writer(non_blocking)
        .with_ansi(false)
        .with_target(false)
        .finish();
    tracing::subscriber::set_global_default(subscriber)
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    Ok(LogGuard { _worker: guard })
}

pub(crate) fn task_started(task_id: TaskId, kind: &str) {
    tracing::info!(task_id = %task_id.0, kind, "task started");
}

pub(crate) fn task_progress(task_id: TaskId, stage: &str, processed: u64, total: Option<u64>) {
    tracing::info!(task_id = %task_id.0, stage, processed, total, "task progress");
}

pub(crate) fn task_finished(task_id: TaskId, state: &str, error_code: Option<&str>) {
    tracing::info!(task_id = %task_id.0, state, error_code, "task finished");
}

pub(crate) fn task_panicked(task_id: TaskId, kind: &str) {
    tracing::error!(task_id = %task_id.0, kind, code = "INT-9001", "task panicked");
}
