use acc_model::{LogicalType, ProposedColumn, RawCell, RawSheet, RawValue, Region, TableProposal};
use std::collections::BTreeMap;

fn trimmed_text(cell: &RawCell) -> Option<String> {
    match &cell.value {
        RawValue::Text(s) => Some(s.trim().to_string()),
        RawValue::IsoDateTime(s) => Some(s.trim().to_string()),
        RawValue::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn is_total_text(text: &str) -> bool {
    let lower = text
        .trim()
        .trim_end_matches(':')
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    matches!(
        lower.as_str(),
        "tổng" | "tổng cộng" | "tong" | "tong cong" | "total"
    )
}

fn guess_logical(cells: &[&RawCell]) -> LogicalType {
    let mut saw_number = false;
    let mut saw_date = false;
    let mut saw_bool = false;
    let mut saw_other = false;
    for cell in cells {
        match cell.value {
            RawValue::Number(_) => saw_number = true,
            RawValue::DateSerial(_) => saw_date = true,
            RawValue::Bool(_) => saw_bool = true,
            RawValue::Empty => {}
            _ => saw_other = true,
        }
    }
    match (saw_number, saw_date, saw_bool, saw_other) {
        (false, true, false, false) => LogicalType::Date,
        (true, false, false, false) => LogicalType::Decimal,
        (false, false, true, false) => LogicalType::Bool,
        _ => LogicalType::Text,
    }
}

#[must_use]
pub fn propose_table(sheet: &RawSheet) -> TableProposal {
    if sheet.cells.is_empty() {
        return TableProposal {
            region: None,
            header_row: None,
            columns: Vec::new(),
            total_rows: Vec::new(),
        };
    }
    let mut min_row = u32::MAX;
    let mut min_col = u16::MAX;
    let mut max_row = 0u32;
    let mut max_col = 0u16;
    let mut by_row: BTreeMap<u32, Vec<&RawCell>> = BTreeMap::new();
    for cell in &sheet.cells {
        min_row = min_row.min(cell.row);
        min_col = min_col.min(cell.col);
        max_row = max_row.max(cell.row);
        max_col = max_col.max(cell.col);
        by_row.entry(cell.row).or_default().push(cell);
    }
    let region = Region::new(min_row, min_col, max_row, max_col).ok();
    let mut header_row = None;
    for (row, cells) in &by_row {
        let text_count = cells
            .iter()
            .filter(|c| matches!(c.value, RawValue::Text(_)))
            .count();
        if text_count >= 2 {
            header_row = Some(*row);
            break;
        }
    }
    if header_row.is_none() {
        header_row = by_row
            .iter()
            .find(|(_, cells)| !cells.is_empty())
            .map(|(row, _)| *row);
    }
    let Some(hrow) = header_row else {
        return TableProposal {
            region,
            header_row: None,
            columns: Vec::new(),
            total_rows: Vec::new(),
        };
    };
    let mut header_cells: BTreeMap<u16, String> = BTreeMap::new();
    if let Some(cells) = by_row.get(&hrow) {
        for cell in cells {
            if cell.col >= min_col
                && cell.col <= max_col
                && let Some(text) = trimmed_text(cell)
            {
                header_cells.insert(cell.col, text);
            }
        }
    }
    let data_rows: Vec<&Vec<&RawCell>> = by_row
        .range((std::ops::Bound::Excluded(hrow), std::ops::Bound::Unbounded))
        .map(|(_, cells)| cells)
        .collect();
    let mut columns = Vec::new();
    for col in min_col..=max_col {
        let header = header_cells
            .get(&col)
            .cloned()
            .unwrap_or_else(|| format!("Column {}", u32::from(col) + 1));
        let col_cells: Vec<&RawCell> = data_rows
            .iter()
            .take(20)
            .flat_map(|cells| cells.iter().copied())
            .filter(|c| c.col == col)
            .collect();
        let logical = guess_logical(&col_cells);
        columns.push(ProposedColumn {
            source_col: col,
            header: header.into(),
            logical,
        });
    }
    let mut total_rows = Vec::new();
    for (row, cells) in &by_row {
        if *row <= hrow {
            continue;
        }
        let first = cells.iter().min_by_key(|c| c.col);
        if let Some(cell) = first
            && let Some(text) = trimmed_text(cell)
            && is_total_text(&text)
        {
            total_rows.push(*row);
        }
    }
    TableProposal {
        region,
        header_row: Some(hrow),
        columns,
        total_rows,
    }
}
