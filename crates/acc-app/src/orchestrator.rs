use crate::logging;
use acc_model::{AppError, TaskId, TaskKind};
use acc_store::{ProjectStore, StoreError, TaskRow};
use crossbeam_channel::{Receiver, Sender, TrySendError, bounded};
use rayon::ThreadPool;
use rayon::ThreadPoolBuilder;
use std::collections::HashMap;
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const QUEUED: u8 = 0;
const RUNNING: u8 = 1;
const COMMITTING: u8 = 2;
const DONE: u8 = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CancelOutcome {
    Cancelled,
    TooLate,
}

#[derive(Debug)]
pub enum JobError {
    Cancelled,
    Failure {
        code: &'static str,
        message_key: &'static str,
    },
    Store(StoreError),
}

impl From<StoreError> for JobError {
    fn from(value: StoreError) -> Self {
        Self::Store(value)
    }
}

pub type JobFn = Box<dyn FnOnce(&mut JobContext) -> Result<(), JobError> + Send + 'static>;

pub struct JobSpec {
    pub kind: TaskKind,
    run: JobFn,
}

impl JobSpec {
    pub fn new(
        kind: TaskKind,
        run: impl FnOnce(&mut JobContext) -> Result<(), JobError> + Send + 'static,
    ) -> Self {
        Self {
            kind,
            run: Box::new(run),
        }
    }
}

struct TaskControl {
    state: AtomicU8,
    cancel: AtomicBool,
}

impl TaskControl {
    fn new() -> Self {
        Self {
            state: AtomicU8::new(QUEUED),
            cancel: AtomicBool::new(false),
        }
    }

    fn cancel(&self) -> CancelOutcome {
        if self.state.load(Ordering::SeqCst) >= COMMITTING {
            return CancelOutcome::TooLate;
        }
        self.cancel.store(true, Ordering::SeqCst);
        if self.state.load(Ordering::SeqCst) >= COMMITTING {
            CancelOutcome::TooLate
        } else {
            CancelOutcome::Cancelled
        }
    }

    fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    fn begin_commit(&self) -> Result<(), JobError> {
        if self.is_cancelled() {
            return Err(JobError::Cancelled);
        }
        match self
            .state
            .compare_exchange(RUNNING, COMMITTING, Ordering::SeqCst, Ordering::SeqCst)
        {
            Ok(_) => Ok(()),
            Err(_) if self.is_cancelled() => Err(JobError::Cancelled),
            Err(_) => Err(JobError::Failure {
                code: "INT-9002",
                message_key: "error.task.bad_commit_state",
            }),
        }
    }
}

pub struct CommitGuard;

pub struct JobContext {
    task_id: TaskId,
    kind: TaskKind,
    control: Arc<TaskControl>,
    tmp_dir: PathBuf,
    store: Arc<Mutex<ProjectStore>>,
    pool: Arc<ThreadPool>,
    progress_gate: Mutex<Option<Instant>>,
}

impl JobContext {
    #[must_use]
    pub fn task_id(&self) -> TaskId {
        self.task_id
    }

    #[must_use]
    pub fn task_kind(&self) -> TaskKind {
        self.kind
    }

    #[must_use]
    pub fn tmp_dir(&self) -> &Path {
        &self.tmp_dir
    }

    #[must_use]
    pub fn pool(&self) -> &ThreadPool {
        &self.pool
    }

    /// Cooperative cancellation check; call between stages and every 4,096 rows.
    pub fn checkpoint(&self) -> Result<(), JobError> {
        if self.control.is_cancelled() {
            Err(JobError::Cancelled)
        } else {
            Ok(())
        }
    }

    /// Mark that the final commit has begun. After this point cancel returns TooLate.
    pub fn begin_commit(&self) -> Result<CommitGuard, JobError> {
        self.control.begin_commit()?;
        Ok(CommitGuard)
    }

    /// Run the final commit inside the orchestrator's store. Cancellation after
    /// this point is refused; the commit itself uses a single store transaction.
    pub fn commit<T>(
        &self,
        f: impl FnOnce(&mut ProjectStore) -> Result<T, StoreError>,
    ) -> Result<T, JobError> {
        let _guard = self.begin_commit()?;
        let mut store = self.store.lock().map_err(|_| JobError::Failure {
            code: "INT-9000",
            message_key: "error.store.lock_poisoned",
        })?;
        f(&mut store).map_err(JobError::Store)
    }

