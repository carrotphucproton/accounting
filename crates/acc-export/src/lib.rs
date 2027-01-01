//! Export planning and verified xlsx writing.
//!
//! Public contracts are described in `MODULE_CONTRACTS.md`. This crate only
//! depends on `acc-model`; verification re-reads the workbook with calamine.

#![forbid(unsafe_code)]

mod error;

use acc_model::{CancelToken, Normalized, Sha256, Sha256Hasher};
use calamine::{Data, Reader, open_workbook_auto};
use rust_decimal::Decimal;
use rust_xlsxwriter::{Workbook, Worksheet};
use std::collections::BTreeSet;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub use error::ExportError;

pub const EXP_7001: &str = "EXP-7001";
pub const EXP_7002: &str = "EXP-7002";
pub const EXP_7003: &str = "EXP-7003";
pub const EXP_7004: &str = "EXP-7004";

const MAX_CELL_TEXT: usize = 32_767;
const MAX_DATA_ROWS: usize = 1_048_575;
const INVALID_MARKER: &str = "[invalid]";

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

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
    pub data_revision: Option<u64>,
    pub decision_seq: Option<u64>,
    pub protected_paths: Vec<PathBuf>,
    pub protected_hashes: Vec<Sha256>,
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
    pub data_revision: Option<u64>,
    pub decision_seq: Option<u64>,
    pub protected_paths: Vec<PathBuf>,
    pub protected_hashes: Vec<Sha256>,
    binding: Sha256,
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
    pub digest: Sha256,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportManifest {
    pub path: PathBuf,
    pub sheets: Vec<SheetManifest>,
    pub losses: Vec<String>,
    pub file_hash: Sha256,
}

