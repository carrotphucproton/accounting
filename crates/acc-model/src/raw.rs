//! Raw cell values and source references as read from a source file.

use crate::{FileId, FormatId, Sha256, SheetId};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExcelError {
    Null,
    Div0,
    Value,
    Ref,
    Name,
    Num,
    NotAvailable,
    Other(Box<str>),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum RawValue {
    Empty,
    Text(Box<str>),
    Number(f64),
    Bool(bool),
    DateSerial(f64),
    IsoDateTime(Box<str>),
    Error(ExcelError),
    Unknown(Box<str>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CachedState {
    Present,
    Absent,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Formula {
    pub text: Box<str>,
    pub cached: CachedState,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceRef {
    pub file: FileId,
    pub file_hash: Sha256,
    pub sheet: SheetId,
    pub row: u32,
    pub col: u16,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cell {
    pub value: RawValue,
    pub formula: Option<Formula>,
    pub number_format: Option<FormatId>,
    pub source: SourceRef,
}
