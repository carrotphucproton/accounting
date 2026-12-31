use acc_engine::{apply_patch, cell_hash, dataset_hash, row_hash};
use acc_model::{
    Column, ColumnData, ColumnId, ColumnValues, Dataset, DatasetId, DatasetView, NormSpec, Origin,
    PatchKind, PatchOp, PatchSet, PatchSetId, RawValue, Region, Revision, RowClass, RowId, SheetId,
};
use std::collections::BTreeMap;

fn view() -> DatasetView {
    DatasetView {
        dataset: Dataset {
            id: DatasetId::from_u128(10),
            sheet: SheetId::from_u128(11),
            region: Region::new(0, 0, 1, 1).unwrap_or_else(|e| panic!("{e}")),
            columns: vec![
                Column {
                    id: ColumnId::from_u128(1),
                    source_col: 0,
                    header: "name".into(),
                    logical: acc_model::LogicalType::Text,
                    norm: NormSpec::default(),
                },
                Column {
                    id: ColumnId::from_u128(2),
                    source_col: 1,
                    header: "amount".into(),
                    logical: acc_model::LogicalType::Decimal,
                    norm: NormSpec::default(),
                },
            ],
            source_rows: vec![1, 2],
            row_classes: vec![RowClass::Data, RowClass::Data],
            cells: vec![
                ColumnData {
                    values: ColumnValues::Text(vec![
                        Some(Box::from(" abc ")),
                        Some(Box::from("ok")),
                    ]),
                    sparse: BTreeMap::new(),
                },
                ColumnData {
                    values: ColumnValues::Decimal(vec![
                        Some("10".parse().unwrap_or_default()),
                        Some("20".parse().unwrap_or_default()),
                    ]),
                    sparse: BTreeMap::new(),
                },
            ],
            base_hash: acc_model::Sha256([0; 32]),
        },
        revision: Revision(0),
        head_revision: Revision(0),
    }
}

fn set_patch(expected: acc_model::Sha256, new: &str) -> PatchSet {
    PatchSet {
        id: PatchSetId::from_u128(100),
        dataset: DatasetId::from_u128(10),
        kind: PatchKind::Forward,
        ops: vec![PatchOp::SetCell {
            row: RowId(0),
            column: ColumnId::from_u128(1),
            expected,
            new: RawValue::Text(new.into()),
        }],
        origin: Origin::System,
        applied_revision: None,
        reverts: None,
    }
}

#[test]
fn t19_apply_undo_redo_returns_exactly_to_hashes() {
    let start = view();
    let start_hash = dataset_hash(&start);
    let expected = cell_hash(&start, &ColumnId::from_u128(1), RowId(0))
        .unwrap_or_else(|| panic!("missing cell hash"));
    let patch = set_patch(expected, "abc");
    let applied = apply_patch(&start, &patch).unwrap_or_else(|e| panic!("{e:?}"));
    assert_ne!(applied.before_hash, applied.after_hash);
    assert_eq!(dataset_hash(&applied.view), applied.after_hash);

    let undone =
        apply_patch(&applied.view, &applied.inverse).unwrap_or_else(|e| panic!("undo: {e:?}"));
    assert_eq!(dataset_hash(&undone.view), start_hash);

    let redone = apply_patch(&undone.view, &patch).unwrap_or_else(|e| panic!("redo: {e:?}"));
    assert_eq!(dataset_hash(&redone.view), applied.after_hash);
}

#[test]
fn stale_hash_is_rejected_and_nothing_changes() {
    let start = view();
    let before = dataset_hash(&start);
    let patch = set_patch(acc_model::Sha256([7; 32]), "abc");
    let error = apply_patch(&start, &patch).err();
    assert_eq!(error.map(|e| e.code), Some("PAT-4001"));
    assert_eq!(dataset_hash(&start), before);
}

#[test]
fn all_ops_apply_or_none() {
    let start = view();
    let before = dataset_hash(&start);
    let expected = cell_hash(&start, &ColumnId::from_u128(1), RowId(0))
        .unwrap_or_else(|| panic!("missing cell hash"));
    let patch = PatchSet {
        id: PatchSetId::from_u128(101),
        dataset: DatasetId::from_u128(10),
        kind: PatchKind::Forward,
        ops: vec![
            PatchOp::SetCell {
                row: RowId(0),
                column: ColumnId::from_u128(1),
                expected,
                new: RawValue::Text("changed".into()),
            },
            PatchOp::SetCell {
                row: RowId(1),
                column: ColumnId::from_u128(1),
                expected: acc_model::Sha256([9; 32]),
                new: RawValue::Text("bad".into()),
            },
        ],
        origin: Origin::System,
        applied_revision: None,
        reverts: None,
    };
    assert!(apply_patch(&start, &patch).is_err());
    assert_eq!(dataset_hash(&start), before);
}

#[test]
fn exclude_and_restore_round_trip() {
    let start = view();
    let start_hash = dataset_hash(&start);
    let expected = row_hash(&start, RowId(0)).unwrap_or_else(|| panic!("missing row hash"));
    let patch = PatchSet {
        id: PatchSetId::from_u128(102),
        dataset: DatasetId::from_u128(10),
        kind: PatchKind::Forward,
        ops: vec![PatchOp::ExcludeRow {
            row: RowId(0),
            expected,
            reason: "duplicate".into(),
        }],
        origin: Origin::System,
        applied_revision: None,
        reverts: None,
    };
    let applied = apply_patch(&start, &patch).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(
        applied.view.dataset.row_classes.first(),
        Some(&RowClass::Excluded)
    );
    let undone =
        apply_patch(&applied.view, &applied.inverse).unwrap_or_else(|e| panic!("undo: {e:?}"));
    assert_eq!(dataset_hash(&undone.view), start_hash);
}
