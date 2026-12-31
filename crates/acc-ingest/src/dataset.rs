use crate::dates::serial_to_date;
use acc_model::{
    CellMetadata, Column, ColumnData, ColumnId, ColumnValues, Dataset, FormatId, InvalidReason,
    LogicalType, ModelError, RawCell, RawSheet, RawValue, RowAccounting, RowClass, Sha256,
    TableSpec,
};
use chrono::{NaiveDate, NaiveDateTime};
use rust_decimal::Decimal;
use std::collections::BTreeMap;
use std::str::FromStr;

fn format_id(format: &str) -> FormatId {
    let digest = Sha256::digest(format.as_bytes());
    let bytes: [u8; 4] = match digest.0.get(0..4) {
        Some(slice) => {
            let mut b = [0u8; 4];
            b.copy_from_slice(slice);
            b
        }
        None => [0; 4],
    };
    FormatId(u32::from_le_bytes(bytes))
}

fn zero_padded_number(value: f64, format: Option<&str>) -> Option<String> {
    if !value.is_finite() || value < 0.0 {
        return None;
    }
    let format = format?;
    let core = format.split(';').next()?.trim();
    if core.is_empty() || !core.chars().all(|c| c == '0') {
        return None;
    }
    let text = value.to_string();
    if text.contains('.') || text.contains('e') || text.contains('E') {
        return None;
    }
    let width = core.len();
    Some(format!("{text:0>width$}"))
}

fn raw_text(value: &RawValue) -> Option<Box<str>> {
    match value {
        RawValue::Text(s) => Some(s.clone()),
        RawValue::Number(n) => Some(n.to_string().into()),
        RawValue::Bool(b) => Some(if *b { "TRUE" } else { "FALSE" }.into()),
        RawValue::IsoDateTime(s) => Some(s.clone()),
        RawValue::Unknown(s) => Some(s.clone()),
        RawValue::Empty | RawValue::DateSerial(_) | RawValue::Error(_) => None,
    }
}

fn code_text(cell: &RawCell) -> Option<Box<str>> {
    match &cell.value {
        RawValue::Text(s) => Some(s.clone()),
        RawValue::Number(n) => zero_padded_number(*n, cell.number_format.as_deref())
            .map(Into::into)
            .or_else(|| Some(n.to_string().into())),
        RawValue::Unknown(s) => Some(s.clone()),
        _ => None,
    }
}

fn integer_value(value: &RawValue) -> Option<i64> {
    let RawValue::Number(n) = value else {
        return None;
    };
    if !n.is_finite() {
        return None;
    }
    let text = n.to_string();
    if text.contains('.') || text.contains('e') || text.contains('E') {
        return None;
    }
    text.parse::<i64>().ok()
}

fn decimal_value(value: &RawValue) -> Option<Decimal> {
    let RawValue::Number(n) = value else {
        return None;
    };
    if !n.is_finite() {
        return None;
    }
    Decimal::from_str(&n.to_string()).ok()
}

fn date_value(value: &RawValue, date_1904: bool) -> Option<NaiveDate> {
    let RawValue::DateSerial(serial) = value else {
        return None;
    };
    let parts = serial_to_date(*serial, date_1904).ok()?;
    NaiveDate::from_ymd_opt(parts.year, parts.month, parts.day)
}

fn datetime_value(value: &RawValue, date_1904: bool) -> Option<NaiveDateTime> {
    match value {
        RawValue::IsoDateTime(s) => NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").ok(),
        other => date_value(other, date_1904).and_then(|d| d.and_hms_opt(0, 0, 0)),
    }
}

#[derive(Clone)]
enum ParsedCell {
    Text(Option<Box<str>>),
    Code(Option<Box<str>>),
    Integer(Option<i64>),
    Decimal(Option<Decimal>),
    Money(Option<Decimal>),
    Date(Option<NaiveDate>),
    DateTime(Option<NaiveDateTime>),
    Bool(Option<bool>),
}

