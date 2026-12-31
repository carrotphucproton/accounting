//! Dataset, column and project structures.

use crate::{
    ColumnId, DatasetId, FormatId, Formula, LogicalType, ModelError, NormSpec, ProjectId, RawValue,
    Sha256, SheetId,
};
use chrono::{NaiveDate, NaiveDateTime};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RegionDef")]
pub struct Region {
    start_row: u32,
    start_col: u16,
    end_row: u32,
    end_col: u16,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RegionDef {
    start_row: u32,
    start_col: u16,
    end_row: u32,
    end_col: u16,
}

impl TryFrom<RegionDef> for Region {
    type Error = ModelError;

    fn try_from(def: RegionDef) -> Result<Self, Self::Error> {
        Self::new(def.start_row, def.start_col, def.end_row, def.end_col)
    }
}

impl Region {
    #[must_use]
    pub const fn start_row(&self) -> u32 {
        self.start_row
    }

    #[must_use]
    pub const fn start_col(&self) -> u16 {
        self.start_col
    }

    #[must_use]
    pub const fn end_row(&self) -> u32 {
        self.end_row
    }

    #[must_use]
    pub const fn end_col(&self) -> u16 {
        self.end_col
    }

    /// Reject regions whose end is before their start.
    pub fn new(
        start_row: u32,
        start_col: u16,
        end_row: u32,
        end_col: u16,
    ) -> Result<Self, ModelError> {
        if end_row < start_row || end_col < start_col {
            return Err(ModelError::InvalidRegion);
        }
        Ok(Self {
            start_row,
            start_col,
            end_row,
            end_col,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "logical", content = "values", rename_all = "snake_case")]
pub enum ColumnValues {
    Text(Vec<Option<Box<str>>>),
    Code(Vec<Option<Box<str>>>),
    Integer(Vec<Option<i64>>),
    Decimal(Vec<Option<Decimal>>),
    Money(Vec<Option<Decimal>>),
    Date(Vec<Option<NaiveDate>>),
    DateTime(Vec<Option<NaiveDateTime>>),
    Bool(Vec<Option<bool>>),
}

impl ColumnValues {
    #[must_use]
    pub fn len(&self) -> usize {
        match self {
            Self::Text(v) | Self::Code(v) => v.len(),
            Self::Integer(v) => v.len(),
            Self::Decimal(v) | Self::Money(v) => v.len(),
            Self::Date(v) => v.len(),
            Self::DateTime(v) => v.len(),
            Self::Bool(v) => v.len(),
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CellMetadata {
    pub raw: Option<RawValue>,
    pub formula: Option<Formula>,
    pub number_format: Option<FormatId>,
    pub invalid: Option<crate::InvalidReason>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColumnData {
    pub values: ColumnValues,
    /// Sparse side data for cells with formulas, errors or formats.
    pub sparse: BTreeMap<u32, CellMetadata>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Column {
    pub id: ColumnId,
    pub source_col: u16,
    pub header: Box<str>,
    pub logical: LogicalType,
    pub norm: NormSpec,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dataset {
    pub id: DatasetId,
    pub sheet: SheetId,
    pub region: Region,
    pub columns: Vec<Column>,
    /// RowId -> sheet row.
    pub source_rows: Vec<u32>,
    pub row_classes: Vec<RowClass>,
    pub cells: Vec<ColumnData>,
    pub base_hash: Sha256,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RowClass {
    Data,
    Header,
    Title,
    Blank,
    TotalRow,
    Excluded,
}

impl RowClass {
    #[must_use]
    pub fn tag(self) -> &'static str {
        match self {
            Self::Data => "data",
            Self::Header => "header",
            Self::Title => "title",
            Self::Blank => "blank",
            Self::TotalRow => "total_row",
            Self::Excluded => "excluded",
        }
    }

    #[must_use]
    pub fn parse_tag(tag: &str) -> Option<Self> {
        match tag {
            "data" => Some(Self::Data),
            "header" => Some(Self::Header),
            "title" => Some(Self::Title),
            "blank" => Some(Self::Blank),
            "total_row" => Some(Self::TotalRow),
            "excluded" => Some(Self::Excluded),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub id: ProjectId,
    pub name: String,
    pub schema_version: u32,
}

impl Project {
    /// Deterministic hash of the project identity fields.
    #[must_use]
    pub fn content_hash(&self) -> Sha256 {
        let id = self.id.0.to_string();
        let version = self.schema_version.to_string();
        Sha256::digest_canonical(&[
            b"acc-model:project:v1",
            id.as_bytes(),
            self.name.as_bytes(),
            version.as_bytes(),
        ])
    }
}