/// Build and validate an export plan from typed data.
///
/// Text over the Excel cell limit fails with `EXP-7003` and names the cell
/// coordinates without including the cell value. Sheets above the Excel row
/// limit are split into deterministic numbered sheets.
pub fn plan(data: &ExportData, opts: &ExportOptions) -> Result<ExportPlan, ExportError> {
    if data.sheets.is_empty() {
        return Err(ExportError::new(EXP_7003, "export has no sheets"));
    }
    let mut seen = BTreeSet::new();
    let mut sheets = Vec::new();
    let mut losses = Vec::new();
    for sheet in &data.sheets {
        validate_sheet_name(&sheet.name)?;
        if sheet.columns.is_empty() {
            return Err(ExportError::new(
                EXP_7003,
                format!("sheet {} has no columns", sheet.name),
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
        let chunks = if sheet.rows.is_empty() {
            vec![sheet.rows.as_slice()]
        } else {
            sheet.rows.chunks(MAX_DATA_ROWS).collect::<Vec<_>>()
        };
        for (part_index, chunk) in chunks.into_iter().enumerate() {
            let planned_name = if part_index == 0 {
                sheet.name.clone()
            } else {
                split_sheet_name(&sheet.name, part_index + 1)
            };
            validate_sheet_name(&planned_name)?;
            if !seen.insert(planned_name.to_lowercase()) {
                return Err(ExportError::new(
                    EXP_7003,
                    format!("duplicate sheet name: {planned_name}"),
                ));
            }
            for (row_index, row) in chunk.iter().enumerate() {
                if row.len() != sheet.columns.len() {
                    return Err(ExportError::new(
                        EXP_7003,
                        format!(
                            "sheet {} row {} has {} cells, expected {}",
                            planned_name,
                            row_index + 1,
                            row.len(),
                            sheet.columns.len()
                        ),
                    ));
                }
                for (column_index, cell) in row.iter().enumerate() {
                    check_cell(&planned_name, row_index + 1, column_index, cell)?;
                    if number_exceeds_text_fidelity(cell) {
                        losses.push(format!(
                            "{}!R{}C{} kept as text to preserve precision",
                            planned_name,
                            row_index + 2,
                            column_index + 1
                        ));
                    }
                    if matches!(cell, Normalized::Invalid(_)) {
                        losses.push(format!(
                            "{}!R{}C{} invalid value exported as text marker",
                            planned_name,
                            row_index + 2,
                            column_index + 1
                        ));
                    }
                }
            }
            sheets.push(PlannedSheet {
                name: planned_name,
                headers: headers.clone(),
                rows: chunk.to_vec(),
            });
        }
    }
    let binding = data_binding(data, opts);
    Ok(ExportPlan {
        sheets,
        losses,
        data_revision: opts.data_revision,
        decision_seq: opts.decision_seq,
        protected_paths: opts.protected_paths.clone(),
        protected_hashes: opts.protected_hashes.clone(),
        binding,
    })
}

/// Re-check that a previously produced plan still matches the current data and
/// revision/decision binding. Callers use this before starting an export.
pub fn check_plan_current(
    plan: &ExportPlan,
    data: &ExportData,
    opts: &ExportOptions,
) -> Result<(), ExportError> {
    if plan.binding != data_binding(data, opts)
        || plan.data_revision != opts.data_revision
        || plan.decision_seq != opts.decision_seq
    {
        return Err(ExportError::new(
            EXP_7004,
            "export plan is stale; data or decisions changed",
        ));
    }
    Ok(())
}

fn data_binding(data: &ExportData, opts: &ExportOptions) -> Sha256 {
    let mut buf = Vec::new();
    push_field(&mut buf, b"export-plan-v1");
    push_opt_u64(&mut buf, opts.data_revision);
    push_opt_u64(&mut buf, opts.decision_seq);
    if let Some(scope) = &opts.included_scope {
        push_field(&mut buf, scope.as_bytes());
    } else {
        push_field(&mut buf, b"");
    }
    push_usize(&mut buf, data.sheets.len());
    for sheet in &data.sheets {
        push_field(&mut buf, sheet.name.as_bytes());
        push_usize(&mut buf, sheet.columns.len());
        for column in &sheet.columns {
            push_field(&mut buf, column.header.as_bytes());
        }
        push_usize(&mut buf, sheet.rows.len());
        for row in &sheet.rows {
            push_usize(&mut buf, row.len());
            for cell in row {
                push_cell(&mut buf, cell);
            }
        }
    }
    Sha256::digest(&buf)
}

fn push_usize(buf: &mut Vec<u8>, value: usize) {
    buf.extend_from_slice(value.to_string().as_bytes());
    buf.push(b';');
}

fn push_opt_u64(buf: &mut Vec<u8>, value: Option<u64>) {
    match value {
        Some(value) => buf.extend_from_slice(format!("{value}").as_bytes()),
        None => buf.push(b'-'),
    }
    buf.push(b';');
}

fn push_field(buf: &mut Vec<u8>, value: &[u8]) {
    buf.extend_from_slice(value.len().to_string().as_bytes());
    buf.push(b':');
    buf.extend_from_slice(value);
    buf.push(b';');
}

fn push_cell(buf: &mut Vec<u8>, cell: &Normalized) {
    match cell {
        Normalized::Missing => push_field(buf, b"missing"),
        Normalized::Text(text) => {
            buf.push(b'T');
            push_field(buf, text.as_bytes());
        }
        Normalized::Code(text) => {
            buf.push(b'C');
            push_field(buf, text.as_bytes());
        }
        Normalized::Integer(value) => push_field(buf, value.to_string().as_bytes()),
        Normalized::Decimal(value) => push_field(buf, value.normalize().to_string().as_bytes()),
        Normalized::Money { amount, currency } => {
            if let Some(currency) = currency {
                buf.push(b'M');
                push_field(buf, currency.0.as_bytes());
            } else {
                buf.push(b'm');
            }
            push_field(buf, amount.normalize().to_string().as_bytes());
        }
        Normalized::Date(value) => push_field(buf, value.to_string().as_bytes()),
        Normalized::DateTime(value) => push_field(buf, value.to_string().as_bytes()),
        Normalized::Bool(value) => buf.push(if *value { b'1' } else { b'0' }),
        Normalized::Invalid(reason) => {
            push_field(buf, format!("invalid:{reason:?}").as_bytes());
        }
    }
}

fn split_sheet_name(base: &str, part: usize) -> String {
    let suffix = format!(" ({part})");
    let suffix_units = utf16_len(&suffix);
    let limit = 31usize.saturating_sub(suffix_units);
    let mut out = String::new();
    let mut units = 0;
    for ch in base.chars() {
        let width = ch.len_utf16();
        if units + width > limit {
            break;
        }
        out.push(ch);
        units += width;
    }
    out.push_str(&suffix);
    out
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
/// The file is written to a temporary sibling, reopened and verified with
/// calamine, then atomically renamed. On any failure the temporary file is
/// removed and the destination either does not exist or is unchanged.
pub fn write_verified(
    plan: &ExportPlan,
    dest: &Destination,
    cancel: &CancelToken,
) -> Result<ExportManifest, ExportError> {
    ensure_destination_allowed(plan, dest)?;
    if cancel.is_cancelled() {
        return Err(ExportError::new(EXP_7001, "export cancelled"));
    }
    if let Some(parent) = dest.path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| ExportError::new(EXP_7001, e.to_string()))?;
    }
    let temp_path = temp_path_for(&dest.path)?;
    let write_result = write_workbook_file(plan, &temp_path, cancel);
    if let Err(err) = write_result {
        let _ = std::fs::remove_file(&temp_path);
        return Err(err);
    }
    let sheet_manifests = match verify_workbook(&temp_path, plan) {
        Ok(manifests) => manifests,
        Err(err) => {
            let _ = std::fs::remove_file(&temp_path);
            return Err(err);
        }
    };
    let file_hash = match file_sha256(&temp_path) {
        Ok(hash) => hash,
        Err(err) => {
            let _ = std::fs::remove_file(&temp_path);
            return Err(err);
        }
    };
    if let Err(err) = std::fs::rename(&temp_path, &dest.path) {
        let _ = std::fs::remove_file(&temp_path);
        return Err(ExportError::new(EXP_7001, err.to_string()));
    }
    Ok(ExportManifest {
        path: dest.path.clone(),
        sheets: sheet_manifests,
        losses: plan.losses.clone(),
        file_hash,
    })
}

fn ensure_destination_allowed(plan: &ExportPlan, dest: &Destination) -> Result<(), ExportError> {
    let dest_path = normalize_path(&dest.path);
    for protected in &plan.protected_paths {
        if normalize_path(protected) == dest_path {
            return Err(ExportError::new(
                EXP_7001,
                "destination is a protected source file",
            ));
        }
    }
    if dest.path.exists()
        && let Ok(hash) = file_sha256(&dest.path)
        && plan.protected_hashes.contains(&hash)
    {
        return Err(ExportError::new(
            EXP_7001,
            "destination matches a protected source hash",
        ));
    }
    Ok(())
}

fn strip_verbatim(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        let text = path.to_string_lossy();
        if let Some(rest) = text.strip_prefix(r"\\?\") {
            return PathBuf::from(rest);
        }
    }
    path
}

fn normalize_path(path: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|dir| dir.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    };
    let mut current = absolute.as_path();
    let mut suffix: Vec<std::ffi::OsString> = Vec::new();
    loop {
        if let Ok(canonical) = std::fs::canonicalize(current) {
            let mut out = strip_verbatim(canonical);
            for part in suffix.iter().rev() {
                out.push(part);
            }
            return out;
        }
        let Some(name) = current.file_name() else {
            return absolute;
        };
        suffix.push(name.to_os_string());
        let Some(parent) = current.parent() else {
            return absolute;
        };
        current = parent;
    }
}

