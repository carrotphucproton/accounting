use acc_engine::{reconcile, validate_config};
use acc_model::{
    CancelToken, Column, ColumnData, ColumnId, ColumnSpec, ColumnValues, ComparePair, Dataset,
    DatasetId, DatasetView, FuzzyConfig, GroupConfig, KeyPair, LogicalType, MatchKind, NormSpec,
    Outcome, PassId, PassKind, ReconConfig, ReconPass, Region, ReviewState, Revision, RowClass,
    SheetId, SideRef, TableSpec,
};
use std::collections::BTreeMap;

fn spec(dataset: u128) -> TableSpec {
    TableSpec {
        dataset: DatasetId::from_u128(dataset),
        sheet: SheetId::from_u128(dataset + 1),
        region: Region::new(0, 0, 5, 1).unwrap_or_else(|e| panic!("{e}")),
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

fn key(a: &str, b: &str) -> KeyPair {
    KeyPair {
        a: a.into(),
        b: b.into(),
    }
}

fn cfg() -> ReconConfig {
    ReconConfig {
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
            keys: vec![key("no", "no")],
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

fn assert_zero_false_auto(result: &acc_model::RunResult) {
    let a = view(
        10,
        &[("X", "1"), ("Y", "2"), ("Z", "3"), ("W", "4"), ("V", "5")],
    );
    let b = view(
        20,
        &[("X", "1"), ("Y", "2"), ("Z", "3"), ("W", "4"), ("V", "5")],
    );
    for group in &result.groups {
        if group.state() != ReviewState::AutoConfirmed {
            continue;
        }
        assert_eq!(group.rows_a().len(), 1, "auto pair must be 1:1");
        assert_eq!(group.rows_b().len(), 1, "auto pair must be 1:1");
        if group.kind() == MatchKind::Group {
            continue;
        }
        let Some(ra) = group.rows_a().first() else {
            continue;
        };
        let Some(rb) = group.rows_b().first() else {
            continue;
        };
        let get = |v: &DatasetView, row: acc_model::RowId| -> String {
            let col_idx = 0;
            match v.dataset.cells.get(col_idx).map(|d| {
                d.values
                    .normalized_at(usize::try_from(row.0).unwrap_or(0), None)
            }) {
                Some(acc_model::Normalized::Code(s) | acc_model::Normalized::Text(s)) => {
                    s.to_string()
                }
                _ => String::new(),
            }
        };
        assert_eq!(
            get(&a, *ra),
            get(&b, *rb),
            "auto-confirmed pair must have equal keys"
        );
    }
}

#[test]
fn golden_gate_zero_false_auto_matches() {
    // Duplicate key: nothing auto-confirmed.
    let a_dup = view(10, &[("X", "10"), ("X", "10")]);
    let b_dup = view(20, &[("X", "10")]);
    let valid = validate_config(&cfg(), &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let dup = reconcile(&valid, &a_dup, &b_dup, &[], &CancelToken::new())
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert!(dup.groups.is_empty());
    assert!(
        dup.outcomes_a
            .iter()
            .all(|o| o.outcome == Outcome::Ambiguous)
    );

    // Exact unique pair may be auto-confirmed.
    let a = view(10, &[("X", "10")]);
    let b = view(20, &[("X", "10")]);
    let matched =
        reconcile(&valid, &a, &b, &[], &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    assert_zero_false_auto(&matched);
    assert!(
        matched
            .groups
            .iter()
            .any(|g| g.state() == ReviewState::AutoConfirmed)
    );

    // Fuzzy near match never auto-confirms.
    let mut fuzzy_cfg = cfg();
    fuzzy_cfg.fuzzy = Some(FuzzyConfig {
        enabled: true,
        top_k: 5,
        block: vec!["amount".into()],
        min_score: 0.75,
    });
    let valid_fuzzy =
        validate_config(&fuzzy_cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let a_near = view(10, &[("INV-001", "100")]);
    let b_near = view(20, &[("INV-002", "100")]);
    let fuzzy = reconcile(&valid_fuzzy, &a_near, &b_near, &[], &CancelToken::new())
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert!(fuzzy.groups.is_empty());
    assert!(
        fuzzy
            .outcomes_a
            .iter()
            .all(|o| o.outcome == Outcome::Potential)
    );

    // Group sum off by one is Conflict, not auto-confirmed.
    let mut group_cfg = cfg();
    group_cfg.group = Some(GroupConfig {
        keys: vec![key("no", "no")],
        tolerance: Default::default(),
        auto_confirm: true,
    });
    let valid_group =
        validate_config(&group_cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let a_group = view(10, &[("G1", "30")]);
    let b_group = view(20, &[("G1", "10"), ("G1", "10"), ("G1", "11")]);
    let group = reconcile(&valid_group, &a_group, &b_group, &[], &CancelToken::new())
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert!(
        group
            .outcomes_a
            .iter()
            .all(|o| o.outcome == Outcome::Conflict)
    );
    assert_zero_false_auto(&group);
}
