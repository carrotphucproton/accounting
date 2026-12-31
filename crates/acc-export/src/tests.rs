use super::*;
use acc_model::{CancelToken, InvalidReason, Normalized};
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

#[test]
fn invalid_cells_are_marked_and_reported_as_loss() {
    let plan = sample_plan(vec![vec![
        Normalized::Missing,
        Normalized::Invalid(InvalidReason::NotParseable),
        Normalized::Text("ok".into()),
    ]]);
    assert_eq!(plan.losses.len(), 1);
    assert!(
        plan.losses
            .first()
            .is_some_and(|s| s.contains("Matched!R2C2"))
    );
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let path = dir.path().join("out.xlsx");
    write_verified(&plan, &Destination::new(&path), &CancelToken::new())
        .unwrap_or_else(|e| panic!("write failed: {e}"));
    let mut workbook = open_workbook_auto(&path).unwrap_or_else(|e| panic!("open: {e}"));
    let range = workbook
        .worksheet_range("Matched")
        .unwrap_or_else(|e| panic!("range: {e}"));
    let cells = range.rows().collect::<Vec<_>>();
    assert_eq!(
        cells.get(1).and_then(|row| row.get(1)),
        Some(&Data::String("[invalid]".into()))
    );
}

#[test]
fn text_limit_counts_utf16_code_units() {
    let over = format!("{}😀", "a".repeat(MAX_CELL_TEXT - 1));
    let data = ExportData {
        sheets: vec![ExportSheet {
            name: "Matched".into(),
            columns: vec![ExportColumn {
                header: "Note".into(),
            }],
            rows: vec![vec![Normalized::Text(over.into())]],
        }],
    };
    let err = plan(&data, &ExportOptions::default()).err();
    let err = err.unwrap_or_else(|| panic!("expected limit error"));
    assert_eq!(err.code, EXP_7003);

    let exact = format!("{}😀", "a".repeat(MAX_CELL_TEXT - 2));
    let data = ExportData {
        sheets: vec![ExportSheet {
            name: "Matched".into(),
            columns: vec![ExportColumn {
                header: "Note".into(),
            }],
            rows: vec![vec![Normalized::Text(exact.into())]],
        }],
    };
    assert!(plan(&data, &ExportOptions::default()).is_ok());
}

#[test]
fn sheet_names_follow_excel_rules_case_insensitively() {
    let make = |name: &str| ExportData {
        sheets: vec![ExportSheet {
            name: name.into(),
            columns: vec![ExportColumn {
                header: "Note".into(),
            }],
            rows: vec![],
        }],
    };
    for name in [
        "",
        "a/b",
        "a:b",
        "a*b",
        "a?b",
        "a[b",
        "a]b",
        "a\\b",
        "'Sheet",
        "Sheet'",
        &"x".repeat(32),
    ] {
        let err = plan(&make(name), &ExportOptions::default()).err();
        let err = err.unwrap_or_else(|| panic!("expected sheet error for {name:?}"));
        assert_eq!(err.code, EXP_7003);
    }
    let dup = ExportData {
        sheets: vec![
            ExportSheet {
                name: "Matched".into(),
                columns: vec![ExportColumn {
                    header: "Note".into(),
                }],
                rows: vec![],
            },
            ExportSheet {
                name: "matched".into(),
                columns: vec![ExportColumn {
                    header: "Note".into(),
                }],
                rows: vec![],
            },
        ],
    };
    let err = plan(&dup, &ExportOptions::default()).err();
    let err = err.unwrap_or_else(|| panic!("expected duplicate sheet error"));
    assert_eq!(err.code, EXP_7003);
}

#[test]
fn t21_export_then_reread_manifest_matches() {
    let plan = sample_plan(vec![vec![
        Normalized::Text("A".into()),
        Normalized::Decimal(
            rust_decimal::Decimal::from_str("12.5").unwrap_or_else(|e| panic!("decimal: {e}")),
        ),
        Normalized::Text("ok".into()),
    ]]);
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let path = dir.path().join("out.xlsx");
    let manifest = write_verified(&plan, &Destination::new(&path), &CancelToken::new())
        .unwrap_or_else(|e| panic!("write failed: {e}"));
    let reread = verify_workbook(&path, &plan).unwrap_or_else(|e| panic!("verify failed: {e}"));
    assert_eq!(manifest.sheets, reread);
    assert_eq!(manifest.sheets.len(), 1);
    assert_eq!(manifest.sheets.first().map(|s| s.rows), Some(2));
}