fn temp_path_for(dest: &Path) -> Result<PathBuf, ExportError> {
    let name = dest
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or_else(|| ExportError::new(EXP_7001, "destination has no file name"))?;
    let count = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let temp_name = format!(".{name}.{}.{count}.tmp.xlsx", std::process::id());
    Ok(dest.with_file_name(temp_name))
}

fn write_workbook_file(
    plan: &ExportPlan,
    path: &Path,
    cancel: &CancelToken,
) -> Result<(), ExportError> {
    let mut workbook = Workbook::new();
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
    }
    workbook
        .save(path)
        .map_err(|e| ExportError::new(EXP_7001, e.to_string()))
}

fn verify_workbook(path: &Path, plan: &ExportPlan) -> Result<Vec<SheetManifest>, ExportError> {
    let mut workbook = open_workbook_auto(path)
        .map_err(|e| ExportError::new(EXP_7002, format!("reopen failed: {e}")))?;
    let names = workbook.sheet_names();
    let expected_names = plan
        .sheets
        .iter()
        .map(|sheet| sheet.name.clone())
        .collect::<Vec<_>>();
    if names != expected_names {
        return Err(ExportError::new(EXP_7002, "sheet list differs from plan"));
    }
    let mut manifests = Vec::with_capacity(plan.sheets.len());
    for planned in &plan.sheets {
        let range = workbook
            .worksheet_range(&planned.name)
            .map_err(|e| ExportError::new(EXP_7002, format!("read sheet failed: {e}")))?;
        let rows = range.rows().collect::<Vec<_>>();
        let expected_rows = planned.rows.len() + 1;
        if rows.len() > expected_rows {
            return Err(ExportError::new(
                EXP_7002,
                format!(
                    "sheet {} has more rows than planned: got {}, expected at most {expected_rows}",
                    planned.name,
                    rows.len()
                ),
            ));
        }
        let header_row = rows
            .first()
            .ok_or_else(|| ExportError::new(EXP_7002, "header row missing"))?;
        for (column_index, header) in planned.headers.iter().enumerate() {
            let actual = header_row.get(column_index);
            if !matches!(actual, Some(Data::String(value)) if value == header) {
                return Err(ExportError::new(
                    EXP_7002,
                    format!(
                        "sheet {} header column {} differs",
                        planned.name,
                        column_index + 1
                    ),
                ));
            }
        }
        let mut hasher = Sha256Hasher::new();
        hasher.update(b"header;");
        for header in &planned.headers {
            update_string_hash(&mut hasher, header);
        }
        for (row_index, expected) in planned.rows.iter().enumerate() {
            let actual_row = rows.get(row_index + 1);
            hasher.update(b"row;");
            for (column_index, cell) in expected.iter().enumerate() {
                let actual = actual_row.and_then(|row| row.get(column_index));
                if !cell_matches(cell, actual) {
                    return Err(ExportError::new(
                        EXP_7002,
                        format!(
                            "sheet {} row {} column {} differs after reopen",
                            planned.name,
                            row_index + 2,
                            column_index + 1
                        ),
                    ));
                }
                update_data_hash(&mut hasher, actual);
            }
        }
        let rows = u64::try_from(expected_rows)
            .map_err(|_| ExportError::new(EXP_7002, "row count overflow"))?;
        let columns = u64::try_from(planned.headers.len())
            .map_err(|_| ExportError::new(EXP_7002, "column count overflow"))?;
        manifests.push(SheetManifest {
            name: planned.name.clone(),
            rows,
            columns,
            digest: hasher.finish(),
        });
    }
    Ok(manifests)
}

