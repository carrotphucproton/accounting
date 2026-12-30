use crate::dates::serial_to_date;
use crate::error::IngestError;
use crate::guard::{SourceFormat, StoredSource, hash_file_streaming};
use crate::raw::{
    CancelToken, CapabilityWarning, ParseReport, RawCell, RawSink, SheetMeta, SheetReport,
    SheetStatus, SheetVisibility,
};
use crate::xmlmeta::WorkbookMeta;
use acc_model::{CachedState, ExcelError, Formula, RawValue};
use calamine::{CellErrorType, Data, DataRef, Reader, Xls, XlsError, Xlsx};
use std::fs::File;
use std::io::BufReader;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Capabilities {
    pub formats: Vec<SourceFormat>,
    pub hidden_rows_cols: bool,
    pub formulas: bool,
    pub styles: bool,
}

pub trait WorkbookReader {
    fn capabilities(&self) -> Capabilities;
    fn read(
        &self,
        src: &StoredSource,
        sink: &mut dyn RawSink,
        cancel: &CancelToken,
    ) -> Result<ParseReport, IngestError>;
}

#[derive(Debug, Default)]
pub struct OoxmlReader;

#[derive(Debug, Default)]
pub struct LegacyReader;

#[must_use]
pub fn reader_for(format: SourceFormat) -> Box<dyn WorkbookReader + Send + Sync> {
    match format {
        SourceFormat::Xlsx => Box::new(OoxmlReader),
        SourceFormat::Xls => Box::new(LegacyReader),
    }
}

fn verify_stored_source(src: &StoredSource) -> Result<(), IngestError> {
    let actual = hash_file_streaming(&src.stored_path)?;
    if actual != src.sha256 {
        return Err(IngestError::TruncatedOrCorrupt(
            "stored source hash mismatch".into(),
        ));
    }
    Ok(())
}

fn error_from_cell(e: &CellErrorType) -> ExcelError {
    match e {
        CellErrorType::Div0 => ExcelError::Div0,
        CellErrorType::NA => ExcelError::NotAvailable,
        CellErrorType::Name => ExcelError::Name,
        CellErrorType::Null => ExcelError::Null,
        CellErrorType::Num => ExcelError::Num,
        CellErrorType::Ref => ExcelError::Ref,
        CellErrorType::Value => ExcelError::Value,
        other => ExcelError::Other(format!("{other:?}").into()),
    }
}

fn raw_from_dataref(value: DataRef<'_>) -> RawValue {
    match value {
        DataRef::Empty => RawValue::Empty,
        DataRef::Int(v) => RawValue::Number(f64_from_i64(v)),
        DataRef::Float(v) => RawValue::Number(v),
        DataRef::String(s) => RawValue::Text(s.into_boxed_str()),
        DataRef::SharedString(s) => RawValue::Text(s.into()),
        DataRef::Bool(b) => RawValue::Bool(b),
        DataRef::DateTime(dt) => RawValue::DateSerial(dt.as_f64()),
        DataRef::DateTimeIso(s) => RawValue::IsoDateTime(s.into_boxed_str()),
        DataRef::DurationIso(s) => RawValue::Unknown(format!("duration:{s}").into_boxed_str()),
        DataRef::Error(e) => RawValue::Error(error_from_cell(&e)),
    }
}

fn raw_from_data(value: &Data) -> RawValue {
    match value {
        Data::Empty => RawValue::Empty,
        Data::Int(v) => RawValue::Number(f64_from_i64(*v)),
        Data::Float(v) => RawValue::Number(*v),
        Data::String(s) => RawValue::Text(s.as_str().into()),
        Data::Bool(b) => RawValue::Bool(*b),
        Data::DateTime(dt) => RawValue::DateSerial(dt.as_f64()),
        Data::DateTimeIso(s) => RawValue::IsoDateTime(s.as_str().into()),
        Data::DurationIso(s) => RawValue::Unknown(format!("duration:{s}").into_boxed_str()),
        Data::Error(e) => RawValue::Error(error_from_cell(e)),
    }
}

fn f64_from_i64(v: i64) -> f64 {
    let text = v.to_string();
    text.parse::<f64>().unwrap_or(0.0)
}

fn visibility_from_calamine(v: calamine::SheetVisible) -> SheetVisibility {
    match v {
        calamine::SheetVisible::Visible => SheetVisibility::Visible,
        calamine::SheetVisible::Hidden => SheetVisibility::Hidden,
        calamine::SheetVisible::VeryHidden => SheetVisibility::VeryHidden,
    }
}

fn region_from_dims(d: &calamine::Dimensions) -> Option<acc_model::Region> {
    acc_model::Region::new(
        d.start.0,
        u16::try_from(d.start.1).ok()?,
        d.end.0,
        u16::try_from(d.end.1).ok()?,
    )
    .ok()
}

