use crate::error::IngestError;
use acc_model::{CachedState, Formula, RawValue, Region};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetVisibility {
    Visible,
    Hidden,
    VeryHidden,
}

#[derive(Clone, Debug, PartialEq)]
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

#[derive(Clone, Debug, PartialEq)]
pub struct SheetMeta {
    pub name: String,
    pub visibility: SheetVisibility,
    pub hidden_rows: Vec<u32>,
    pub hidden_cols: Vec<u16>,
    pub merged: Vec<Region>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RawSheet {
    pub meta: SheetMeta,
    pub cells: Vec<RawCell>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RawWorkbook {
    pub sheets: Vec<RawSheet>,
    pub date_1904: bool,
}

pub trait RawSink {
    fn start_sheet(&mut self, meta: SheetMeta) -> Result<(), IngestError>;
    fn cell(&mut self, cell: RawCell) -> Result<(), IngestError>;
    fn end_sheet(&mut self) -> Result<(), IngestError>;
    fn sheet_failed(&mut self, name: &str, error: &IngestError);
}

pub struct CollectingSink {
    workbook: RawWorkbook,
    pending: Option<RawSheet>,
    failed_sheets: Vec<(String, IngestError)>,
}

impl CollectingSink {
    #[must_use]
    pub fn new(date_1904: bool) -> Self {
        Self {
            workbook: RawWorkbook {
                sheets: Vec::new(),
                date_1904,
            },
            pending: None,
            failed_sheets: Vec::new(),
        }
    }

    #[must_use]
    pub fn into_workbook(self) -> RawWorkbook {
        self.workbook
    }

    #[must_use]
    pub fn failed_sheets(&self) -> &[(String, IngestError)] {
        &self.failed_sheets
    }
}

impl RawSink for CollectingSink {
    fn start_sheet(&mut self, meta: SheetMeta) -> Result<(), IngestError> {
        self.pending = Some(RawSheet {
            meta,
            cells: Vec::new(),
        });
        Ok(())
    }

    fn cell(&mut self, cell: RawCell) -> Result<(), IngestError> {
        if let Some(sheet) = &mut self.pending {
            sheet.cells.push(cell);
        }
        Ok(())
    }

    fn end_sheet(&mut self) -> Result<(), IngestError> {
        if let Some(sheet) = self.pending.take() {
            self.workbook.sheets.push(sheet);
        }
        Ok(())
    }

    fn sheet_failed(&mut self, name: &str, error: &IngestError) {
        self.pending = None;
        self.failed_sheets.push((name.to_string(), error.clone()));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetStatus {
    Ok,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SheetReport {
    pub name: String,
    pub status: SheetStatus,
    pub cells: u64,
    pub error_code: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapabilityWarning {
    HiddenRowsColumnsUnavailable,
    StylesUnavailable,
}

impl CapabilityWarning {
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::HiddenRowsColumnsUnavailable => "ING-W001",
            Self::StylesUnavailable => "ING-W002",
        }
    }

    #[must_use]
    pub fn message_key(self) -> &'static str {
        match self {
            Self::HiddenRowsColumnsUnavailable => "warning.reader.hidden_unavailable",
            Self::StylesUnavailable => "warning.reader.styles_unavailable",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseReport {
    pub sheets: Vec<SheetReport>,
    pub incomplete: bool,
    pub date_1904: bool,
    pub warnings: Vec<CapabilityWarning>,
}

impl ParseReport {
    #[must_use]
    pub fn is_incomplete(&self) -> bool {
        self.incomplete
    }
}

#[derive(Clone, Debug)]
pub struct CancelToken {
    flag: Arc<AtomicBool>,
}

impl Default for CancelToken {
    fn default() -> Self {
        Self::new()
    }
}

impl CancelToken {
    #[must_use]
    pub fn new() -> Self {
        Self {
            flag: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn cancel(&self) {
        self.flag.store(true, Ordering::SeqCst);
    }

    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }
}
