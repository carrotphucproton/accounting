//! Reconciliation outcomes, match groups, candidates and review decisions.

use crate::{ColumnId, GroupId, ModelError, Normalized, RowId, Sha256, StepId, TaskId};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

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
pub struct MatchGroup {
    pub id: GroupId,
    pub kind: MatchKind,
    pub state: ReviewState,
    pub a: Vec<RowId>,
    pub b: Vec<RowId>,
    pub proof: Proof,
    pub diffs: Vec<FieldDiff>,
}

impl MatchGroup {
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
            ReviewState::AutoConfirmed | ReviewState::UserConfirmed => {
                if self.kind == MatchKind::Group {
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
#[serde(rename_all = "camelCase")]
pub struct Decision {
    pub action: DecisionAction,
    pub rows_a: Vec<RowId>,
    pub rows_b: Vec<RowId>,
    pub expected_row_hashes: Vec<Sha256>,
    pub reason: Option<String>,
}

impl Decision {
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
