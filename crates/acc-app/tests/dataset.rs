use acc_engine::{RuleSet, inspect, propose_table};
use acc_ingest::{
    CancelToken, CollectingSink, Limits, ProjectDirs, RawCell, RawSheet, SheetMeta,
    SheetVisibility, build_dataset, guard_and_store, reader_for,
};
use acc_model::{
    AuditEvent, ColumnSpec, DatasetId, DatasetRow, DatasetView, LogicalType, NormSpec, PageReq,
    RawValue, Region, Revision, RowClass, SheetId, TableSpec,
};
use acc_store::{AuditEntry, ProjectStore};
use serde_json::json;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}
fn sample(name: &str) -> PathBuf {
    root().join("samples").join(name)
}
fn tempdir() -> tempfile::TempDir {
    match tempfile::tempdir() {
        Ok(d) => d,
        Err(e) => panic!("tempdir: {e}"),
    }
}

fn read_sheet(path: &Path, name: &str) -> RawSheet {
    let dir = tempdir();
    let proj = ProjectDirs::new(dir.path());
    let stored = match guard_and_store(path, &proj, &Limits::default()) {
        Ok(s) => s,
        Err(e) => panic!("guard: {e}"),
    };
    let reader = reader_for(stored.format);
    let mut sink = CollectingSink::new(false);
    if let Err(e) = reader.read(&stored, &mut sink, &CancelToken::new()) {
        panic!("read: {e}");
    }
    let workbook = sink.into_workbook();
    workbook
        .sheets
        .into_iter()
        .find(|s| s.meta.name == name)
        .unwrap_or_else(|| panic!("sheet {name} missing"))
}

#[test]
fn t02_formatted_code_and_header_proposal() {
    let sheet = read_sheet(&sample("edge_cases.xlsx"), "Dinh_dang");
    let proposal = propose_table(&sheet);
    assert_eq!(proposal.header_row, Some(1));
    assert_eq!(proposal.columns.len(), 3);
    let region = match proposal.region {
        Some(r) => r,
        None => panic!("proposal region missing"),
    };
    let columns = proposal
        .columns
        .iter()
        .map(|c| ColumnSpec {
            source_col: c.source_col,
            header: c.header.clone(),
            logical: if c.source_col == 1 {
                LogicalType::Code
            } else {
                LogicalType::Text
            },
            norm: NormSpec::default(),
        })
        .collect();
    let spec = TableSpec {
        dataset: DatasetId::from_u128(101),
        sheet: SheetId::from_u128(102),
        region,
        header_row: 1,
        data_start_row: 2,
        total_rows: proposal.total_rows.clone(),
        date_1904: false,
        columns,
    };
    let (dataset, accounting) = match build_dataset(&sheet, &spec) {
        Ok(v) => v,
        Err(e) => panic!("build: {e}"),
    };
    assert_eq!(accounting.header, 1);
    assert!(accounting.is_complete());
    let code_col = match dataset
        .columns
        .iter()
        .position(|c| c.source_col == 1)
        .and_then(|i| dataset.cells.get(i))
    {
        Some(c) => c,
        None => panic!("code column missing"),
    };
    let row = dataset
        .source_rows
        .iter()
        .position(|r| *r == 2)
        .unwrap_or_else(|| panic!("row 2 missing"));
    let value = match &code_col.values {
        acc_model::ColumnValues::Code(v) => v.get(row).cloned().flatten(),
        _ => None,
    };
    assert_eq!(value.as_deref(), Some("000007"));
}

