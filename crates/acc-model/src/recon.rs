//! Reconciliation configuration and mapping proposals.

use crate::{DatasetId, PassId, ProfileId, Revision};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SideRef {
    pub dataset: DatasetId,
    pub revision: Revision,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PassKind {
    Exact,
    Composite,
    Normalized,
    Group,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyPair {
    pub a: Box<str>,
    pub b: Box<str>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ReconPass {
    pub id: PassId,
    pub kind: PassKind,
    pub identity: bool,
    pub keys: Vec<KeyPair>,
    #[serde(default)]
    pub profile: Option<ProfileId>,
    #[serde(default)]
    pub auto_confirm: Option<bool>,
}

impl ReconPass {
    #[must_use]
    pub fn auto_confirming(&self) -> bool {
        match self.auto_confirm {
            Some(value) => value,
            None => {
                self.identity
                    && matches!(self.kind, PassKind::Exact | PassKind::Composite)
                    && self
                        .profile
                        .as_ref()
                        .is_none_or(|p| p.0.as_ref() == "strict")
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ComparePair {
    pub a: Box<str>,
    pub b: Box<str>,
    #[serde(default)]
    pub tolerance: Decimal,
    #[serde(default)]
    pub tolerance_days: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct GroupConfig {
    pub keys: Vec<KeyPair>,
    #[serde(default)]
    pub tolerance: Decimal,
    #[serde(default)]
    pub auto_confirm: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct FuzzyConfig {
    pub enabled: bool,
    pub top_k: u16,
    #[serde(default)]
    pub block: Vec<Box<str>>,
    pub min_score: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ReconConfig {
    pub side_a: SideRef,
    pub side_b: SideRef,
    #[serde(default)]
    pub required: Vec<Box<str>>,
    pub passes: Vec<ReconPass>,
    #[serde(default)]
    pub compare: Vec<ComparePair>,
    #[serde(default)]
    pub group: Option<GroupConfig>,
    #[serde(default)]
    pub fuzzy: Option<FuzzyConfig>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MappingReason {
    ExactHeader,
    NormalizedHeader,
    SimilarHeader,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MappingProposal {
    pub a_source: u16,
    pub b_source: u16,
    pub a_header: Box<str>,
    pub b_header: Box<str>,
    pub score: u8,
    pub reason: MappingReason,
}
