use acc_engine::{reconcile, validate_config};
use acc_model::{
    CancelToken, Column, ColumnData, ColumnId, ColumnSpec, ColumnValues, ComparePair, Dataset,
    DatasetId, DatasetView, KeyPair, LogicalType, NormSpec, PassId, PassKind, ReconConfig,
    ReconPass, Region, Revision, RowClass, SheetId, SideRef, TableSpec,
};
use std::collections::BTreeMap;
use std::time::Instant;

fn spec(dataset: u128, rows: u32) -> TableSpec {
    TableSpec {
        dataset: DatasetId::from_u128(dataset),
        sheet: SheetId::from_u128(dataset + 1),
        region: Region::new(0, 0, rows, 1).unwrap_or_else(|e| panic!("{e}")),
        header_row: 0,
        data_start_row: 1,
        total_rows: Vec::new(),
        date_1904: false,
        columns: vec![
            ColumnSpec {
                source_col: 0,
                header: "no".into(),
                logical: LogicalType::Code,
                norm: NormSpec::default(),
            },
            ColumnSpec {
                source_col: 1,
                header: "amount".into(),
                logical: LogicalType::Decimal,
                norm: NormSpec::default(),
            },
        ],
    }
}

fn view(dataset: u128, rows: u32) -> DatasetView {
    let cols = vec![
        Column {
            id: ColumnId::from_u128(1),
            source_col: 0,
            header: "no".into(),
            logical: LogicalType::Code,
            norm: NormSpec::default(),
        },
        Column {
            id: ColumnId::from_u128(2),
            source_col: 1,
            header: "amount".into(),
            logical: LogicalType::Decimal,
            norm: NormSpec::default(),
        },
    ];
    let codes: Vec<Option<Box<str>>> = (0..rows)
        .map(|i| Some(format!("INV-{i:06}").into()))
        .collect();
    let amounts: Vec<Option<rust_decimal::Decimal>> = (0..rows)
        .map(|i| Some(rust_decimal::Decimal::from(i % 1000)))
        .collect();
    DatasetView {
        dataset: Dataset {
            id: DatasetId::from_u128(dataset),
            sheet: SheetId::from_u128(dataset + 1),
            region: Region::new(0, 0, rows, 1).unwrap_or_else(|e| panic!("{e}")),
            columns: cols,
            source_rows: (0..rows).collect(),
            row_classes: vec![RowClass::Data; usize::try_from(rows).unwrap_or(0)],
            cells: vec![
                ColumnData {
                    values: ColumnValues::Code(codes),
                    sparse: BTreeMap::new(),
                },
                ColumnData {
                    values: ColumnValues::Decimal(amounts),
                    sparse: BTreeMap::new(),
                },
            ],
            base_hash: acc_model::Sha256([0; 32]),
        },
        revision: Revision(0),
        head_revision: Revision(0),
    }
}

#[test]
fn reconcile_twenty_thousand_rows_within_generous_debug_budget() {
    let rows = 20_000u32;
    let a = view(10, rows);
    let b = view(20, rows);
    let cfg = ReconConfig {
        side_a: SideRef {
            dataset: DatasetId::from_u128(10),
            revision: Revision(0),
        },
        side_b: SideRef {
            dataset: DatasetId::from_u128(20),
            revision: Revision(0),
        },
        required: Vec::new(),
        passes: vec![ReconPass {
            id: PassId("p1".into()),
            kind: PassKind::Exact,
            identity: true,
            keys: vec![KeyPair {
                a: "no".into(),
                b: "no".into(),
            }],
            profile: None,
            auto_confirm: None,
        }],
        compare: vec![ComparePair {
            a: "amount".into(),
            b: "amount".into(),
            tolerance: Default::default(),
            tolerance_days: 0,
        }],
        group: None,
        fuzzy: None,
    };
    let valid =
        validate_config(&cfg, &spec(10, rows), &spec(20, rows)).unwrap_or_else(|e| panic!("{e:?}"));
    let start = Instant::now();
    let result =
        reconcile(&valid, &a, &b, &[], &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    let elapsed = start.elapsed();
    assert!(elapsed.as_secs_f64() < 20.0, "reconcile took {elapsed:?}");
    assert_eq!(result.groups.len(), usize::try_from(rows).unwrap_or(0));
    assert!(
        result
            .outcomes_a
            .iter()
            .all(|o| o.outcome == acc_model::Outcome::Matched)
    );
}
