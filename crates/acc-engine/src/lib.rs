//! acc-engine crate boundary. Phase 1 foundation; public contracts are defined in `MODULE_CONTRACTS.md`.

#![forbid(unsafe_code)]

use acc_model as _;

mod nfc_table;
mod normalization;
mod proposal;

pub use normalization::normalize;
pub use proposal::propose_table;