fn update_string_hash(hasher: &mut Sha256Hasher, value: &str) {
    hasher.update(value.len().to_string().as_bytes());
    hasher.update(b":");
    hasher.update(value.as_bytes());
    hasher.update(b";");
}

fn update_data_hash(hasher: &mut Sha256Hasher, actual: Option<&Data>) {
    match actual {
        None | Some(Data::Empty) => hasher.update(b"E;"),
        Some(Data::String(value)) => {
            hasher.update(b"S;");
            update_string_hash(hasher, value);
        }
        Some(Data::Float(value)) => {
            hasher.update(b"N;");
            hasher.update(&value.to_bits().to_le_bytes());
        }
        Some(Data::Int(value)) => {
            hasher.update(b"I;");
            hasher.update(&value.to_le_bytes());
        }
        Some(Data::Bool(value)) => {
            hasher.update(b"B;");
            hasher.update(&[u8::from(*value)]);
        }
        Some(Data::DateTime(value)) => {
            hasher.update(b"D;");
            hasher.update(value.as_f64().to_bits().to_le_bytes().as_slice());
        }
        Some(Data::DateTimeIso(value)) => {
            hasher.update(b"T;");
            update_string_hash(hasher, value);
        }
        Some(Data::DurationIso(value)) => {
            hasher.update(b"U;");
            update_string_hash(hasher, value);
        }
        Some(Data::Error(value)) => {
            hasher.update(b"X;");
            update_string_hash(hasher, &format!("{value:?}"));
        }
    }
}