impl WorkbookReader for OoxmlReader {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            formats: vec![SourceFormat::Xlsx],
            hidden_rows_cols: true,
            formulas: true,
            styles: true,
        }
    }

    fn read(
        &self,
        src: &StoredSource,
        sink: &mut dyn RawSink,
        cancel: &CancelToken,
    ) -> Result<ParseReport, IngestError> {
        verify_stored_source(src)?;
        let path = &src.stored_path;
        let file = File::open(path).map_err(|e| IngestError::Unreadable(format!("open: {e}")))?;
        let mut workbook: Xlsx<_> = Xlsx::new(BufReader::new(file))
            .map_err(|e| IngestError::TruncatedOrCorrupt(format!("xlsx: {e}")))?;
        let date_1904 = workbook.has_1904_epoch();
        let zip_file =
            File::open(path).map_err(|e| IngestError::Unreadable(format!("open: {e}")))?;
        let mut zip = zip::ZipArchive::new(zip_file)
            .map_err(|e| IngestError::TruncatedOrCorrupt(format!("zip: {e}")))?;
        let meta = WorkbookMeta::from_zip(&mut zip)?;
        let sheets_meta: Vec<(String, SheetVisibility)> = workbook
            .sheets_metadata()
            .iter()
            .map(|s| (s.name.clone(), visibility_from_calamine(s.visible)))
            .collect();
        let mut reports = Vec::new();
        for (name, visibility) in sheets_meta {
            if cancel.is_cancelled() {
                return Err(IngestError::Cancelled);
            }
            let result = read_xlsx_sheet(
                &mut workbook,
                &meta,
                &mut zip,
                &name,
                visibility,
                sink,
                cancel,
            );
            match result {
                Ok(cells) => {
                    reports.push(SheetReport {
                        name,
                        status: SheetStatus::Ok,
                        cells,
                        error_code: None,
                    });
                }
                Err(err) => {
                    sink.sheet_failed(&name, &err);
                    reports.push(SheetReport {
                        name,
                        status: SheetStatus::Failed,
                        cells: 0,
                        error_code: Some(err.code()),
                    });
                }
            }
        }
        let incomplete = reports.iter().any(|r| r.status == SheetStatus::Failed);
        Ok(ParseReport {
            sheets: reports,
            incomplete,
            date_1904,
            warnings: Vec::new(),
        })
    }
}

#[allow(clippy::too_many_arguments)]
fn read_xlsx_sheet(
    workbook: &mut Xlsx<BufReader<File>>,
    meta: &WorkbookMeta,
    zip: &mut zip::ZipArchive<File>,
    name: &str,
    visibility: SheetVisibility,
    sink: &mut dyn RawSink,
    cancel: &CancelToken,
) -> Result<u64, IngestError> {
    let hidden = meta.hidden_meta(zip, name)?;
    let merged: Vec<acc_model::Region> = workbook
        .merge_cells_by_sheet_name(name)
        .map_err(|e| IngestError::TruncatedOrCorrupt(format!("merged cells: {e}")))?
        .iter()
        .filter_map(region_from_dims)
        .collect();
    let styles = workbook.worksheet_style(name).ok();
    sink.start_sheet(SheetMeta {
        name: name.to_string(),
        visibility,
        hidden_rows: hidden.hidden_rows,
        hidden_cols: hidden.hidden_cols,
        merged,
    })?;
    let mut reader = workbook
        .worksheet_cells_reader(name)
        .map_err(|e| IngestError::TruncatedOrCorrupt(format!("sheet reader: {e}")))?;
    let mut count: u64 = 0;
    loop {
        if cancel.is_cancelled() {
            return Err(IngestError::Cancelled);
        }
        match reader.next_cell_with_formula() {
            Ok(Some(cell)) => {
                let value = raw_from_dataref(cell.value);
                let formula = cell.formula.map(|text| {
                    let cached = if matches!(value, RawValue::Empty) {
                        CachedState::Absent
                    } else {
                        CachedState::Present
                    };
                    Formula {
                        text: text.into_boxed_str(),
                        cached,
                    }
                });
                let number_format = styles.as_ref().and_then(|sr| {
                    sr.get(cell.pos)
                        .and_then(|style| style.number_format.as_ref())
                        .map(|nf| nf.format_code.clone())
                });
                if matches!(value, RawValue::Empty) && formula.is_none() {
                    continue;
                }
                sink.cell(RawCell {
                    row: cell.pos.0,
                    col: u16::try_from(cell.pos.1).unwrap_or(u16::MAX),
                    value,
                    formula,
                    number_format,
                })?;
                count += 1;
            }
            Ok(None) => break,
            Err(e) => return Err(IngestError::TruncatedOrCorrupt(format!("sheet cell: {e}"))),
        }
    }
    sink.end_sheet()?;
    Ok(count)
}

