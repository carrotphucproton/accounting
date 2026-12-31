use super::*;
use acc_model::{CancelToken, Normalized};
use calamine::{Data, Reader, open_workbook_auto};
use std::str::FromStr;

fn sample_plan(rows: Vec<Vec<Normalized>>) -> ExportPlan {
    let data = ExportData {
        sheets: vec![ExportSheet {
            name: "Matched".into(),
            columns: vec![
                ExportColumn {
                    header: "Code".into(),
                },
                ExportColumn {
                    header: "Amount".into(),
                },
                ExportColumn {
                    header: "Note".into(),
                },
            ],
            rows,
        }],
    };
    plan(&data, &ExportOptions::default()).unwrap_or_else(|e| panic!("plan failed: {e}"))
}

#[test]
fn t22_text_starting_with_equals_stays_string() {
    let plan = sample_plan(vec![vec![
        Normalized::Code("00123".into()),
        Normalized::Decimal(
            rust_decimal::Decimal::from_str("12345.6789")
                .unwrap_or_else(|e| panic!("decimal: {e}")),
        ),
        Normalized::Text("=HYPERLINK(\"https://example.invalid\")".into()),
    ]]);
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let path = dir.path().join("out.xlsx");
    let manifest = write_verified(&plan, &Destination::new(&path), &CancelToken::new())
        .unwrap_or_else(|e| panic!("write failed: {e}"));
    assert_eq!(manifest.sheets.len(), 1);

    let mut workbook = open_workbook_auto(&path).unwrap_or_else(|e| panic!("open: {e}"));
    let range = workbook
        .worksheet_range("Matched")
        .unwrap_or_else(|e| panic!("range: {e}"));
    let cells = range.rows().collect::<Vec<_>>();
    let note = cells
        .get(1)
        .and_then(|row| row.get(2))
        .unwrap_or_else(|| panic!("note cell missing"));
    assert_eq!(
        note,
        &Data::String("=HYPERLINK(\"https://example.invalid\")".into())
    );
}

#[test]
fn long_digits_are_written_as_text() {
    let plan = sample_plan(vec![vec![
        Normalized::Integer(123_456_789_012_345_678),
        Normalized::Decimal(
            rust_decimal::Decimal::from_str("12345678901234567890")
                .unwrap_or_else(|e| panic!("decimal: {e}")),
        ),
        Normalized::Text("ok".into()),
    ]]);
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let path = dir.path().join("out.xlsx");
    write_verified(&plan, &Destination::new(&path), &CancelToken::new())
        .unwrap_or_else(|e| panic!("write failed: {e}"));
    assert_eq!(plan.losses.len(), 2);
    let mut workbook = open_workbook_auto(&path).unwrap_or_else(|e| panic!("open: {e}"));
    let range = workbook
        .worksheet_range("Matched")
        .unwrap_or_else(|e| panic!("range: {e}"));
    let cells = range.rows().collect::<Vec<_>>();
    assert_eq!(
        cells.get(1).and_then(|row| row.first()),
        Some(&Data::String("123456789012345678".into()))
    );
}

#[test]
fn cell_text_limit_is_reported() {
    let data = ExportData {
        sheets: vec![ExportSheet {
            name: "Matched".into(),
            columns: vec![ExportColumn {
                header: "Note".into(),
            }],
            rows: vec![vec![Normalized::Text("x".repeat(MAX_CELL_TEXT + 1).into())]],
        }],
    };
    let err = plan(&data, &ExportOptions::default()).err();
    let err = err.unwrap_or_else(|| panic!("expected limit error"));
    assert_eq!(err.code, EXP_7003);
}
