//! Reconciliation outcomes, match groups, candidates and review decisions.

use crate::{ColumnId, GroupId, ModelError, Normalized, RowId, Sha256, StepId, TaskId};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PassId(pub Box<str>);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchKind {
    Exact,
    Composite,
    Normalized,
    Group,
    Manual,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewState {
    AutoConfirmed,
    NeedsReview,
    UserConfirmed,
    UserRejected,
}

/// Exactly one outcome per input record.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Matched,
    GroupMatched,
    PendingReview,
    Conflict,
    Ambiguous,
    Potential,
    Unmatched,
    Invalid,
    Excluded,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnPair {
    pub a: ColumnId,
    pub b: ColumnId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    System,
    User(TaskId),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SumCheck {
    pub expected: Decimal,
    pub actual: Decimal,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proof {
    pub pass: PassId,
    pub key: Vec<(ColumnPair, String)>,
    pub steps: Vec<StepId>,
    pub uniqueness: (u32, u32),
    pub aggregate: Option<SumCheck>,
    pub origin: Origin,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FieldDiff {
    pub field: Box<str>,
    pub a: Option<Normalized>,
    pub b: Option<Normalized>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "MatchGroupDef")]
pub struct MatchGroup {
    id: GroupId,
    kind: MatchKind,
    state: ReviewState,
    a: Vec<RowId>,
    b: Vec<RowId>,
    proof: Proof,
    diffs: Vec<FieldDiff>,
}

#[derive(Deserialize)]
struct MatchGroupDef {
    id: GroupId,
    kind: MatchKind,
    state: ReviewState,
    a: Vec<RowId>,
    b: Vec<RowId>,
    proof: Proof,
    diffs: Vec<FieldDiff>,
}

impl TryFrom<MatchGroupDef> for MatchGroup {
    type Error = ModelError;

    fn try_from(def: MatchGroupDef) -> Result<Self, Self::Error> {
        Self::new(
            def.id, def.kind, def.state, def.a, def.b, def.proof, def.diffs,
        )
    }
}

impl MatchGroup {
    #[must_use]
    pub const fn id(&self) -> GroupId {
        self.id
    }

    #[must_use]
    pub const fn kind(&self) -> MatchKind {
        self.kind
    }

    #[must_use]
    pub const fn state(&self) -> ReviewState {
        self.state
    }

    #[must_use]
    pub fn rows_a(&self) -> &[RowId] {
        &self.a
    }

    #[must_use]
    pub fn rows_b(&self) -> &[RowId] {
        &self.b
    }

    #[must_use]
    pub const fn proof(&self) -> &Proof {
        &self.proof
    }

    #[must_use]
    pub fn diffs(&self) -> &[FieldDiff] {
        &self.diffs
    }

    /// Validate structural preconditions of a match group:
    /// both sides non-empty, non-empty proof key, Group kind is 1:N,
    /// AutoConfirmed has no diffs, a one-to-one pair is unique per side,
    /// and Manual groups cannot be auto-confirmed.
    pub fn new(
        id: GroupId,
        kind: MatchKind,
        state: ReviewState,
        a: Vec<RowId>,
        b: Vec<RowId>,
        proof: Proof,
        diffs: Vec<FieldDiff>,
    ) -> Result<Self, ModelError> {
        if a.is_empty() || b.is_empty() || proof.key.is_empty() {
            return Err(ModelError::InvalidMatchGroup);
        }
        if kind == MatchKind::Group {
            let one_to_many = (a.len() == 1 && b.len() >= 2) || (b.len() == 1 && a.len() >= 2);
            if !one_to_many {
                return Err(ModelError::InvalidMatchGroup);
            }
        } else if state == ReviewState::AutoConfirmed && (a.len() != 1 || b.len() != 1) {
            return Err(ModelError::InvalidMatchGroup);
        }
        if state == ReviewState::AutoConfirmed && !diffs.is_empty() {
            return Err(ModelError::InvalidMatchGroup);
        }
        if kind == MatchKind::Manual && state == ReviewState::AutoConfirmed {
            return Err(ModelError::InvalidMatchGroup);
        }
        Ok(Self {
            id,
            kind,
            state,
            a,
            b,
            proof,
            diffs,
        })
    }

    /// Derived outcome for this group.
    #[must_use]
    pub fn outcome(&self) -> Outcome {
        match self.state {
            ReviewState::AutoConfirmed => {
                if self.kind == MatchKind::Group {
                    Outcome::GroupMatched
                } else {
                    Outcome::Matched
                }
            }
            ReviewState::UserConfirmed => {
                if !self.diffs.is_empty() {
                    Outcome::Conflict
                } else if self.kind == MatchKind::Group {
                    Outcome::GroupMatched
                } else {
                    Outcome::Matched
                }
            }
            ReviewState::NeedsReview => {
                if self.diffs.is_empty() {
                    Outcome::PendingReview
                } else {
                    Outcome::Conflict
                }
            }
            ReviewState::UserRejected => Outcome::Unmatched,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Signal {
    AmountEqual,
    KeySimilar,
    DateClose,
    Other(Box<str>),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Candidate {
    pub a: RowId,
    pub b: RowId,
    pub score: f32,
    pub signals: Vec<Signal>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Conflict {
    pub group: GroupId,
    pub diffs: Vec<FieldDiff>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionAction {
    Confirm,
    Reject,
    Unmatch,
    Note,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", try_from = "DecisionDef")]
pub struct Decision {
    action: DecisionAction,
    rows_a: Vec<RowId>,
    rows_b: Vec<RowId>,
    expected_row_hashes: Vec<Sha256>,
    reason: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DecisionDef {
    action: DecisionAction,
    rows_a: Vec<RowId>,
    rows_b: Vec<RowId>,
    expected_row_hashes: Vec<Sha256>,
    reason: Option<String>,
}

impl TryFrom<DecisionDef> for Decision {
    type Error = ModelError;

    fn try_from(def: DecisionDef) -> Result<Self, Self::Error> {
        Self::new(
            def.action,
            def.rows_a,
            def.rows_b,
            def.expected_row_hashes,
            def.reason,
        )
    }
}

impl Decision {
    #[must_use]
    pub const fn action(&self) -> DecisionAction {
        self.action
    }

    #[must_use]
    pub fn rows_a(&self) -> &[RowId] {
        &self.rows_a
    }

    #[must_use]
    pub fn rows_b(&self) -> &[RowId] {
        &self.rows_b
    }

    #[must_use]
    pub fn expected_row_hashes(&self) -> &[Sha256] {
        &self.expected_row_hashes
    }

    #[must_use]
    pub fn reason(&self) -> Option<&str> {
        self.reason.as_deref()
    }

    /// Confirm, reject and unmatch decisions need rows on both sides and expected
    /// row hashes; a note may be empty.
    pub fn new(
        action: DecisionAction,
        rows_a: Vec<RowId>,
        rows_b: Vec<RowId>,
        expected_row_hashes: Vec<Sha256>,
        reason: Option<String>,
    ) -> Result<Self, ModelError> {
        if action != DecisionAction::Note
            && (rows_a.is_empty() || rows_b.is_empty() || expected_row_hashes.is_empty())
        {
            return Err(ModelError::InvalidDecision);
        }
        Ok(Self {
            action,
            rows_a,
            rows_b,
            expected_row_hashes,
            reason,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RowOutcome {
    pub row: RowId,
    pub outcome: Outcome,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RunResult {
    pub outcomes_a: Vec<RowOutcome>,
    pub outcomes_b: Vec<RowOutcome>,
    pub groups: Vec<MatchGroup>,
    #[serde(default)]
    pub candidates: Vec<Candidate>,
    #[serde(default)]
    pub diagnostics: Vec<Box<str>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum InvariantId {
    I1,
    I2,
    I3,
    I4,
    I5,
    I6,
    I7,
    I8,
    I9,
    I10,
    I11,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationViolation {
    pub invariant: InvariantId,
    pub message: Box<str>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationReport {
    pub violations: Vec<ValidationViolation>,
    #[serde(default)]
    pub unparseable: BTreeMap<Box<str>, u64>,
}

impl ValidationReport {
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.violations.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rejection {
    pub key_hash: Sha256,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunDelta {
    pub run_index: usize,
    pub group_index: usize,
    pub rows_a: Vec<RowId>,
    pub rows_b: Vec<RowId>,
    pub from: Outcome,
    pub to: Outcome,
    pub flag: Box<str>,
}
