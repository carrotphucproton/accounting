//! Shared domain model for the accounting app: ids, values, references, errors,
//! dataset/task structures and reconciliation/review types.
//!
//! This crate contains definitions and validation only; it performs no I/O.

#![forbid(unsafe_code)]

mod audit;
mod data;
mod dataset;
mod errors;
mod ids;
mod normalized;
mod raw;
mod raw_sheet;
mod review;
mod sha;
mod task;

pub use audit::*;
pub use data::*;
pub use dataset::*;
pub use errors::*;
pub use ids::*;
pub use normalized::*;
pub use raw::*;
pub use raw_sheet::*;
pub use review::*;
pub use sha::*;
pub use task::*;
