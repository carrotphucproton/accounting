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

fn typed_view(columns: Vec<Column>, cells: Vec<ColumnData>, classes: Vec<RowClass>) -> DatasetView {
    let n = u32::try_from(classes.len()).unwrap_or(0);
    DatasetView {
        dataset: Dataset {
            id: DatasetId::from_u128(11),
            sheet: SheetId::from_u128(12),
            region: Region::new(0, 0, n.saturating_sub(1), 1).unwrap_or_else(|e| panic!("{e}")),
            columns,
            source_rows: (0..n).collect(),
            row_classes: classes,
            cells,
            base_hash: acc_model::Sha256([0; 32]),
        },
        revision: Revision(0),
        head_revision: Revision(0),
    }
}

fn column(id: u128, header: &str, logical: acc_model::LogicalType, norm: NormSpec) -> Column {
    Column {
        id: ColumnId::from_u128(id),
        source_col: u16::try_from(id).unwrap_or(0),
        header: header.into(),
        logical,
        norm,
    }
}

#[test]
fn exact_inverse_preserves_large_decimal_and_integer() {
    let large: rust_decimal::Decimal = "12345678901234567890.123456789".parse().unwrap_or_default();
    let integer: i64 = 5_000_000_000;
    let start = typed_view(
        vec![
            column(
                1,
                "amount",
                acc_model::LogicalType::Decimal,
                NormSpec::default(),
            ),
            column(
                2,
                "count",
                acc_model::LogicalType::Integer,
                NormSpec {
                    profile: acc_model::ProfileId("integer".into()),
                    ..NormSpec::default()
                },
            ),
        ],
        vec![
            ColumnData {
                values: ColumnValues::Decimal(vec![Some(large)]),
                sparse: BTreeMap::new(),
            },
            ColumnData {
                values: ColumnValues::Integer(vec![Some(integer)]),
                sparse: BTreeMap::new(),
            },
        ],
        vec![RowClass::Data],
    );
    let start_hash = dataset_hash(&start);
    let dec_hash =
        cell_hash(&start, &ColumnId::from_u128(1), RowId(0)).unwrap_or_else(|| panic!("hash"));
    let dec_patch = PatchSet {
        id: PatchSetId::from_u128(201),
        dataset: DatasetId::from_u128(11),
        kind: PatchKind::Forward,
        ops: vec![PatchOp::SetCell {
            row: RowId(0),
            column: ColumnId::from_u128(1),
            expected: dec_hash,
            new: RawValue::Number(1.5),
        }],
        origin: Origin::System,
        applied_revision: None,
        reverts: None,
    };
    let applied = apply_patch(&start, &dec_patch).unwrap_or_else(|e| panic!("{e:?}"));
    let undone = apply_patch(&applied.view, &applied.inverse).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(dataset_hash(&undone.view), start_hash);

    let int_hash =
        cell_hash(&start, &ColumnId::from_u128(2), RowId(0)).unwrap_or_else(|| panic!("hash"));
    let int_patch = PatchSet {
        id: PatchSetId::from_u128(202),
        dataset: DatasetId::from_u128(11),
        kind: PatchKind::Forward,
        ops: vec![PatchOp::SetCell {
            row: RowId(0),
            column: ColumnId::from_u128(2),
            expected: int_hash,
            new: RawValue::Number(2.0),
        }],
        origin: Origin::System,
        applied_revision: None,
        reverts: None,
    };
    let applied = apply_patch(&start, &int_patch).unwrap_or_else(|e| panic!("{e:?}"));
    let undone = apply_patch(&applied.view, &applied.inverse).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(dataset_hash(&undone.view), start_hash);
}