#[test]
fn t05_dates_59_60_61_and_1904() {
    let mut cells = vec![RawCell {
        row: 0,
        col: 0,
        value: RawValue::Text("ngày".into()),
        formula: None,
        number_format: None,
    }];
    for (i, serial) in [59.0, 60.0, 61.0].into_iter().enumerate() {
        cells.push(RawCell {
            row: u32::try_from(i + 1).unwrap_or(0),
            col: 0,
            value: RawValue::DateSerial(serial),
            formula: None,
            number_format: None,
        });
    }
    let sheet = RawSheet {
        meta: SheetMeta {
            name: "Dates".into(),
            visibility: SheetVisibility::Visible,
            hidden_rows: Vec::new(),
            hidden_cols: Vec::new(),
            merged: Vec::new(),
        },
        cells,
    };
    let spec = TableSpec {
        dataset: DatasetId::from_u128(103),
        sheet: SheetId::from_u128(104),
        region: Region::new(0, 0, 3, 0).unwrap_or_else(|e| panic!("{e}")),
        header_row: 0,
        data_start_row: 1,
        total_rows: Vec::new(),
        date_1904: false,
        columns: vec![ColumnSpec {
            source_col: 0,
            header: "ngày".into(),
            logical: LogicalType::Date,
            norm: NormSpec::default(),
        }],
    };
    let (dataset, _) = match build_dataset(&sheet, &spec) {
        Ok(v) => v,
        Err(e) => panic!("build: {e}"),
    };
    let values = match dataset.cells.first().map(|c| &c.values) {
        Some(acc_model::ColumnValues::Date(v)) => v.clone(),
        _ => panic!("date column missing"),
    };
    assert_eq!(values.first().cloned().flatten(), None);
    assert_eq!(
        values.get(1).cloned().flatten().map(|d| d.to_string()),
        Some("1900-02-28".into())
    );
    assert_eq!(values.get(2).cloned().flatten(), None);
    assert_eq!(
        values.get(3).cloned().flatten().map(|d| d.to_string()),
        Some("1900-03-01".into())
    );

    let cell1904 = RawCell {
        row: 1,
        col: 0,
        value: RawValue::DateSerial(0.0),
        formula: None,
        number_format: None,
    };
    let sheet1904 = RawSheet {
        meta: sheet.meta.clone(),
        cells: vec![
            sheet.cells.first().cloned().unwrap_or_else(|| RawCell {
                row: 0,
                col: 0,
                value: RawValue::Text("ngày".into()),
                formula: None,
                number_format: None,
            }),
            cell1904,
        ],
    };
    let spec1904 = TableSpec {
        region: Region::new(0, 0, 1, 0).unwrap_or_else(|e| panic!("{e}")),
        date_1904: true,
        ..spec
    };
    let (dataset1904, _) = match build_dataset(&sheet1904, &spec1904) {
        Ok(v) => v,
        Err(e) => panic!("build 1904: {e}"),
    };
    let value = match dataset1904.cells.first().map(|c| &c.values) {
        Some(acc_model::ColumnValues::Date(v)) => v.get(1).cloned().flatten(),
        _ => None,
    };
    assert_eq!(value.map(|d| d.to_string()), Some("1904-01-01".into()));
}

#[test]
fn t17_total_row_accounting_and_reopen_page() {
    let sheet = read_sheet(&sample("hoadon_A.xlsx"), "Data");
    let proposal = propose_table(&sheet);
    assert_eq!(proposal.header_row, Some(0));
    assert!(proposal.total_rows.contains(&256));
    let region = match proposal.region {
        Some(r) => r,
        None => panic!("proposal region missing"),
    };
    let columns = proposal
        .columns
        .iter()
        .map(|c| ColumnSpec {
            source_col: c.source_col,
            header: c.header.clone(),
            logical: LogicalType::Text,
            norm: NormSpec::default(),
        })
        .collect();
    let spec = TableSpec {
        dataset: DatasetId::from_u128(105),
        sheet: SheetId::from_u128(106),
        region,
        header_row: 0,
        data_start_row: 1,
        total_rows: proposal.total_rows.clone(),
        date_1904: false,
        columns,
    };
    let (dataset, accounting) = match build_dataset(&sheet, &spec) {
        Ok(v) => v,
        Err(e) => panic!("build: {e}"),
    };
    assert_eq!(accounting.used_range_rows, 257);
    assert_eq!(accounting.header, 1);
    assert_eq!(accounting.data, 255);
    assert_eq!(accounting.total_row, 1);
    assert_eq!(accounting.title, 0);
    assert_eq!(accounting.blank, 0);
    assert!(accounting.is_complete());
    assert_eq!(
        dataset.row_classes.last().copied(),
        Some(RowClass::TotalRow)
    );

    let dir = tempdir();
    let db = dir.path().join("project.db");
    let payload = json!({"test": "dataset"});
    {
        let mut store = match ProjectStore::open(&db) {
            Ok(s) => s,
            Err(e) => panic!("open: {e}"),
        };
        let audit = AuditEntry::new(
            "ImportCommitted",
            "2026-12-30T00:00:00Z",
            "user",
            "0.1.0",
            &payload,
        );
        if let Err(e) = store.write(audit, |tx| tx.save_dataset(&dataset)) {
            panic!("save dataset: {e}");
        }
        let event = AuditEvent::SchemaConfirmed {
            dataset: dataset.id,
        };
        if let Err(e) =
            store.write_event(
                &event,
                "2026-12-30T00:00:00Z",
                "user",
                "0.1.0",
                |_tx| Ok(()),
            )
        {
            panic!("write event: {e}");
        }
    }
    let store = match ProjectStore::open(&db) {
        Ok(s) => s,
        Err(e) => panic!("reopen: {e}"),
    };
    let view = match store.load_view(dataset.id, Revision(0)) {
        Ok(v) => v,
        Err(e) => panic!("load view: {e}"),
    };
    assert_eq!(view.dataset, dataset);
    assert_eq!(view.head_revision, Revision(0));
    let page = match store.dataset_page(dataset.id, Revision(0), PageReq::new(254, 10)) {
        Ok(p) => p,
        Err(e) => panic!("page: {e}"),
    };
    assert_eq!(page.total, 257);
    let last: &DatasetRow = match page.items.last() {
        Some(r) => r,
        None => panic!("page empty"),
    };
    assert_eq!(last.class, RowClass::TotalRow);
    assert_eq!(last.source_row, 256);
}