    /// Progress events are throttled to at most 10 per second.
    pub fn report_progress(&self, stage: &str, processed: u64, total: Option<u64>) {
        let now = Instant::now();
        let allowed = match self.progress_gate.lock() {
            Ok(mut gate) => match *gate {
                Some(last) if now.duration_since(last) < Duration::from_millis(100) => false,
                _ => {
                    *gate = Some(now);
                    true
                }
            },
            Err(_) => false,
        };
        if allowed {
            logging::task_progress(self.task_id, stage, processed, total);
        }
    }
}

pub struct OrchestratorConfig {
    pub queue_capacity: usize,
    pub tmp_root: PathBuf,
    pub rayon_threads: usize,
}

impl OrchestratorConfig {
    #[must_use]
    pub fn new(tmp_root: impl Into<PathBuf>) -> Self {
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
        Self {
            queue_capacity: 8,
            tmp_root: tmp_root.into(),
            rayon_threads: cores.saturating_sub(1).max(1),
        }
    }
}

struct QueuedJob {
    id: TaskId,
    kind: TaskKind,
    control: Arc<TaskControl>,
    run: JobFn,
}

pub struct TaskOrchestrator {
    sender: Option<Sender<QueuedJob>>,
    controls: Mutex<HashMap<TaskId, Arc<TaskControl>>>,
    store: Arc<Mutex<ProjectStore>>,
    worker: Mutex<Option<JoinHandle<()>>>,
    _pool: Arc<ThreadPool>,
}

fn kind_str(kind: TaskKind) -> &'static str {
    match kind {
        TaskKind::ImportParse => "import_parse",
        TaskKind::ImportBuild => "import_build",
        TaskKind::QualityRun => "quality_run",
        TaskKind::ReconRun => "recon_run",
        TaskKind::Export => "export",
    }
}

fn persist(store: &Arc<Mutex<ProjectStore>>, row: &TaskRow) {
    if let Ok(mut guard) = store.lock() {
        let _ = guard.upsert_task(row);
    }
}

impl TaskOrchestrator {
    /// Open orchestrator; marks previously Running tasks as Failed(Interrupted)
    /// and clears the temporary directory.
    pub fn new(
        store: Arc<Mutex<ProjectStore>>,
        config: OrchestratorConfig,
    ) -> Result<Self, AppError> {
        {
            let mut guard = store
                .lock()
                .map_err(|_| AppError::from_code("INT-9000", "error.store.lock_poisoned", false))?;
            Self::recover_startup(&mut guard, &config.tmp_root)
                .map_err(|_| AppError::from_code("STO-8000", "error.store.recovery", false))?;
        }
        let pool = ThreadPoolBuilder::new()
            .num_threads(config.rayon_threads)
            .build()
            .map_err(|_| AppError::from_code("INT-9000", "error.task.pool", false))?;
        let pool = Arc::new(pool);
        let (sender, receiver) = bounded::<QueuedJob>(config.queue_capacity);
        let dispatch = tracing::dispatcher::get_default(Clone::clone);
        let tmp_root = config.tmp_root;
        let worker_store = Arc::clone(&store);
        let worker_pool = Arc::clone(&pool);
        let worker_dispatch = dispatch.clone();
        let worker = thread::Builder::new()
            .name("task-worker".into())
            .spawn(move || {
                run_worker(
                    receiver,
                    worker_store,
                    worker_pool,
                    tmp_root,
                    worker_dispatch,
                );
            })
            .map_err(|_| AppError::from_code("INT-9000", "error.task.spawn", false))?;
        Ok(Self {
            sender: Some(sender),
            controls: Mutex::new(HashMap::new()),
            store,
            worker: Mutex::new(Some(worker)),
            _pool: pool,
        })
    }

    pub fn recover_startup(store: &mut ProjectStore, tmp_root: &Path) -> Result<(), StoreError> {
        store.interrupt_running_tasks()?;
        if tmp_root.exists() {
            std::fs::remove_dir_all(tmp_root)?;
        }
        std::fs::create_dir_all(tmp_root)?;
        Ok(())
    }

    pub fn submit(&self, spec: JobSpec) -> Result<TaskId, AppError> {
        let id = TaskId::new_random();
        let control = Arc::new(TaskControl::new());
        let queued = QueuedJob {
            id,
            kind: spec.kind,
            control: Arc::clone(&control),
            run: spec.run,
        };
        persist(
            &self.store,
            &TaskRow {
                id,
                kind: kind_str(spec.kind).to_string(),
                state: "queued".into(),
                error: None,
                metrics: None,
            },
        );
        if let Ok(mut map) = self.controls.lock() {
            map.insert(id, control);
        }
        let Some(sender) = &self.sender else {
            return Err(AppError::from_code(
                "INT-9000",
                "error.task.disconnected",
                false,
            ));
        };
        match sender.try_send(queued) {
            Ok(()) => Ok(id),
            Err(TrySendError::Full(_)) => {
                persist(
                    &self.store,
                    &TaskRow {
                        id,
                        kind: kind_str(spec.kind).to_string(),
                        state: "failed".into(),
                        error: Some("RES-6002".into()),
                        metrics: None,
                    },
                );
                Err(AppError::from_code(
                    "RES-6002",
                    "error.task.queue_full",
                    true,
                ))
            }
            Err(TrySendError::Disconnected(_)) => Err(AppError::from_code(
                "INT-9000",
                "error.task.disconnected",
                false,
            )),
        }
    }