#[test]
fn t28_stale_plan_is_rejected_after_data_changes() {
    let data = ExportData {
        sheets: vec![ExportSheet {
            name: "Matched".into(),
            columns: vec![ExportColumn {
                header: "Note".into(),
            }],
            rows: vec![vec![Normalized::Text("before".into())]],
        }],
    };
    let opts = ExportOptions {
        data_revision: Some(1),
        ..ExportOptions::default()
    };
    let plan = plan(&data, &opts).unwrap_or_else(|e| panic!("plan failed: {e}"));
    assert!(check_plan_current(&plan, &data, &opts).is_ok());
    let undone = ExportData {
        sheets: vec![ExportSheet {
            name: "Matched".into(),
            columns: vec![ExportColumn {
                header: "Note".into(),
            }],
            rows: vec![vec![Normalized::Text("after".into())]],
        }],
    };
    let changed_opts = ExportOptions {
        data_revision: Some(2),
        ..ExportOptions::default()
    };
    let err = check_plan_current(&plan, &undone, &changed_opts).err();
    let err = err.unwrap_or_else(|| panic!("expected stale plan error"));
    assert_eq!(err.code, EXP_7004);
}

#[test]
fn destination_must_not_be_source_path_or_hash() {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let path = dir.path().join("source.xlsx");
    let source_bytes = b"source bytes";
    std::fs::write(&path, source_bytes).unwrap_or_else(|e| panic!("write: {e}"));
    let opts = ExportOptions {
        protected_paths: vec![path.clone()],
        ..ExportOptions::default()
    };
    let data = ExportData {
        sheets: vec![ExportSheet {
            name: "Matched".into(),
            columns: vec![ExportColumn {
                header: "Note".into(),
            }],
            rows: vec![vec![Normalized::Text("x".into())]],
        }],
    };
    let protected_plan = plan(&data, &opts).unwrap_or_else(|e| panic!("plan failed: {e}"));
    let err = write_verified(
        &protected_plan,
        &Destination::new(&path),
        &CancelToken::new(),
    )
    .err()
    .unwrap_or_else(|| panic!("expected source-path refusal"));
    assert_eq!(err.code, EXP_7001);
    assert_eq!(
        std::fs::read(&path).unwrap_or_else(|e| panic!("read: {e}")),
        source_bytes
    );

    let hash_opts = ExportOptions {
        protected_hashes: vec![acc_model::Sha256::digest(source_bytes)],
        ..ExportOptions::default()
    };
    let hash_plan = plan(&data, &hash_opts).unwrap_or_else(|e| panic!("plan failed: {e}"));
    let err = write_verified(&hash_plan, &Destination::new(&path), &CancelToken::new())
        .err()
        .unwrap_or_else(|| panic!("expected source-hash refusal"));
    assert_eq!(err.code, EXP_7001);
    assert_eq!(
        std::fs::read(&path).unwrap_or_else(|e| panic!("read: {e}")),
        source_bytes
    );
}

#[test]
fn cancelled_export_leaves_no_file() {
    let plan = sample_plan(vec![vec![
        Normalized::Text("v".into()),
        Normalized::Decimal(
            rust_decimal::Decimal::from_str("1").unwrap_or_else(|e| panic!("decimal: {e}")),
        ),
        Normalized::Text("ok".into()),
    ]]);
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let path = dir.path().join("out.xlsx");
    let token = CancelToken::new();
    token.cancel();
    let err = write_verified(&plan, &Destination::new(&path), &token)
        .err()
        .unwrap_or_else(|| panic!("expected cancellation"));
    assert_eq!(err.code, EXP_7001);
    assert!(!path.exists());
    let leftovers = std::fs::read_dir(dir.path())
        .unwrap_or_else(|e| panic!("read dir: {e}"))
        .filter_map(Result::ok)
        .count();
    assert_eq!(leftovers, 0);
}

#[test]
fn sheet_split_names_fit_excel_limit() {
    assert_eq!(split_sheet_name("Matched", 2), "Matched (2)");
    let long = "x".repeat(31);
    let split = split_sheet_name(&long, 2);
    assert!(utf16_len(&split) <= 31);
    assert!(split.ends_with(" (2)"));
}

#[test]
fn trailing_missing_cells_and_rows_verify_successfully() {
    let plan = sample_plan(vec![
        vec![
            Normalized::Text("row1".into()),
            Normalized::Decimal(
                rust_decimal::Decimal::from_str("1").unwrap_or_else(|e| panic!("decimal: {e}")),
            ),
            Normalized::Missing,
        ],
        vec![
            Normalized::Missing,
            Normalized::Missing,
            Normalized::Missing,
        ],
    ]);
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let path = dir.path().join("out.xlsx");
    let manifest = write_verified(&plan, &Destination::new(&path), &CancelToken::new())
        .unwrap_or_else(|e| panic!("write failed: {e}"));
    assert_eq!(manifest.sheets.first().map(|s| s.rows), Some(3));
    let reread = verify_workbook(&path, &plan).unwrap_or_else(|e| panic!("verify failed: {e}"));
    assert_eq!(manifest.sheets, reread);
}
