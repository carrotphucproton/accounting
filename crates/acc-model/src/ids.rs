//! Identifier newtypes.

use crate::Sha256Hasher;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

macro_rules! uuid_id {
    ($name:ident) => {
        #[derive(
            Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
        )]
        #[serde(transparent)]
        pub struct $name(pub Uuid);

        impl $name {
            #[must_use]
            pub const fn from_u128(value: u128) -> Self {
                Self(Uuid::from_u128(value))
            }

            pub fn parse_str(value: &str) -> Result<Self, crate::ModelError> {
                Uuid::parse_str(value)
                    .map(Self)
                    .map_err(|_| crate::ModelError::InvalidDataset)
            }
        }
    };
}

uuid_id!(ProjectId);
uuid_id!(FileId);
uuid_id!(SheetId);
uuid_id!(DatasetId);
uuid_id!(ColumnId);
uuid_id!(RunId);
uuid_id!(TaskId);

impl TaskId {
    #[must_use]
    pub fn new_random() -> Self {
        Self(Uuid::new_v4())
    }
}
uuid_id!(GroupId);
uuid_id!(RuleSetId);
uuid_id!(QualityRunId);
uuid_id!(PatchSetId);

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RuleId(pub Box<str>);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellRef {
    pub column: ColumnId,
    pub row: RowId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RowId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Revision(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FormatId(pub u32);

impl ColumnId {
    /// Deterministic column id for a column inside a dataset.
    #[must_use]
    pub fn derive(dataset: DatasetId, source_col: u16) -> Self {
        let mut hasher = Sha256Hasher::new();
        hasher.update(dataset.0.as_bytes());
        hasher.update(&source_col.to_le_bytes());
        let digest = hasher.finish();
        let mut bytes = [0u8; 16];
        for (slot, src) in bytes.iter_mut().zip(digest.0.iter()) {
            *slot = *src;
        }
        Self(Uuid::from_bytes(bytes))
    }
}