fn map_xls_error(err: XlsError) -> IngestError {
    match err {
        XlsError::Password => IngestError::Encrypted,
        other => IngestError::TruncatedOrCorrupt(format!("xls: {other}")),
    }
}

impl WorkbookReader for LegacyReader {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            formats: vec![SourceFormat::Xls],
            hidden_rows_cols: false,
            formulas: true,
            styles: false,
        }
    }

    fn read(
        &self,
        src: &StoredSource,
        sink: &mut dyn RawSink,
        cancel: &CancelToken,
    ) -> Result<ParseReport, IngestError> {
        verify_stored_source(src)?;
        let path = &src.stored_path;
        let file = File::open(path).map_err(|e| IngestError::Unreadable(format!("open: {e}")))?;
        let mut workbook: Xls<_> = Xls::new(BufReader::new(file)).map_err(map_xls_error)?;
        let date_1904 = workbook.has_1904_epoch();
        let sheets: Vec<(String, SheetVisibility)> = workbook
            .sheets_metadata()
            .iter()
            .map(|s| (s.name.clone(), visibility_from_calamine(s.visible)))
            .collect();
        let mut reports = Vec::new();
        for (name, visibility) in sheets {
            if cancel.is_cancelled() {
                return Err(IngestError::Cancelled);
            }
            let result = (|| -> Result<u64, IngestError> {
                let range = workbook.worksheet_range(&name).map_err(map_xls_error)?;
                let formulas = workbook.worksheet_formula(&name).ok();
                let merged: Vec<acc_model::Region> = workbook
                    .merge_cells_by_sheet_name(&name)
                    .map(|list| list.iter().filter_map(region_from_dims).collect())
                    .unwrap_or_default();
                sink.start_sheet(SheetMeta {
                    name: name.clone(),
                    visibility,
                    hidden_rows: Vec::new(),
                    hidden_cols: Vec::new(),
                    merged,
                })?;
                let (row0, col0) = range.start().map_or((0, 0), |p| (p.0, p.1));
                let (frow0, fcol0) = formulas
                    .as_ref()
                    .and_then(|r| r.start())
                    .map_or((0, 0), |p| (p.0, p.1));
                let mut count = 0u64;
                for (r, c, value) in range.used_cells() {
                    if cancel.is_cancelled() {
                        return Err(IngestError::Cancelled);
                    }
                    let abs_row = r.saturating_add(usize::try_from(row0).unwrap_or(0));
                    let abs_col = c.saturating_add(usize::try_from(col0).unwrap_or(0));
                    let raw_value = raw_from_data(value);
                    let formula_text = formulas.as_ref().and_then(|fr| {
                        let rr = abs_row.checked_sub(usize::try_from(frow0).ok()?)?;
                        let cc = abs_col.checked_sub(usize::try_from(fcol0).ok()?)?;
                        let text = fr.get_value((u32::try_from(rr).ok()?, u32::try_from(cc).ok()?));
                        text.filter(|t| !t.is_empty()).cloned()
                    });
                    let formula = formula_text.map(|text| {
                        let cached = if matches!(raw_value, RawValue::Empty) {
                            CachedState::Absent
                        } else {
                            CachedState::Present
                        };
                        Formula {
                            text: text.into_boxed_str(),
                            cached,
                        }
                    });
                    sink.cell(RawCell {
                        row: u32::try_from(abs_row).unwrap_or(u32::MAX),
                        col: u16::try_from(abs_col).unwrap_or(u16::MAX),
                        value: raw_value,
                        formula,
                        number_format: None,
                    })?;
                    count += 1;
                }
                sink.end_sheet()?;
                Ok(count)
            })();
            match result {
                Ok(cells) => reports.push(SheetReport {
                    name,
                    status: SheetStatus::Ok,
                    cells,
                    error_code: None,
                }),
                Err(err) => {
                    sink.sheet_failed(&name, &err);
                    reports.push(SheetReport {
                        name,
                        status: SheetStatus::Failed,
                        cells: 0,
                        error_code: Some(err.code()),
                    });
                }
            }
        }
        let incomplete = reports.iter().any(|r| r.status == SheetStatus::Failed);
        let caps = self.capabilities();
        let mut warnings = Vec::new();
        if !caps.hidden_rows_cols {
            warnings.push(CapabilityWarning::HiddenRowsColumnsUnavailable);
        }
        if !caps.styles {
            warnings.push(CapabilityWarning::StylesUnavailable);
        }
        Ok(ParseReport {
            sheets: reports,
            incomplete,
            date_1904,
            warnings,
        })
    }
}

pub fn date_for_cell(serial: f64, is_1904: bool) -> Result<(i32, u32, u32), &'static str> {
    let parts = serial_to_date(serial, is_1904)?;
    Ok((parts.year, parts.month, parts.day))
}
