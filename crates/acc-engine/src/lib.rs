//! acc-engine crate boundary. Phase 1 foundation; public contracts are defined in `MODULE_CONTRACTS.md`.

#![forbid(unsafe_code)]

use acc_model as _;

mod config;
mod cross_check;
mod decisions;
mod nfc_table;
mod normalization;
mod patch;
mod profile;
mod proposal;
mod reconcile;
mod rules;
mod suggestion;
mod user_rules;
mod validate;

pub use config::{ValidConfig, propose_mapping, validate_config};
pub use cross_check::{apply_cross_check, cross_check, validate_run_group};
pub use decisions::{apply_decision, apply_decision_to_run, decision_rejection};
pub use normalization::normalize;
pub use patch::{apply_patch, cell_hash, dataset_hash, row_hash};
pub use profile::profile;
pub use proposal::propose_table;
pub use reconcile::reconcile;
pub use rules::{
    BuiltinRule, FindingSink, Rule, RuleContext, RuleError, RuleSet, builtin_rules, inspect,
};
pub use suggestion::suggest;
pub use user_rules::{parse_rule_set, parse_user_rules};
pub use validate::validate_run;
