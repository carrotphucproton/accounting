//! Application layer: task orchestration and redacted logging.
//! Use cases from MODULE_CONTRACTS section 5 hook in here in later phases.

#![forbid(unsafe_code)]

mod logging;
mod orchestrator;
mod project;

pub use logging::{LogGuard, init_logging, install_redacted_panic_hook};
pub use orchestrator::{
    CancelOutcome, CommitGuard, JobContext, JobError, JobSpec, OrchestratorConfig, TaskOrchestrator,
};
pub use project::{PreviewCell, ProjectSession, ServiceError, SheetView, SourceView};

use acc_engine as _;
use acc_export as _;
use acc_ingest as _;
use acc_model as _;
use acc_store as _;
