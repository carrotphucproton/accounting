//! Project storage: SQLite migrations, atomic transactions, audit hash chain
//! and checksummed column chunks.

#![forbid(unsafe_code)]

mod audit;
mod backup;
mod chunks;
mod dataset_store;
mod error;
mod migrate;
mod store;

pub use acc_model::AuditEvent;
pub use audit::AuditRecord;
pub use backup::{BackupManifest, backup_project, restore_project};
pub use dataset_store::DatasetSummary;
pub use error::StoreError;
pub use migrate::LATEST_SCHEMA_VERSION;
pub use store::{AuditEntry, AuditEntryView, ProjectStore, TaskRow, Tx};
