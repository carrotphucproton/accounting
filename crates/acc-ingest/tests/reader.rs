use acc_ingest::{
    CancelToken, CollectingSink, Limits, ProjectDirs, RawWorkbook, SheetStatus, SheetVisibility,
    guard_and_store, serial_to_date,
};
use acc_model::{CachedState, RawValue};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}
fn sample(name: &str) -> PathBuf {
    root().join("samples").join(name)
}
fn fixture(name: &str) -> PathBuf {
    root().join("spikes/fixtures").join(name)
}
fn hostile(name: &str) -> PathBuf {
    root().join("spikes/fixtures/hostile").join(name)
}
fn tempdir() -> tempfile::TempDir {
    match tempfile::tempdir() {
        Ok(d) => d,
        Err(e) => panic!("tempdir: {e}"),
    }
}

fn read_workbook(path: &Path) -> (RawWorkbook, acc_ingest::ParseReport) {
    let dir = tempdir();
    let proj = ProjectDirs::new(dir.path());
    let stored = match guard_and_store(path, &proj, &Limits::default()) {
        Ok(s) => s,
        Err(e) => panic!("guard {path:?}: {e}"),
    };
    let reader = acc_ingest::reader_for(stored.format);
    let mut sink = CollectingSink::new(false);
    let report = match reader.read(&stored, &mut sink, &CancelToken::new()) {
        Ok(r) => r,
        Err(e) => panic!("read {path:?}: {e}"),
    };
    let mut wb = sink.into_workbook();
    wb.date_1904 = report.date_1904;
    (wb, report)
}

fn cell<'a>(
    wb: &'a RawWorkbook,
    sheet: &str,
    row: u32,
    col: u16,
) -> Option<&'a acc_ingest::RawCell> {
    wb.sheets
        .iter()
        .find(|s| s.meta.name == sheet)
        .and_then(|s| s.cells.iter().find(|c| c.row == row && c.col == col))
}

#[test]
fn formula_cached_and_absent_cache() {
    let (wb, _) = read_workbook(&fixture("x01_extra.xlsx"));
    let cached = match cell(&wb, "Extra", 1, 1) {
        Some(c) => c,
        None => panic!("cached formula cell missing"),
    };
    assert_eq!(cached.value, RawValue::Number(2.0));
    assert_eq!(cached.cached_state(), CachedState::Present);
    assert_eq!(
        cached.formula.as_ref().map(|f| f.text.as_ref()),
        Some("1+1")
    );

    let uncached = match cell(&wb, "Extra", 2, 1) {
        Some(c) => c,
        None => panic!("uncached formula cell missing"),
    };
    assert_eq!(uncached.value, RawValue::Empty);
    assert_eq!(uncached.cached_state(), CachedState::Absent);
    assert_eq!(
        uncached.formula.as_ref().map(|f| f.text.as_ref()),
        Some("2+2")
    );

    let error_cached = match cell(&wb, "Extra", 10, 1) {
        Some(c) => c,
        None => panic!("error cached cell missing"),
    };
    assert!(matches!(error_cached.value, RawValue::Error(_)));
    assert_eq!(error_cached.cached_state(), CachedState::Present);
}

