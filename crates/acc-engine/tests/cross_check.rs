use acc_engine::{apply_cross_check, cross_check, reconcile, validate_config, validate_run_group};
use acc_model::{
    CancelToken, Column, ColumnData, ColumnId, ColumnSpec, ColumnValues, ComparePair, Dataset,
    DatasetId, DatasetView, InvariantId, KeyPair, LogicalType, NormSpec, Outcome, PassId, PassKind,
    ReconConfig, ReconPass, Region, Revision, RowClass, RowId, SheetId, SideRef, TableSpec,
};
use std::collections::BTreeMap;

fn spec(dataset: u128) -> TableSpec {
    TableSpec {
        dataset: DatasetId::from_u128(dataset),
        sheet: SheetId::from_u128(dataset + 1),
        region: Region::new(0, 0, 2, 1).unwrap_or_else(|e| panic!("{e}")),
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

fn col(id: u128, header: &str, logical: LogicalType) -> Column {
    Column {
        id: ColumnId::from_u128(id),
        source_col: u16::try_from(id).unwrap_or(0),
        header: header.into(),
        logical,
        norm: NormSpec::default(),
    }
}

fn view(dataset: u128, rows: &[(&str, &str)]) -> DatasetView {
    let n = rows.len();
    let cells = vec![
        ColumnData {
            values: ColumnValues::Code(rows.iter().map(|(no, _)| Some(Box::from(*no))).collect()),
            sparse: BTreeMap::new(),
        },
        ColumnData {
            values: ColumnValues::Decimal(
                rows.iter()
                    .map(|(_, amount)| Some(amount.parse().unwrap_or_default()))
                    .collect(),
            ),
            sparse: BTreeMap::new(),
        },
    ];
    DatasetView {
        dataset: Dataset {
            id: DatasetId::from_u128(dataset),
            sheet: SheetId::from_u128(dataset + 1),
            region: Region::new(0, 0, u32::try_from(n).unwrap_or(0), 1)
                .unwrap_or_else(|e| panic!("{e}")),
            columns: vec![
                col(1, "no", LogicalType::Code),
                col(2, "amount", LogicalType::Decimal),
            ],
            source_rows: (0..n).map(|i| u32::try_from(i + 1).unwrap_or(0)).collect(),
            row_classes: vec![RowClass::Data; n],
            cells,
            base_hash: acc_model::Sha256([0; 32]),
        },
        revision: Revision(0),
        head_revision: Revision(0),
    }
}

fn config(a: u128, b: u128) -> ReconConfig {
    ReconConfig {
        side_a: SideRef {
            dataset: DatasetId::from_u128(a),
            revision: Revision(0),
        },
        side_b: SideRef {
            dataset: DatasetId::from_u128(b),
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
    }
}

#[test]
fn t27_double_claim_demotes_pairs_and_i11_reports_before_apply() {
    let a = view(10, &[("INV-1", "100")]);
    let b1 = view(20, &[("INV-1", "100")]);
    let b2 = view(30, &[("INV-1", "100")]);
    let cfg1 = config(10, 20);
    let cfg2 = config(10, 30);
    let valid1 = validate_config(&cfg1, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let valid2 = validate_config(&cfg2, &spec(10), &spec(30)).unwrap_or_else(|e| panic!("{e:?}"));
    let run1 =
        reconcile(&valid1, &a, &b1, &[], &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    let run2 =
        reconcile(&valid2, &a, &b2, &[], &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(
        run1.outcomes_a
            .iter()
            .all(|o| o.outcome == Outcome::Matched)
    );
    assert!(
        run2.outcomes_a
            .iter()
            .all(|o| o.outcome == Outcome::Matched)
    );

    let mut runs = vec![run1, run2];
    let report_before = validate_run_group(&runs);
    assert!(
        report_before
            .violations
            .iter()
            .any(|v| v.invariant == InvariantId::I11)
    );

    let deltas = cross_check(&runs);
    assert_eq!(deltas.len(), 2);
    assert!(deltas.iter().all(|d| d.flag.as_ref() == "DoubleClaim"
        && d.to == Outcome::PendingReview
        && d.rows_a == vec![RowId(0)]));

    apply_cross_check(&mut runs, &deltas);
    assert!(runs.iter().all(|run| {
        run.outcomes_a
            .iter()
            .all(|o| o.outcome == Outcome::PendingReview)
    }));
    assert!(runs.iter().all(|run| {
        run.groups
            .iter()
            .all(|g| g.outcome() == Outcome::PendingReview)
    }));
    let report_after = validate_run_group(&runs);
    assert!(
        !report_after
            .violations
            .iter()
            .any(|v| v.invariant == InvariantId::I11)
    );
}

#[test]
fn single_run_has_no_cross_check_delta() {
    let a = view(10, &[("INV-1", "100")]);
    let b = view(20, &[("INV-1", "100")]);
    let cfg = config(10, 20);
    let valid = validate_config(&cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let run =
        reconcile(&valid, &a, &b, &[], &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(cross_check(&[run]).is_empty());
}