    pub fn cancel(&self, id: TaskId) -> Result<CancelOutcome, AppError> {
        let control = self
            .controls
            .lock()
            .ok()
            .and_then(|map| map.get(&id).cloned());
        let Some(control) = control else {
            return Err(AppError::from_code(
                "USR-1000",
                "error.task.not_found",
                false,
            ));
        };
        Ok(control.cancel())
    }

    pub fn status(&self, id: TaskId) -> Result<Option<TaskRow>, AppError> {
        let guard = self
            .store
            .lock()
            .map_err(|_| AppError::from_code("INT-9000", "error.store.lock_poisoned", false))?;
        guard
            .task(id)
            .map_err(|_| AppError::from_code("STO-8000", "error.store.read", false))
    }
}

fn run_worker(
    receiver: Receiver<QueuedJob>,
    store: Arc<Mutex<ProjectStore>>,
    pool: Arc<ThreadPool>,
    tmp_root: PathBuf,
    dispatch: tracing::Dispatch,
) {
    while let Ok(job) = receiver.recv() {
        run_one(job, &store, &pool, &tmp_root, &dispatch);
    }
}

fn run_one(
    job: QueuedJob,
    store: &Arc<Mutex<ProjectStore>>,
    pool: &Arc<ThreadPool>,
    tmp_root: &Path,
    dispatch: &tracing::Dispatch,
) {
    let QueuedJob {
        id,
        kind,
        control,
        run,
    } = job;
    let kind_name = kind_str(kind);
    if control.is_cancelled() {
        control.state.store(DONE, Ordering::SeqCst);
        persist(
            store,
            &TaskRow {
                id,
                kind: kind_name.into(),
                state: "cancelled".into(),
                error: None,
                metrics: None,
            },
        );
        return;
    }
    control.state.store(RUNNING, Ordering::SeqCst);
    persist(
        store,
        &TaskRow {
            id,
            kind: kind_name.into(),
            state: "running".into(),
            error: None,
            metrics: None,
        },
    );
    logging::task_started(id, kind_name);

    let tmp_dir = tmp_root.join(id.0.to_string());
    let _ = std::fs::create_dir_all(&tmp_dir);
    let mut ctx = JobContext {
        task_id: id,
        kind,
        control: Arc::clone(&control),
        tmp_dir: tmp_dir.clone(),
        store: Arc::clone(store),
        pool: Arc::clone(pool),
        progress_gate: Mutex::new(None),
    };
    let outcome = tracing::dispatcher::with_default(dispatch, || {
        std::panic::catch_unwind(AssertUnwindSafe(|| run(&mut ctx)))
    });

    let (state, error_code): (&str, Option<String>) = match outcome {
        Err(_) => {
            logging::task_panicked(id, kind_name);
            ("failed", Some("INT-9001".into()))
        }
        Ok(Ok(())) => {
            if control.state.load(Ordering::SeqCst) != COMMITTING && control.is_cancelled() {
                ("cancelled", None)
            } else {
                ("succeeded", None)
            }
        }
        Ok(Err(JobError::Cancelled)) => ("cancelled", None),
        Ok(Err(JobError::Failure { code, .. })) => ("failed", Some(code.into())),
        Ok(Err(JobError::Store(_))) => ("failed", Some("INT-9002".into())),
    };
    control.state.store(DONE, Ordering::SeqCst);
    let _ = std::fs::remove_dir_all(&tmp_dir);
    persist(
        store,
        &TaskRow {
            id,
            kind: kind_name.into(),
            state: state.into(),
            error: error_code.clone(),
            metrics: None,
        },
    );
    logging::task_finished(id, state, error_code.as_deref());
}

impl Drop for TaskOrchestrator {
    fn drop(&mut self) {
        self.sender.take();
        if let Ok(mut guard) = self.worker.lock()
            && let Some(handle) = guard.take()
        {
            let _ = handle.join();
        }
    }
}