#[test]
fn exclude_requires_data_and_undo_restores_hash() {
    let base = view();
    for class in [RowClass::TotalRow, RowClass::Blank] {
        let mut v = base.clone();
        if let Some(slot) = v.dataset.row_classes.first_mut() {
            *slot = class;
        }
        let before = dataset_hash(&v);
        let expected = row_hash(&v, RowId(0)).unwrap_or_else(|| panic!("hash"));
        let patch = PatchSet {
            id: PatchSetId::from_u128(301),
            dataset: DatasetId::from_u128(10),
            kind: PatchKind::Forward,
            ops: vec![PatchOp::ExcludeRow {
                row: RowId(0),
                expected,
                reason: "test".into(),
            }],
            origin: Origin::System,
            applied_revision: None,
            reverts: None,
        };
        assert_eq!(
            apply_patch(&v, &patch).err().map(|e| e.code),
            Some("PAT-4001")
        );
        assert_eq!(dataset_hash(&v), before);
    }
    let before = dataset_hash(&base);
    let expected = row_hash(&base, RowId(0)).unwrap_or_else(|| panic!("hash"));
    let patch = PatchSet {
        id: PatchSetId::from_u128(302),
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
    let applied = apply_patch(&base, &patch).unwrap_or_else(|e| panic!("{e:?}"));
    let undone = apply_patch(&applied.view, &applied.inverse).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(dataset_hash(&undone.view), before);
}

#[test]
fn empty_patch_is_rejected() {
    let start = view();
    let before = dataset_hash(&start);
    let patch = PatchSet {
        id: PatchSetId::from_u128(401),
        dataset: DatasetId::from_u128(10),
        kind: PatchKind::Forward,
        ops: Vec::new(),
        origin: Origin::System,
        applied_revision: None,
        reverts: None,
    };
    assert_eq!(
        apply_patch(&start, &patch).err().map(|e| e.code),
        Some("PAT-4001")
    );
    assert_eq!(dataset_hash(&start), before);
}

#[test]
fn decimal_with_currency_and_money_columns_support_number_and_text() {
    let money_norm = NormSpec {
        decimal_separator: Some('.'),
        currency: Some(acc_model::CurrencyCode::new("VND")),
        ..NormSpec::default()
    };
    let start = typed_view(
        vec![
            column(
                1,
                "decimal_col",
                acc_model::LogicalType::Decimal,
                money_norm.clone(),
            ),
            column(2, "money_col", acc_model::LogicalType::Money, money_norm),
        ],
        vec![
            ColumnData {
                values: ColumnValues::Decimal(vec![Some("1.00".parse().unwrap_or_default())]),
                sparse: BTreeMap::new(),
            },
            ColumnData {
                values: ColumnValues::Money(vec![Some("1.00".parse().unwrap_or_default())]),
                sparse: BTreeMap::new(),
            },
        ],
        vec![RowClass::Data],
    );
    for (column_id, raw) in [
        (1u128, RawValue::Number(5.0)),
        (1, RawValue::Text("6.5".into())),
        (2, RawValue::Number(7.0)),
        (2, RawValue::Text("8.25".into())),
    ] {
        let view = start.clone();
        let expected = cell_hash(&view, &ColumnId::from_u128(column_id), RowId(0))
            .unwrap_or_else(|| panic!("hash"));
        let patch = PatchSet {
            id: PatchSetId::from_u128(500 + column_id),
            dataset: DatasetId::from_u128(11),
            kind: PatchKind::Forward,
            ops: vec![PatchOp::SetCell {
                row: RowId(0),
                column: ColumnId::from_u128(column_id),
                expected,
                new: raw,
            }],
            origin: Origin::System,
            applied_revision: None,
            reverts: None,
        };
        let applied = apply_patch(&view, &patch).unwrap_or_else(|e| panic!("{e:?}"));
        let undone =
            apply_patch(&applied.view, &applied.inverse).unwrap_or_else(|e| panic!("undo: {e:?}"));
        assert_eq!(dataset_hash(&undone.view), dataset_hash(&view));
    }
}

#[test]
fn empty_cell_roundtrip_for_all_column_types() {
    let cases: Vec<(Column, ColumnData, RawValue)> = vec![
        (
            column(1, "text", acc_model::LogicalType::Text, NormSpec::default()),
            ColumnData {
                values: ColumnValues::Text(vec![None]),
                sparse: BTreeMap::new(),
            },
            RawValue::Text("x".into()),
        ),
        (
            column(2, "code", acc_model::LogicalType::Code, NormSpec::default()),
            ColumnData {
                values: ColumnValues::Code(vec![None]),
                sparse: BTreeMap::new(),
            },
            RawValue::Text("007".into()),
        ),
        (
            column(
                3,
                "decimal",
                acc_model::LogicalType::Decimal,
                NormSpec::default(),
            ),
            ColumnData {
                values: ColumnValues::Decimal(vec![None]),
                sparse: BTreeMap::new(),
            },
            RawValue::Number(1.5),
        ),
        (
            column(
                4,
                "date",
                acc_model::LogicalType::Date,
                NormSpec {
                    date_pattern: Some("dd/MM/yyyy".into()),
                    ..NormSpec::default()
                },
            ),
            ColumnData {
                values: ColumnValues::Date(vec![None]),
                sparse: BTreeMap::new(),
            },
            RawValue::Text("01/02/2026".into()),
        ),
        (
            column(
                5,
                "datetime",
                acc_model::LogicalType::DateTime,
                NormSpec::default(),
            ),
            ColumnData {
                values: ColumnValues::DateTime(vec![None]),
                sparse: BTreeMap::new(),
            },
            RawValue::IsoDateTime("2026-01-01T10:00:00".into()),
        ),
        (
            column(6, "bool", acc_model::LogicalType::Bool, NormSpec::default()),
            ColumnData {
                values: ColumnValues::Bool(vec![None]),
                sparse: BTreeMap::new(),
            },
            RawValue::Bool(true),
        ),
    ];
    for (column, data, raw) in cases {
        let column_id = column.id;
        let start = typed_view(vec![column], vec![data], vec![RowClass::Data]);
        let start_hash = dataset_hash(&start);
        let expected = cell_hash(&start, &column_id, RowId(0)).unwrap_or_else(|| panic!("hash"));
        let patch = PatchSet {
            id: PatchSetId::from_u128(600),
            dataset: DatasetId::from_u128(11),
            kind: PatchKind::Forward,
            ops: vec![PatchOp::SetCell {
                row: RowId(0),
                column: column_id,
                expected,
                new: raw,
            }],
            origin: Origin::System,
            applied_revision: None,
            reverts: None,
        };
        let applied = apply_patch(&start, &patch).unwrap_or_else(|e| panic!("{e:?}"));
        let undone =
            apply_patch(&applied.view, &applied.inverse).unwrap_or_else(|e| panic!("undo: {e:?}"));
        assert_eq!(dataset_hash(&undone.view), start_hash);
    }
}