fn parse_cell(logical: LogicalType, cell: Option<&RawCell>, date_1904: bool) -> ParsedCell {
    let Some(cell) = cell else {
        return match logical {
            LogicalType::Text => ParsedCell::Text(None),
            LogicalType::Code => ParsedCell::Code(None),
            LogicalType::Integer => ParsedCell::Integer(None),
            LogicalType::Decimal => ParsedCell::Decimal(None),
            LogicalType::Money => ParsedCell::Money(None),
            LogicalType::Date => ParsedCell::Date(None),
            LogicalType::DateTime => ParsedCell::DateTime(None),
            LogicalType::Bool => ParsedCell::Bool(None),
        };
    };
    match logical {
        LogicalType::Text => ParsedCell::Text(raw_text(&cell.value)),
        LogicalType::Code => ParsedCell::Code(code_text(cell)),
        LogicalType::Integer => ParsedCell::Integer(integer_value(&cell.value)),
        LogicalType::Decimal => ParsedCell::Decimal(decimal_value(&cell.value)),
        LogicalType::Money => ParsedCell::Money(decimal_value(&cell.value)),
        LogicalType::Date => ParsedCell::Date(date_value(&cell.value, date_1904)),
        LogicalType::DateTime => ParsedCell::DateTime(datetime_value(&cell.value, date_1904)),
        LogicalType::Bool => ParsedCell::Bool(match &cell.value {
            RawValue::Bool(b) => Some(*b),
            _ => None,
        }),
    }
}

fn parsed_is_none(cell: &ParsedCell) -> bool {
    match cell {
        ParsedCell::Text(v) | ParsedCell::Code(v) => v.is_none(),
        ParsedCell::Integer(v) => v.is_none(),
        ParsedCell::Decimal(v) | ParsedCell::Money(v) => v.is_none(),
        ParsedCell::Date(v) => v.is_none(),
        ParsedCell::DateTime(v) => v.is_none(),
        ParsedCell::Bool(v) => v.is_none(),
    }
}

fn class_for_row(row: u32, spec: &TableSpec, row_has_cell: bool) -> RowClass {
    if row == spec.header_row {
        RowClass::Header
    } else if spec.total_rows.contains(&row) {
        RowClass::TotalRow
    } else if row < spec.data_start_row {
        RowClass::Title
    } else if row_has_cell {
        RowClass::Data
    } else {
        RowClass::Blank
    }
}

fn cell_meta(cell: &RawCell) -> CellMetadata {
    CellMetadata {
        raw: Some(cell.value.clone()),
        formula: cell.formula.clone(),
        number_format: cell.number_format.as_deref().map(format_id),
        invalid: None,
    }
}

fn invalid_reason(
    logical: LogicalType,
    cell: Option<&RawCell>,
    date_1904: bool,
) -> Option<InvalidReason> {
    let cell = cell?;
    match &cell.value {
        RawValue::Empty => Some(InvalidReason::MissingValue),
        RawValue::Error(_) => Some(InvalidReason::FormulaError),
        RawValue::DateSerial(serial)
            if logical == LogicalType::Date || logical == LogicalType::DateTime =>
        {
            if !date_1904 && *serial >= 59.5 && *serial < 60.5 {
                Some(InvalidReason::Series60)
            } else {
                Some(InvalidReason::OutOfRange)
            }
        }
        _ => {
            let _ = logical;
            Some(InvalidReason::NotParseable)
        }
    }
}