#[test]
fn columns_keep_spec_order_across_save_and_reopen() {
    let cells = vec![
        RawCell {
            row: 0,
            col: 0,
            value: RawValue::Text("A".into()),
            formula: None,
            number_format: None,
        },
        RawCell {
            row: 0,
            col: 1,
            value: RawValue::Text("B".into()),
            formula: None,
            number_format: None,
        },
        RawCell {
            row: 1,
            col: 0,
            value: RawValue::Number(1.0),
            formula: None,
            number_format: None,
        },
        RawCell {
            row: 1,
            col: 1,
            value: RawValue::Number(2.0),
            formula: None,
            number_format: None,
        },
    ];
    let sheet = RawSheet {
        meta: SheetMeta {
            name: "Order".into(),
            visibility: SheetVisibility::Visible,
            hidden_rows: Vec::new(),
            hidden_cols: Vec::new(),
            merged: Vec::new(),
        },
        cells,
    };
    let spec = TableSpec {
        dataset: DatasetId::from_u128(301),
        sheet: SheetId::from_u128(302),
        region: Region::new(0, 0, 1, 1).unwrap_or_else(|e| panic!("{e}")),
        header_row: 0,
        data_start_row: 1,
        total_rows: Vec::new(),
        date_1904: false,
        columns: vec![
            ColumnSpec {
                source_col: 1,
                header: "B".into(),
                logical: LogicalType::Integer,
                norm: NormSpec::default(),
            },
            ColumnSpec {
                source_col: 0,
                header: "A".into(),
                logical: LogicalType::Integer,
                norm: NormSpec::default(),
            },
        ],
    };
    let (dataset, _) = match build_dataset(&sheet, &spec) {
        Ok(v) => v,
        Err(e) => panic!("build: {e}"),
    };
    assert_eq!(
        dataset
            .columns
            .iter()
            .map(|c| c.source_col)
            .collect::<Vec<_>>(),
        vec![1, 0]
    );
    let dir = tempdir();
    let db = dir.path().join("project.db");
    let payload = json!({"test": "order"});
    {
        let mut store = match ProjectStore::open(&db) {
            Ok(s) => s,
            Err(e) => panic!("open: {e}"),
        };
        let audit = AuditEntry::new(
            "ImportCommitted",
            "2026-12-30T00:00:00Z",
            "user",
            "0.1.0",
            &payload,
        );
        if let Err(e) = store.write(audit, |tx| tx.save_dataset(&dataset)) {
            panic!("save: {e}");
        }
    }
    let store = match ProjectStore::open(&db) {
        Ok(s) => s,
        Err(e) => panic!("reopen: {e}"),
    };
    let view = match store.load_view(dataset.id, Revision(0)) {
        Ok(v) => v,
        Err(e) => panic!("load: {e}"),
    };
    assert_eq!(view.dataset, dataset);
}