#[test]
fn serial_dates_59_60_61_and_1904() {
    assert_eq!(
        serial_to_date(59.0, false).map(|d| (d.year, d.month, d.day)),
        Ok((1900, 2, 28))
    );
    assert!(serial_to_date(60.0, false).is_err());
    assert_eq!(
        serial_to_date(61.0, false).map(|d| (d.year, d.month, d.day)),
        Ok((1900, 3, 1))
    );
    assert_eq!(
        serial_to_date(0.0, true).map(|d| (d.year, d.month, d.day)),
        Ok((1904, 1, 1))
    );

    let (extra, _) = read_workbook(&fixture("x01_extra.xlsx"));
    for (row, expected) in [
        (3u32, Ok((1900, 2, 28))),
        (4, Err(())),
        (5, Ok((1900, 3, 1))),
    ] {
        let c = match cell(&extra, "Extra", row, 1) {
            Some(c) => c,
            None => panic!("date cell missing at row {row}"),
        };
        let RawValue::DateSerial(serial) = c.value else {
            panic!("expected date serial at row {row}");
        };
        let got = serial_to_date(serial, false)
            .map(|d| (d.year, d.month, d.day))
            .map_err(|_| ());
        assert_eq!(got, expected);
    }

    let (wb1904, _) = read_workbook(&sample("date_1904.xlsx"));
    assert!(wb1904.date_1904);
    let c = match cell(&wb1904, "Sheet", 0, 1) {
        Some(c) => c,
        None => panic!("1904 cell missing"),
    };
    let RawValue::DateSerial(serial) = c.value else {
        panic!("expected date serial");
    };
    assert_eq!(
        serial_to_date(serial, wb1904.date_1904).map(|d| (d.year, d.month, d.day)),
        Ok((2026, 3, 4))
    );
}

#[test]
fn hidden_rows_and_columns_are_detected_and_hidden_row_is_read() {
    let (wb, report) = read_workbook(&sample("edge_cases.xlsx"));
    assert!(!report.incomplete);
    let sheet = match wb.sheets.iter().find(|s| s.meta.name == "Dinh_dang") {
        Some(s) => s,
        None => panic!("sheet missing"),
    };
    assert_eq!(sheet.meta.visibility, SheetVisibility::Visible);
    assert!(sheet.meta.hidden_rows.contains(&17));
    assert!(sheet.meta.hidden_cols.contains(&3));
    assert_eq!(sheet.meta.merged.len(), 1);
    // Hidden row 17 is 0-based row 16 and still read.
    let hidden_cell = match cell(&wb, "Dinh_dang", 16, 0) {
        Some(c) => c,
        None => panic!("hidden row cell missing"),
    };
    assert_eq!(hidden_cell.value, RawValue::Text("dòng ẩn".into()));
    let hidden_sheet = match wb.sheets.iter().find(|s| s.meta.name == "Sheet_an") {
        Some(s) => s,
        None => panic!("hidden sheet missing"),
    };
    assert_eq!(hidden_sheet.meta.visibility, SheetVisibility::Hidden);
}

#[test]
fn xls_vietnamese_text_and_dates() {
    let (wb, report) = read_workbook(&sample("hoadon_A.xls"));
    assert!(!report.incomplete);
    let sheet = match wb.sheets.first() {
        Some(s) => s,
        None => panic!("no sheet"),
    };
    assert_eq!(sheet.cells.len(), 1538);
    let header = match sheet.cells.iter().find(|c| c.row == 0 && c.col == 0) {
        Some(c) => c,
        None => panic!("header missing"),
    };
    assert_eq!(header.value, RawValue::Text("MST người bán".into()));
    assert!(
        sheet
            .cells
            .iter()
            .any(|c| matches!(c.value, RawValue::DateSerial(_)))
    );
    assert!(
        sheet
            .cells
            .iter()
            .any(|c| matches!(&c.value, RawValue::Text(t) if t.contains("Hàng hóa")))
    );
}

#[test]
fn failed_sheet_marks_import_incomplete_and_drops_partial_cells() {
    let (wb, report) = read_workbook(&hostile("corrupt_sheet.xlsx"));
    assert!(report.incomplete);
    let broken = match report.sheets.iter().find(|s| s.name == "Broken") {
        Some(s) => s,
        None => panic!("Broken report missing"),
    };
    assert_eq!(broken.status, SheetStatus::Failed);
    assert_eq!(broken.cells, 0);
    assert!(broken.error_code.is_some());
    let good = match report.sheets.iter().find(|s| s.name == "Good") {
        Some(s) => s,
        None => panic!("Good report missing"),
    };
    assert_eq!(good.status, SheetStatus::Ok);
    assert!(wb.sheets.iter().any(|s| s.meta.name == "Good"));
    assert!(!wb.sheets.iter().any(|s| s.meta.name == "Broken"));
}

