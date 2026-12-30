//! Typed audit events from architecture/08.

use crate::{DatasetId, QualityRunId, Revision, RunId, Sha256};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "PascalCase")]
pub enum AuditEvent {
    ProjectCreated {
        name: Box<str>,
    },
    ImportCommitted {
        dataset: DatasetId,
        source_hash: Sha256,
    },
    ImportRejected {
        code: Box<str>,
    },
    SchemaConfirmed {
        dataset: DatasetId,
    },
    QualityRunCompleted {
        run: QualityRunId,
        findings: u64,
    },
    SuggestionRejected {
        suggestion: Box<str>,
    },
    PatchApplied {
        dataset: DatasetId,
        revision: Revision,
    },
    PatchUndone {
        dataset: DatasetId,
        revision: Revision,
    },
    PatchRedone {
        dataset: DatasetId,
        revision: Revision,
    },
    ReconRunCompleted {
        run: RunId,
        result_hash: Sha256,
    },
    ReconDecision {
        run: RunId,
        seq: u64,
    },
    ExportCompleted {
        file_name: Box<str>,
        sha256: Sha256,
    },
    ExportFailed {
        code: Box<str>,
    },
    BackupCreated {
        file_name: Box<str>,
    },
    MigrationApplied {
        from: u32,
        to: u32,
    },
    DataPurged {
        what: Box<str>,
    },
}

impl AuditEvent {
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Self::ProjectCreated { .. } => "ProjectCreated",
            Self::ImportCommitted { .. } => "ImportCommitted",
            Self::ImportRejected { .. } => "ImportRejected",
            Self::SchemaConfirmed { .. } => "SchemaConfirmed",
            Self::QualityRunCompleted { .. } => "QualityRunCompleted",
            Self::SuggestionRejected { .. } => "SuggestionRejected",
            Self::PatchApplied { .. } => "PatchApplied",
            Self::PatchUndone { .. } => "PatchUndone",
            Self::PatchRedone { .. } => "PatchRedone",
            Self::ReconRunCompleted { .. } => "ReconRunCompleted",
            Self::ReconDecision { .. } => "ReconDecision",
            Self::ExportCompleted { .. } => "ExportCompleted",
            Self::ExportFailed { .. } => "ExportFailed",
            Self::BackupCreated { .. } => "BackupCreated",
            Self::MigrationApplied { .. } => "MigrationApplied",
            Self::DataPurged { .. } => "DataPurged",
        }
    }
}
