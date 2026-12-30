//! Task and progress types.

use crate::{AppError, ModelError, TaskId};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskKind {
    ImportParse,
    ImportBuild,
    QualityRun,
    ReconRun,
    Export,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskState {
    Queued,
    Running,
    Cancelling,
    Succeeded,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Progress {
    pub stage: Box<str>,
    pub processed: u64,
    pub total: Option<u64>,
}

impl Progress {
    /// Reject a progress counter above its declared total.
    pub fn new(stage: &str, processed: u64, total: Option<u64>) -> Result<Self, ModelError> {
        if total.is_some_and(|t| processed > t) {
            return Err(ModelError::InvalidProgress);
        }
        Ok(Self {
            stage: stage.into(),
            processed,
            total,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    pub id: TaskId,
    pub kind: TaskKind,
    pub state: TaskState,
    pub progress: Progress,
    pub error: Option<AppError>,
}
