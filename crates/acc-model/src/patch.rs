//! Reversible patch sets for dataset edits.

use crate::{
    ColumnId, DatasetId, DatasetView, Normalized, Origin, PatchSetId, RawValue, Revision, RowId,
    Sha256,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PatchKind {
    Forward,
    Undo,
    Redo,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum PatchOp {
    SetCell {
        row: RowId,
        column: ColumnId,
        expected: Sha256,
        new: RawValue,
    },
    SetCellExact {
        row: RowId,
        column: ColumnId,
        expected: Sha256,
        value: Normalized,
    },
    ExcludeRow {
        row: RowId,
        expected: Sha256,
        reason: Box<str>,
    },
    RestoreRow {
        row: RowId,
        expected: Sha256,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PatchSet {
    pub id: PatchSetId,
    pub dataset: DatasetId,
    pub kind: PatchKind,
    pub ops: Vec<PatchOp>,
    pub origin: Origin,
    pub applied_revision: Option<Revision>,
    pub reverts: Option<PatchSetId>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AppliedPatch {
    pub view: DatasetView,
    pub patch: PatchSet,
    pub inverse: PatchSet,
    pub before_hash: Sha256,
    pub after_hash: Sha256,
}
