//! Shared domain model for the accounting app: ids, values, references, errors,
//! dataset/task structures and reconciliation/review types.
//!
//! This crate contains definitions and validation only; it performs no I/O.

#![forbid(unsafe_code)]

mod audit;
mod cancel;
mod data;
mod dataset;
mod errors;
mod ids;
mod normalized;
mod patch;
mod quality;
mod raw;
mod raw_sheet;
mod recon;
mod review;
mod sha;
mod task;

pub use audit::*;
pub use cancel::*;
pub use data::*;
pub use dataset::*;
pub use errors::*;
pub use ids::*;
pub use normalized::*;
pub use patch::*;
pub use quality::*;
pub use raw::*;
pub use raw_sheet::*;
pub use recon::*;
pub use review::*;
pub use sha::*;
pub use task::*;
