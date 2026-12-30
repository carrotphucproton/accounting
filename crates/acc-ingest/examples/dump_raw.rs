use acc_ingest::{CancelToken, CollectingSink, Limits, ProjectDirs, guard_and_store, reader_for};
use serde_json::{Value, json};
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args().nth(1).ok_or("usage: dump_raw <file>")?;
    let dir = tempfile::tempdir()?;
    let proj = ProjectDirs::new(dir.path());
    let stored = guard_and_store(&PathBuf::from(&path), &proj, &Limits::default())?;
    let reader = reader_for(stored.format);
    let mut sink = CollectingSink::new(false);
    let report = reader.read(&stored, &mut sink, &CancelToken::new())?;
    let mut wb = sink.into_workbook();
    wb.date_1904 = report.date_1904;
    let mut sheets = Vec::new();
    for sheet in &wb.sheets {
        let cells: Vec<Value> = sheet
            .cells
            .iter()
            .map(|c| {
                json!({
                    "row": c.row,
                    "col": c.col,
                    "value": c.value,
                    "formula": c.formula.as_ref().map(|f| f.text.as_ref()),
                    "cached": format!("{:?}", c.formula.as_ref().map(|f| f.cached)),
                    "number_format": c.number_format,
                })
            })
            .collect();
        sheets.push(json!({
            "name": sheet.meta.name,
            "visibility": format!("{:?}", sheet.meta.visibility),
            "hidden_rows": sheet.meta.hidden_rows,
            "hidden_cols": sheet.meta.hidden_cols,
            "cells": cells,
        }));
    }
    let report_json: Vec<Value> = report
        .sheets
        .iter()
        .map(|s| json!({"name": s.name, "status": format!("{:?}", s.status), "cells": s.cells, "error_code": s.error_code}))
        .collect();
    let out = json!({
        "date_1904": wb.date_1904,
        "incomplete": report.incomplete,
        "report": report_json,
        "sheets": sheets,
    });
    println!("{}", serde_json::to_string(&out)?);
    Ok(())
}