#[test]
fn invalid_date_keeps_explicit_reason_in_metadata() {
    let cells = vec![
        RawCell {
            row: 0,
            col: 0,
            value: RawValue::Text("ngày".into()),
            formula: None,
            number_format: None,
        },
        RawCell {
            row: 1,
            col: 0,
            value: RawValue::DateSerial(60.0),
            formula: None,
            number_format: None,
        },
        RawCell {
            row: 2,
            col: 0,
            value: RawValue::DateSerial(0.0),
            formula: None,
            number_format: None,
        },
    ];
    let sheet = RawSheet {
        meta: SheetMeta {
            name: "BadDates".into(),
            visibility: SheetVisibility::Visible,
            hidden_rows: Vec::new(),
            hidden_cols: Vec::new(),
            merged: Vec::new(),
        },
        cells,
    };
    let spec = TableSpec {
        dataset: DatasetId::from_u128(303),
        sheet: SheetId::from_u128(304),
        region: Region::new(0, 0, 2, 0).unwrap_or_else(|e| panic!("{e}")),
        header_row: 0,
        data_start_row: 1,
        total_rows: Vec::new(),
        date_1904: false,
        columns: vec![ColumnSpec {
            source_col: 0,
            header: "ngày".into(),
            logical: LogicalType::Date,
            norm: NormSpec::default(),
        }],
    };
    let (dataset, _) = match build_dataset(&sheet, &spec) {
        Ok(v) => v,
        Err(e) => panic!("build: {e}"),
    };
    let sparse = match dataset.cells.first() {
        Some(c) => &c.sparse,
        None => panic!("column missing"),
    };
    assert_eq!(
        sparse.get(&1).and_then(|m| m.invalid.clone()),
        Some(acc_model::InvalidReason::Series60)
    );
    assert_eq!(
        sparse.get(&2).and_then(|m| m.invalid.clone()),
        Some(acc_model::InvalidReason::OutOfRange)
    );
}

#[test]
fn zero_lost_risk_reads_sparse_number_metadata_on_code_column() {
    let mut cells = vec![RawCell {
        row: 0,
        col: 0,
        value: RawValue::Text("code".into()),
        formula: None,
        number_format: None,
    }];
    cells.push(RawCell {
        row: 1,
        col: 0,
        value: RawValue::Number(7.0),
        formula: None,
        number_format: None,
    });
    cells.push(RawCell {
        row: 2,
        col: 0,
        value: RawValue::Number(8.0),
        formula: None,
        number_format: Some("000000".into()),
    });
    let sheet = RawSheet {
        meta: SheetMeta {
            name: "CodeSheet".into(),
            visibility: SheetVisibility::Visible,
            hidden_rows: Vec::new(),
            hidden_cols: Vec::new(),
            merged: Vec::new(),
        },
        cells,
    };
    let spec = TableSpec {
        dataset: DatasetId::from_u128(401),
        sheet: SheetId::from_u128(402),
        region: Region::new(0, 0, 2, 0).unwrap_or_else(|e| panic!("{e}")),
        header_row: 0,
        data_start_row: 1,
        total_rows: Vec::new(),
        date_1904: false,
        columns: vec![ColumnSpec {
            source_col: 0,
            header: "code".into(),
            logical: LogicalType::Code,
            norm: NormSpec::default(),
        }],
    };
    let (dataset, _) = match build_dataset(&sheet, &spec) {
        Ok(v) => v,
        Err(e) => panic!("build: {e}"),
    };
    let view = DatasetView {
        dataset,
        revision: Revision(0),
        head_revision: Revision(0),
    };
    let report = inspect(&view, &RuleSet::builtin(), &CancelToken::new())
        .unwrap_or_else(|e| panic!("{e:?}"));
    let findings: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.rule.0.as_ref() == "Q-ZERO-LOST-RISK")
        .collect();
    assert_eq!(findings.len(), 1);
}
