//! Profiling and rule engine shared result types.

use crate::{CellRef, ColumnId, LogicalType, Normalized, RuleId, Severity, Sha256};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnProfile {
    pub column: ColumnId,
    pub logical: LogicalType,
    pub total: u64,
    pub missing: u64,
    pub invalid: u64,
    pub distinct: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleClass {
    HardValidation,
    SoftValidation,
    Anomaly,
    Correction,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleMeta {
    pub id: RuleId,
    pub version: u32,
    pub class: RuleClass,
    pub default_severity: Severity,
    pub depends_on: Vec<RuleId>,
    pub priority: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleConfig {
    pub rule: RuleId,
    pub severity: Option<Severity>,
    pub columns: Vec<ColumnId>,
    pub params: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    pub rule: RuleId,
    pub rule_version: u32,
    pub severity: Severity,
    pub class: RuleClass,
    pub cells: Vec<CellRef>,
    pub message_key: String,
    pub params: BTreeMap<String, String>,
    pub fingerprint: Sha256,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", content = "detail", rename_all = "snake_case")]
pub enum RuleStatus {
    Ran,
    Skipped(String),
    Errored(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleReport {
    pub rule: RuleId,
    pub version: u32,
    pub status: RuleStatus,
    pub findings: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QualityReport {
    pub findings: Vec<Finding>,
    pub rules: Vec<RuleReport>,
    pub incomplete: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SuggestionId(pub Sha256);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Suggestion {
    pub id: SuggestionId,
    pub findings: Vec<Sha256>,
    pub cell: CellRef,
    pub current: Normalized,
    pub proposed: Normalized,
    pub evidence: Vec<String>,
    pub bulk_acceptable: bool,
    pub conflict: bool,
}
