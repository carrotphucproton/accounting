//! Export planning and verified xlsx writing.
//!
//! Public contracts are described in `MODULE_CONTRACTS.md`. This crate only
//! depends on `acc-model`; verification re-reads the workbook with calamine in
//! P5.2.

#![forbid(unsafe_code)]

mod error;

use acc_model::{CancelToken, Normalized};
use rust_decimal::Decimal;
use rust_xlsxwriter::{Workbook, Worksheet};
use std::collections::BTreeSet;
use std::path::PathBuf;

pub use error::ExportError;

pub const EXP_7001: &str = "EXP-7001";
pub const EXP_7002: &str = "EXP-7002";
pub const EXP_7003: &str = "EXP-7003";
pub const EXP_7004: &str = "EXP-7004";

const MAX_CELL_TEXT: usize = 32_767;
const MAX_DATA_ROWS: usize = 1_048_575;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportColumn {
    pub header: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExportSheet {
    pub name: String,
    pub columns: Vec<ExportColumn>,
    pub rows: Vec<Vec<Normalized>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExportData {
    pub sheets: Vec<ExportSheet>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ExportOptions {
    pub included_scope: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlannedSheet {
    pub name: String,
    pub headers: Vec<String>,
    pub rows: Vec<Vec<Normalized>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExportPlan {
    pub sheets: Vec<PlannedSheet>,
    pub losses: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Destination {
    pub path: PathBuf,
}

impl Destination {
    #[must_use]
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SheetManifest {
    pub name: String,
    pub rows: u64,
    pub columns: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportManifest {
    pub path: PathBuf,
    pub sheets: Vec<SheetManifest>,
    pub losses: Vec<String>,
}

/// Build and validate an export plan from typed data.
///
/// Text over the Excel cell limit fails with `EXP-7003` and names the cell
/// coordinates without including the cell value.
pub fn plan(data: &ExportData, _opts: &ExportOptions) -> Result<ExportPlan, ExportError> {
    if data.sheets.is_empty() {
        return Err(ExportError::new(EXP_7003, "export has no sheets"));
    }
    let mut seen = BTreeSet::new();
    let mut sheets = Vec::with_capacity(data.sheets.len());
    let mut losses = Vec::new();
    for sheet in &data.sheets {
        validate_sheet_name(&sheet.name)?;
        if !seen.insert(sheet.name.to_lowercase()) {
            return Err(ExportError::new(
                EXP_7003,
                format!("duplicate sheet name: {}", sheet.name),
            ));
        }
        if sheet.columns.is_empty() {
            return Err(ExportError::new(
                EXP_7003,
                format!("sheet {} has no columns", sheet.name),
            ));
        }
        if sheet.rows.len() > MAX_DATA_ROWS {
            return Err(ExportError::new(
                EXP_7003,
                format!("sheet {} exceeds row limit", sheet.name),
            ));
        }
        let headers = sheet
            .columns
            .iter()
            .map(|c| c.header.clone())
            .collect::<Vec<_>>();
        for (column_index, header) in headers.iter().enumerate() {
            check_text(&sheet.name, 0, column_index, header)?;
        }
        for (row_index, row) in sheet.rows.iter().enumerate() {
            if row.len() != sheet.columns.len() {
                return Err(ExportError::new(
                    EXP_7003,
                    format!(
                        "sheet {} row {} has {} cells, expected {}",
                        sheet.name,
                        row_index + 1,
                        row.len(),
                        sheet.columns.len()
                    ),
                ));
            }
            for (column_index, cell) in row.iter().enumerate() {
                check_cell(&sheet.name, row_index + 1, column_index, cell)?;
                if number_exceeds_text_fidelity(cell) {
                    losses.push(format!(
                        "{}!R{}C{} kept as text to preserve precision",
                        sheet.name,
                        row_index + 2,
                        column_index + 1
                    ));
                }
                if matches!(cell, Normalized::Invalid(_)) {
                    losses.push(format!(
                        "{}!R{}C{} invalid value exported as text marker",
                        sheet.name,
                        row_index + 2,
                        column_index + 1
                    ));
                }
            }
        }
        sheets.push(PlannedSheet {
            name: sheet.name.clone(),
            headers,
            rows: sheet.rows.clone(),
        });
    }
    Ok(ExportPlan { sheets, losses })
}

fn validate_sheet_name(name: &str) -> Result<(), ExportError> {
    let units = name.encode_utf16().count();
    if !(1..=31).contains(&units) {
        return Err(ExportError::new(
            EXP_7003,
            format!("sheet name must be 1..=31 UTF-16 code units, got {units}"),
        ));
    }
    if name
        .chars()
        .any(|c| matches!(c, '[' | ']' | ':' | '*' | '?' | '/' | '\\'))
    {
        return Err(ExportError::new(
            EXP_7003,
            "sheet name contains an Excel-forbidden character",
        ));
    }
    if name.starts_with('\'') || name.ends_with('\'') {
        return Err(ExportError::new(
            EXP_7003,
            "sheet name cannot start or end with an apostrophe",
        ));
    }
    Ok(())
}

fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

fn check_cell(
    sheet: &str,
    row: usize,
    column: usize,
    cell: &Normalized,
) -> Result<(), ExportError> {
    match cell {
        Normalized::Text(text) | Normalized::Code(text) => check_text(sheet, row, column, text),
        _ => Ok(()),
    }
}

fn check_text(sheet: &str, row: usize, column: usize, text: &str) -> Result<(), ExportError> {
    if utf16_len(text) > MAX_CELL_TEXT {
        return Err(ExportError::new(
            EXP_7003,
            format!(
                "cell {}!R{}C{} exceeds {MAX_CELL_TEXT} characters",
                sheet,
                row + 1,
                column + 1
            ),
        ));
    }
    Ok(())
}

fn significant_digits(value: &str) -> usize {
    let digits = value
        .trim_start_matches('-')
        .chars()
        .filter(char::is_ascii_digit)
        .collect::<String>();
    let trimmed = digits.trim_start_matches('0');
    if trimmed.is_empty() { 1 } else { trimmed.len() }
}

fn decimal_significant_digits(value: &Decimal) -> usize {
    significant_digits(&value.normalize().to_string())
}

fn integer_significant_digits(value: i64) -> usize {
    significant_digits(&value.to_string())
}

fn number_exceeds_text_fidelity(cell: &Normalized) -> bool {
    match cell {
        Normalized::Integer(value) => integer_significant_digits(*value) > 15,
        Normalized::Decimal(value) => decimal_significant_digits(value) > 15,
        Normalized::Money { amount, .. } => decimal_significant_digits(amount) > 15,
        _ => false,
    }
}

/// Write a validated plan to a destination and return its manifest.
///
/// All text and code values are written with `write_string`, so strings
/// beginning with `=` remain strings rather than formulas.
pub fn write_verified(
    plan: &ExportPlan,
    dest: &Destination,
    cancel: &CancelToken,
) -> Result<ExportManifest, ExportError> {
    if cancel.is_cancelled() {
        return Err(ExportError::new(EXP_7001, "export cancelled"));
    }
    let mut workbook = Workbook::new();
    let mut sheet_manifests = Vec::with_capacity(plan.sheets.len());
    for planned in &plan.sheets {
        if cancel.is_cancelled() {
            return Err(ExportError::new(EXP_7001, "export cancelled"));
        }
        let worksheet = workbook.add_worksheet();
        worksheet
            .set_name(&planned.name)
            .map_err(|e| ExportError::new(EXP_7001, e.to_string()))?;
        for (column_index, header) in planned.headers.iter().enumerate() {
            let column = u16::try_from(column_index)
                .map_err(|_| ExportError::new(EXP_7003, "column limit exceeded"))?;
            worksheet
                .write_string(0, column, header)
                .map_err(|e| ExportError::new(EXP_7001, e.to_string()))?;
        }
        for (row_index, row) in planned.rows.iter().enumerate() {
            if cancel.is_cancelled() {
                return Err(ExportError::new(EXP_7001, "export cancelled"));
            }
            let row_number = u32::try_from(row_index + 1)
                .map_err(|_| ExportError::new(EXP_7003, "row limit exceeded"))?;
            write_row(worksheet, row_number, row)?;
        }
        let rows = u64::try_from(planned.rows.len() + 1)
            .map_err(|_| ExportError::new(EXP_7003, "row count overflow"))?;
        let columns = u64::try_from(planned.headers.len())
            .map_err(|_| ExportError::new(EXP_7003, "column count overflow"))?;
        sheet_manifests.push(SheetManifest {
            name: planned.name.clone(),
            rows,
            columns,
        });
    }
    workbook
        .save(&dest.path)
        .map_err(|e| ExportError::new(EXP_7001, e.to_string()))?;
    Ok(ExportManifest {
        path: dest.path.clone(),
        sheets: sheet_manifests,
        losses: plan.losses.clone(),
    })
}

fn write_row(
    worksheet: &mut Worksheet,
    row_number: u32,
    row: &[Normalized],
) -> Result<(), ExportError> {
    for (column_index, cell) in row.iter().enumerate() {
        let column = u16::try_from(column_index)
            .map_err(|_| ExportError::new(EXP_7003, "column limit exceeded"))?;
        match cell {
            Normalized::Missing => {
                worksheet
                    .write_blank(row_number, column, &rust_xlsxwriter::Format::default())
                    .map_err(|e| ExportError::new(EXP_7001, e.to_string()))?;
            }
            Normalized::Text(text) | Normalized::Code(text) => {
                worksheet
                    .write_string(row_number, column, text.as_ref())
                    .map_err(|e| ExportError::new(EXP_7001, e.to_string()))?;
            }
            Normalized::Bool(value) => {
                worksheet
                    .write_boolean(row_number, column, *value)
                    .map_err(|e| ExportError::new(EXP_7001, e.to_string()))?;
            }
            Normalized::Integer(value) => {
                if integer_significant_digits(*value) <= 15
                    && let Ok(number) = value.to_string().parse::<f64>()
                {
                    worksheet
                        .write_number(row_number, column, number)
                        .map_err(|e| ExportError::new(EXP_7001, e.to_string()))?;
                } else {
                    worksheet
                        .write_string(row_number, column, value.to_string())
                        .map_err(|e| ExportError::new(EXP_7001, e.to_string()))?;
                }
            }
            Normalized::Decimal(value) => write_decimal(worksheet, row_number, column, value)?,
            Normalized::Money { amount, .. } => {
                write_decimal(worksheet, row_number, column, amount)?;
            }
            Normalized::Date(value) => {
                worksheet
                    .write_string(row_number, column, value.to_string())
                    .map_err(|e| ExportError::new(EXP_7001, e.to_string()))?;
            }
            Normalized::DateTime(value) => {
                worksheet
                    .write_string(row_number, column, value.to_string())
                    .map_err(|e| ExportError::new(EXP_7001, e.to_string()))?;
            }
            Normalized::Invalid(_) => {
                worksheet
                    .write_string(row_number, column, "[invalid]")
                    .map_err(|e| ExportError::new(EXP_7001, e.to_string()))?;
            }
        }
    }
    Ok(())
}

fn write_decimal(
    worksheet: &mut Worksheet,
    row_number: u32,
    column: u16,
    value: &Decimal,
) -> Result<(), ExportError> {
    if decimal_significant_digits(value) <= 15
        && let Ok(number) = value.to_string().parse::<f64>()
    {
        worksheet
            .write_number(row_number, column, number)
            .map_err(|e| ExportError::new(EXP_7001, e.to_string()))?;
    } else {
        worksheet
            .write_string(row_number, column, value.normalize().to_string())
            .map_err(|e| ExportError::new(EXP_7001, e.to_string()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
