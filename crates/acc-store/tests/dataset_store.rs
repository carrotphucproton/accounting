use acc_model::{
    CachedState, CellMetadata, Column, ColumnData, ColumnId, ColumnValues, Dataset, DatasetId,
    FormatId, Formula, LogicalType, NormSpec, PageReq, RawValue, Region, Revision, RowClass,
    Sha256, SheetId,
};
use acc_store::{AuditEntry, ProjectStore};
use serde_json::json;
use std::collections::BTreeMap;

fn tempdir() -> tempfile::TempDir {
    match tempfile::tempdir() {
        Ok(d) => d,
        Err(e) => panic!("tempdir: {e}"),
    }
}

fn synthetic_dataset(rows: usize) -> Dataset {
    let mut ints = Vec::with_capacity(rows);
    let mut texts = Vec::with_capacity(rows);
    for i in 0..rows {
        ints.push(Some(i64::try_from(i).unwrap_or(0)));
        texts.push(Some(format!("row-{i}").into()));
    }
    let mut int_sparse = BTreeMap::new();
    int_sparse.insert(
        4096,
        CellMetadata {
            raw: Some(RawValue::Number(4096.0)),
            formula: Some(Formula {
                text: "A1+1".into(),
                cached: CachedState::Present,
            }),
            number_format: Some(FormatId(7)),
            invalid: None,
        },
    );
    let columns = vec![
        Column {
            id: ColumnId::from_u128(201),
            source_col: 0,
            header: "n".into(),
            logical: LogicalType::Integer,
            norm: NormSpec::default(),
        },
        Column {
            id: ColumnId::from_u128(202),
            source_col: 1,
            header: "text".into(),
            logical: LogicalType::Text,
            norm: NormSpec::default(),
        },
    ];
    let cells = vec![
        ColumnData {
            values: ColumnValues::Integer(ints),
            sparse: int_sparse,
        },
        ColumnData {
            values: ColumnValues::Text(texts),
            sparse: BTreeMap::new(),
        },
    ];
    let source_rows: Vec<u32> = (0..rows).map(|i| u32::try_from(i).unwrap_or(0)).collect();
    let mut row_classes = vec![RowClass::Data; rows];
    if let Some(first) = row_classes.first_mut() {
        *first = RowClass::Header;
    }
    Dataset {
        id: DatasetId::from_u128(203),
        sheet: SheetId::from_u128(204),
        region: Region::new(0, 0, u32::try_from(rows.saturating_sub(1)).unwrap_or(0), 1)
            .unwrap_or_else(|e| panic!("{e}")),
        columns,
        source_rows,
        row_classes,
        cells,
        base_hash: Sha256([0; 32]),
    }
    .with_base_hash()
}

#[test]
fn dataset_chunks_save_reopen_and_page() {
    let dir = tempdir();
    let db = dir.path().join("project.db");
    let dataset = synthetic_dataset(5000);
    {
        let mut store = match ProjectStore::open(&db) {
            Ok(s) => s,
            Err(e) => panic!("open: {e}"),
        };
        let payload = json!({"test": "save_dataset"});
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
        if store.verify_chunks().ok() != Some(4) {
            panic!("expected 4 chunks");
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
    let page = match store.dataset_page(dataset.id, Revision(0), PageReq::new(4090, 15)) {
        Ok(p) => p,
        Err(e) => panic!("page: {e}"),
    };
    assert_eq!(page.total, 5000);
    assert_eq!(page.items.len(), 15);
    let first = page.items.first();
    assert_eq!(first.map(|r| r.source_row), Some(4090));
    let last = page.items.last();
    assert_eq!(last.map(|r| r.source_row), Some(4104));
}