#[test]
fn large_sample_streams_without_trusting_dimension() {
    let (wb, report) = read_workbook(&sample("large_200k.xlsx"));
    assert!(!report.incomplete);
    let sheet = match wb.sheets.first() {
        Some(s) => s,
        None => panic!("no sheet"),
    };
    assert_eq!(sheet.cells.len(), 4_000_020);
    let huge = {
        let (wb, report) = read_workbook(&hostile("huge_dimension.xlsx"));
        assert!(!report.incomplete);
        wb.sheets.first().map_or(0, |s| s.cells.len())
    };
    assert_eq!(huge, 2);
}

#[test]
fn hidden_meta_uses_relationships_and_unescaped_sheet_names() {
    let (wb, report) = read_workbook(&fixture("x02_names_hidden.xlsx"));
    assert!(!report.incomplete);
    let amp = match wb.sheets.iter().find(|s| s.meta.name == "A&B") {
        Some(s) => s,
        None => panic!("escaped sheet name not decoded"),
    };
    assert!(amp.meta.hidden_rows.is_empty());
    assert!(amp.meta.hidden_cols.is_empty());
    assert_eq!(
        amp.cells
            .iter()
            .find(|c| c.row == 0 && c.col == 0)
            .map(|c| c.value.clone()),
        Some(RawValue::Text("first".into()))
    );
    let other = match wb.sheets.iter().find(|s| s.meta.name == "Khác") {
        Some(s) => s,
        None => panic!("Vietnamese sheet name missing"),
    };
    assert!(other.meta.hidden_rows.contains(&2));
    assert!(other.meta.hidden_cols.contains(&2));
    assert_eq!(
        other
            .cells
            .iter()
            .find(|c| c.row == 0 && c.col == 0)
            .map(|c| c.value.clone()),
        Some(RawValue::Text("second".into()))
    );
}

#[test]
fn legacy_reader_reports_capability_warnings() {
    let (_wb, report) = read_workbook(&sample("hoadon_A.xls"));
    let codes: Vec<_> = report.warnings.iter().map(|w| w.code()).collect();
    assert_eq!(codes, vec!["ING-W001", "ING-W002"]);
    let (_xlsx, xlsx_report) = read_workbook(&sample("edge_cases.xlsx"));
    assert!(xlsx_report.warnings.is_empty());
}

#[test]
fn failed_sheet_keeps_underlying_error_code() {
    let dir = tempdir();
    let proj = ProjectDirs::new(dir.path());
    let stored = match guard_and_store(&hostile("corrupt_sheet.xlsx"), &proj, &Limits::default()) {
        Ok(s) => s,
        Err(e) => panic!("guard: {e}"),
    };
    let reader = acc_ingest::reader_for(stored.format);
    let mut sink = CollectingSink::new(false);
    let report = match reader.read(&stored, &mut sink, &CancelToken::new()) {
        Ok(r) => r,
        Err(e) => panic!("read: {e}"),
    };
    let failed = sink.failed_sheets();
    assert_eq!(failed.len(), 1);
    let Some((name, error)) = failed.first() else {
        panic!("failed sheet missing");
    };
    assert_eq!(name, "Broken");
    assert!(error.code().starts_with("ING-2"));
    let broken = report.sheets.iter().find(|s| s.name == "Broken");
    assert_eq!(broken.and_then(|s| s.error_code), Some(error.code()));
}

#[test]
fn seventeen_digit_numbers_keep_raw_f64_limitation_visible() {
    let (wb, report) = read_workbook(&fixture("x03_precision.xlsx"));
    assert!(!report.incomplete);
    let value = cell(&wb, "Precision", 0, 0).map(|c| c.value.clone());
    assert_eq!(value, Some(RawValue::Number(12_345_678_901_234_568.0)));
}
