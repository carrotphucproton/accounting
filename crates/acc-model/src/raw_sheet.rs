//! Raw worksheet cells shared between the reader and deterministic engine.

use crate::{CachedState, Formula, RawValue, Region};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SheetVisibility {
    Visible,
    Hidden,
    VeryHidden,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RawCell {
    pub row: u32,
    pub col: u16,
    pub value: RawValue,
    pub formula: Option<Formula>,
    pub number_format: Option<String>,
}

impl RawCell {
    #[must_use]
    pub fn cached_state(&self) -> CachedState {
        match &self.formula {
            Some(f) => f.cached,
            None => CachedState::Present,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SheetMeta {
    pub name: String,
    pub visibility: SheetVisibility,
    pub hidden_rows: Vec<u32>,
    pub hidden_cols: Vec<u16>,
    pub merged: Vec<Region>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RawSheet {
    pub meta: SheetMeta,
    pub cells: Vec<RawCell>,
}