fn cell_matches(expected: &Normalized, actual: Option<&Data>) -> bool {
    match expected {
        Normalized::Missing => matches!(actual, None | Some(Data::Empty)),
        Normalized::Text(text) | Normalized::Code(text) => {
            matches!(actual, Some(Data::String(value)) if value.as_str() == text.as_ref())
        }
        Normalized::Bool(value) => matches!(actual, Some(Data::Bool(actual)) if actual == value),
        Normalized::Integer(value) => {
            if integer_significant_digits(*value) <= 15 {
                value
                    .to_string()
                    .parse::<f64>()
                    .is_ok_and(|number| numeric_matches(actual, number))
            } else {
                matches!(actual, Some(Data::String(text)) if text.as_str() == value.to_string())
            }
        }
        Normalized::Decimal(value) => decimal_matches(value, actual),
        Normalized::Money { amount, .. } => decimal_matches(amount, actual),
        Normalized::Date(value) => {
            matches!(actual, Some(Data::String(text)) if text.as_str() == value.to_string())
        }
        Normalized::DateTime(value) => {
            matches!(actual, Some(Data::String(text)) if text.as_str() == value.to_string())
        }
        Normalized::Invalid(_) => {
            matches!(actual, Some(Data::String(text)) if text.as_str() == INVALID_MARKER)
        }
    }
}

fn decimal_matches(value: &Decimal, actual: Option<&Data>) -> bool {
    if decimal_significant_digits(value) <= 15 {
        value
            .to_string()
            .parse::<f64>()
            .is_ok_and(|number| numeric_matches(actual, number))
    } else {
        matches!(
            actual,
            Some(Data::String(text)) if text.as_str() == value.normalize().to_string()
        )
    }
}

fn numeric_matches(actual: Option<&Data>, expected: f64) -> bool {
    match actual {
        Some(Data::Float(value)) => value.to_bits() == expected.to_bits(),
        Some(Data::Int(value)) => value
            .to_string()
            .parse::<f64>()
            .is_ok_and(|number| number.to_bits() == expected.to_bits()),
        _ => false,
    }
}

fn file_sha256(path: &Path) -> Result<Sha256, ExportError> {
    let mut file = File::open(path).map_err(|e| ExportError::new(EXP_7001, e.to_string()))?;
    let mut hasher = Sha256Hasher::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|e| ExportError::new(EXP_7001, e.to_string()))?;
        if read == 0 {
            break;
        }
        let chunk = buffer
            .get(..read)
            .ok_or_else(|| ExportError::new(EXP_7001, "short read buffer"))?;
        hasher.update(chunk);
    }
    Ok(hasher.finish())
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
                    .write_string(row_number, column, INVALID_MARKER)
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