/// Build a typed dataset from a raw sheet and a user-confirmed table spec.
pub fn build_dataset(
    raw: &RawSheet,
    spec: &TableSpec,
) -> Result<(Dataset, RowAccounting), ModelError> {
    let region = spec.region;
    if spec.header_row < region.start_row()
        || spec.header_row > region.end_row()
        || spec.data_start_row <= spec.header_row
        || spec.data_start_row > region.end_row()
    {
        return Err(ModelError::InvalidDataset);
    }
    let mut seen_cols = BTreeMap::new();
    for column in &spec.columns {
        if column.source_col < region.start_col()
            || column.source_col > region.end_col()
            || seen_cols.insert(column.source_col, ()).is_some()
        {
            return Err(ModelError::InvalidDataset);
        }
    }
    let mut cells_by_pos: BTreeMap<(u32, u16), &RawCell> = BTreeMap::new();
    for cell in &raw.cells {
        if cell.row >= region.start_row()
            && cell.row <= region.end_row()
            && cell.col >= region.start_col()
            && cell.col <= region.end_col()
        {
            cells_by_pos.insert((cell.row, cell.col), cell);
        }
    }
    let mut row_numbers = Vec::new();
    for row in region.start_row()..=region.end_row() {
        row_numbers.push(row);
    }
    let mut source_rows = Vec::with_capacity(row_numbers.len());
    let mut row_classes = Vec::with_capacity(row_numbers.len());
    let mut accounting = RowAccounting {
        used_range_rows: u32::try_from(row_numbers.len())
            .map_err(|_| ModelError::InvalidDataset)?,
        ..RowAccounting::default()
    };
    for row in &row_numbers {
        let has_cell = cells_by_pos
            .range((*row, region.start_col())..=(*row, region.end_col()))
            .next()
            .is_some();
        let class = class_for_row(*row, spec, has_cell);
        match class {
            RowClass::Title => accounting.title += 1,
            RowClass::Header => accounting.header += 1,
            RowClass::Data => accounting.data += 1,
            RowClass::Blank => accounting.blank += 1,
            RowClass::TotalRow => accounting.total_row += 1,
            RowClass::Excluded => {}
        }
        source_rows.push(*row);
        row_classes.push(class);
    }
    if !accounting.is_complete() {
        return Err(ModelError::InvalidDataset);
    }
    let mut columns = Vec::with_capacity(spec.columns.len());
    let mut column_cells = Vec::with_capacity(spec.columns.len());
    for column_spec in &spec.columns {
        let id = ColumnId::derive(spec.dataset, column_spec.source_col);
        columns.push(Column {
            id,
            source_col: column_spec.source_col,
            header: column_spec.header.clone(),
            logical: column_spec.logical,
            norm: column_spec.norm.clone(),
        });
        let mut parsed_cells = Vec::with_capacity(row_numbers.len());
        let mut sparse = BTreeMap::new();
        for (idx, row) in row_numbers.iter().enumerate() {
            let cell = cells_by_pos.get(&(*row, column_spec.source_col)).copied();
            let class = row_classes.get(idx).copied().unwrap_or(RowClass::Blank);
            let parsed = if class == RowClass::Data {
                parse_cell(column_spec.logical, cell, spec.date_1904)
            } else {
                parse_cell(column_spec.logical, None, spec.date_1904)
            };
            if class == RowClass::Data
                && parsed_is_none(&parsed)
                && let Some(cell) = cell
            {
                let mut meta = cell_meta(cell);
                meta.invalid = invalid_reason(column_spec.logical, Some(cell), spec.date_1904);
                sparse.insert(
                    u32::try_from(idx).map_err(|_| ModelError::InvalidDataset)?,
                    meta,
                );
            }
            if let Some(cell) = cell
                && (cell.formula.is_some()
                    || matches!(cell.value, RawValue::Error(_))
                    || cell.number_format.is_some()
                    || class != RowClass::Data
                    || (column_spec.logical == LogicalType::Code
                        && matches!(cell.value, RawValue::Number(_))))
            {
                sparse
                    .entry(u32::try_from(idx).map_err(|_| ModelError::InvalidDataset)?)
                    .or_insert_with(|| cell_meta(cell));
            }
            parsed_cells.push(parsed);
        }
        let typed = match column_spec.logical {
            LogicalType::Text => ColumnValues::Text(
                parsed_cells
                    .into_iter()
                    .map(|c| match c {
                        ParsedCell::Text(v) => v,
                        _ => None,
                    })
                    .collect(),
            ),
            LogicalType::Code => ColumnValues::Code(
                parsed_cells
                    .into_iter()
                    .map(|c| match c {
                        ParsedCell::Code(v) => v,
                        _ => None,
                    })
                    .collect(),
            ),
            LogicalType::Integer => ColumnValues::Integer(
                parsed_cells
                    .into_iter()
                    .map(|c| match c {
                        ParsedCell::Integer(v) => v,
                        _ => None,
                    })
                    .collect(),
            ),
            LogicalType::Decimal => ColumnValues::Decimal(
                parsed_cells
                    .into_iter()
                    .map(|c| match c {
                        ParsedCell::Decimal(v) => v,
                        _ => None,
                    })
                    .collect(),
            ),
            LogicalType::Money => ColumnValues::Money(
                parsed_cells
                    .into_iter()
                    .map(|c| match c {
                        ParsedCell::Money(v) => v,
                        _ => None,
                    })
                    .collect(),
            ),
            LogicalType::Date => ColumnValues::Date(
                parsed_cells
                    .into_iter()
                    .map(|c| match c {
                        ParsedCell::Date(v) => v,
                        _ => None,
                    })
                    .collect(),
            ),
            LogicalType::DateTime => ColumnValues::DateTime(
                parsed_cells
                    .into_iter()
                    .map(|c| match c {
                        ParsedCell::DateTime(v) => v,
                        _ => None,
                    })
                    .collect(),
            ),
            LogicalType::Bool => ColumnValues::Bool(
                parsed_cells
                    .into_iter()
                    .map(|c| match c {
                        ParsedCell::Bool(v) => v,
                        _ => None,
                    })
                    .collect(),
            ),
        };
        column_cells.push(ColumnData {
            values: typed,
            sparse,
        });
    }
    let dataset = Dataset {
        id: spec.dataset,
        sheet: spec.sheet,
        region,
        columns,
        source_rows,
        row_classes,
        cells: column_cells,
        base_hash: Sha256([0u8; 32]),
    }
    .with_base_hash();
    Ok((dataset, accounting))
}
