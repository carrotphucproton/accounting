use acc_engine::{validate_config, validate_run};
use acc_model::{
    Column, ColumnData, ColumnId, ColumnPair, ColumnSpec, ColumnValues, ComparePair, Dataset,
    DatasetId, DatasetView, FieldDiff, GroupId, InvariantId, KeyPair, LogicalType, MatchGroup,
    MatchKind, NormSpec, Origin, Outcome, PassId, PassKind, Proof, ReconConfig, ReconPass, Region,
    ReviewState, Revision, RowClass, RowId, RowOutcome, RunResult, SheetId, SideRef, TableSpec,
};
use std::collections::BTreeMap;

fn spec(dataset: u128) -> TableSpec {
    TableSpec {
        dataset: DatasetId::from_u128(dataset),
        sheet: SheetId::from_u128(dataset + 1),
        region: Region::new(0, 0, 1, 1).unwrap_or_else(|e| panic!("{e}")),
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

fn view(dataset: u128, amounts: [&str; 2]) -> DatasetView {
    let cells = vec![
        ColumnData {
            values: ColumnValues::Code(vec![Some(Box::from("X")), Some(Box::from("Y"))]),
            sparse: BTreeMap::new(),
        },
        ColumnData {
            values: ColumnValues::Decimal(amounts.iter().map(|v| v.parse().ok()).collect()),
            sparse: BTreeMap::new(),
        },
    ];
    DatasetView {
        dataset: Dataset {
            id: DatasetId::from_u128(dataset),
            sheet: SheetId::from_u128(dataset + 1),
            region: Region::new(0, 0, 1, 1).unwrap_or_else(|e| panic!("{e}")),
            columns: vec![
                col(1, "no", LogicalType::Code),
                col(2, "amount", LogicalType::Decimal),
            ],
            source_rows: vec![1, 2],
            row_classes: vec![RowClass::Data, RowClass::Data],
            cells,
            base_hash: acc_model::Sha256([0; 32]),
        },
        revision: Revision(0),
        head_revision: Revision(0),
    }
}

fn config(auto_confirm: Option<bool>) -> ReconConfig {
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
            keys: vec![KeyPair {
                a: "no".into(),
                b: "no".into(),
            }],
            profile: None,
            auto_confirm,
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

fn outcomes_all_unmatched() -> RunResult {
    RunResult {
        outcomes_a: vec![
            RowOutcome {
                row: RowId(0),
                outcome: Outcome::Unmatched,
            },
            RowOutcome {
                row: RowId(1),
                outcome: Outcome::Unmatched,
            },
        ],
        outcomes_b: vec![
            RowOutcome {
                row: RowId(0),
                outcome: Outcome::Unmatched,
            },
            RowOutcome {
                row: RowId(1),
                outcome: Outcome::Unmatched,
            },
        ],
        groups: Vec::new(),
        candidates: Vec::new(),
        diagnostics: Vec::new(),
    }
}

fn group(a: u32, b: u32, state: ReviewState, diffs: Vec<FieldDiff>) -> MatchGroup {
    group_many(
        MatchKind::Exact,
        state,
        vec![RowId(a)],
        vec![RowId(b)],
        diffs,
    )
}

fn group_many(
    kind: MatchKind,
    state: ReviewState,
    a: Vec<RowId>,
    b: Vec<RowId>,
    diffs: Vec<FieldDiff>,
) -> MatchGroup {
    let proof = Proof {
        pass: PassId("p1".into()),
        key: vec![(
            ColumnPair {
                a: ColumnId::from_u128(1),
                b: ColumnId::from_u128(1),
            },
            "X".into(),
        )],
        steps: Vec::new(),
        uniqueness: (1, 1),
        aggregate: None,
        origin: Origin::System,
    };
    MatchGroup::new(GroupId::from_u128(900), kind, state, a, b, proof, diffs)
        .unwrap_or_else(|e| panic!("{e}"))
}

fn has(report: &acc_model::ValidationReport, id: InvariantId) -> bool {
    report.violations.iter().any(|v| v.invariant == id)
}

#[test]
fn valid_result_passes() {
    let cfg = config(None);
    let a = view(10, ["10.00", "20.00"]);
    let b = view(20, ["10.00", "20.00"]);
    let valid = validate_config(&cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let result = outcomes_all_unmatched();
    let report = validate_run(&valid, &a, &b, &result);
    assert!(report.is_valid(), "{:?}", report.violations);
}

#[test]
fn duplicated_or_missing_outcomes_are_caught() {
    let cfg = config(None);
    let a = view(10, ["10.00", "20.00"]);
    let b = view(20, ["10.00", "20.00"]);
    let valid = validate_config(&cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let mut dup = outcomes_all_unmatched();
    if let Some(first) = dup.outcomes_a.first().cloned() {
        dup.outcomes_a.push(first);
    }
    let report = validate_run(&valid, &a, &b, &dup);
    assert!(has(&report, InvariantId::I1));

    let mut missing = outcomes_all_unmatched();
    missing.outcomes_a.pop();
    let report = validate_run(&valid, &a, &b, &missing);
    assert!(has(&report, InvariantId::I1));
    assert!(has(&report, InvariantId::I2));
}

#[test]
fn auto_confirmed_group_with_compare_mismatch_is_caught() {
    let cfg = config(None);
    let a = view(10, ["10.00", "20.00"]);
    let b = view(20, ["11.00", "20.00"]);
    let valid = validate_config(&cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let mut result = outcomes_all_unmatched();
    if let Some(item) = result.outcomes_a.first_mut() {
        item.outcome = Outcome::Matched;
    }
    if let Some(item) = result.outcomes_b.first_mut() {
        item.outcome = Outcome::Matched;
    }
    result
        .groups
        .push(group(0, 0, ReviewState::AutoConfirmed, Vec::new()));
    let report = validate_run(&valid, &a, &b, &result);
    assert!(has(&report, InvariantId::I5));
}

#[test]
fn auto_confirmed_group_with_disabled_pass_is_caught() {
    let cfg = config(Some(false));
    let a = view(10, ["10.00", "20.00"]);
    let b = view(20, ["10.00", "20.00"]);
    let valid = validate_config(&cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let mut result = outcomes_all_unmatched();
    if let Some(item) = result.outcomes_a.first_mut() {
        item.outcome = Outcome::Matched;
    }
    if let Some(item) = result.outcomes_b.first_mut() {
        item.outcome = Outcome::Matched;
    }
    result
        .groups
        .push(group(0, 0, ReviewState::AutoConfirmed, Vec::new()));
    let report = validate_run(&valid, &a, &b, &result);
    assert!(has(&report, InvariantId::I5));
}

#[test]
fn row_in_two_groups_is_caught() {
    let cfg = config(None);
    let a = view(10, ["10.00", "20.00"]);
    let b = view(20, ["10.00", "20.00"]);
    let valid = validate_config(&cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let mut result = outcomes_all_unmatched();
    result
        .groups
        .push(group(0, 0, ReviewState::NeedsReview, Vec::new()));
    result
        .groups
        .push(group(0, 1, ReviewState::NeedsReview, Vec::new()));
    let report = validate_run(&valid, &a, &b, &result);
    assert!(has(&report, InvariantId::I4));
}

#[test]
fn ambiguous_row_in_auto_group_is_caught() {
    let cfg = config(None);
    let a = view(10, ["10.00", "20.00"]);
    let b = view(20, ["10.00", "20.00"]);
    let valid = validate_config(&cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let mut result = outcomes_all_unmatched();
    if let Some(item) = result.outcomes_a.first_mut() {
        item.outcome = Outcome::Ambiguous;
    }
    result
        .groups
        .push(group(0, 0, ReviewState::AutoConfirmed, Vec::new()));
    let report = validate_run(&valid, &a, &b, &result);
    assert!(has(&report, InvariantId::I8));
}

#[test]
fn unparseable_amounts_are_reported() {
    let cfg = config(None);
    let a = view(10, ["not-a-number", "20.00"]);
    let b = view(20, ["10.00", "20.00"]);
    let valid = validate_config(&cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let result = outcomes_all_unmatched();
    let report = validate_run(&valid, &a, &b, &result);
    assert_eq!(
        report.unparseable.get(&Box::<str>::from("amount")),
        Some(&1)
    );
}

#[test]
fn valid_matched_pair_passes() {
    let cfg = config(None);
    let a = view(10, ["10.00", "20.00"]);
    let b = view(20, ["10.00", "20.00"]);
    let valid = validate_config(&cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let mut result = outcomes_all_unmatched();
    if let Some(item) = result.outcomes_a.first_mut() {
        item.outcome = Outcome::Matched;
    }
    if let Some(item) = result.outcomes_b.first_mut() {
        item.outcome = Outcome::Matched;
    }
    result
        .groups
        .push(group(0, 0, ReviewState::AutoConfirmed, Vec::new()));
    let report = validate_run(&valid, &a, &b, &result);
    assert!(report.is_valid(), "{:?}", report.violations);
}

#[test]
fn same_row_id_on_a_and_b_is_not_a_duplicate_group_member() {
    let cfg = config(None);
    let a = view(10, ["10.00", "20.00"]);
    let b = view(20, ["10.00", "20.00"]);
    let valid = validate_config(&cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let mut result = outcomes_all_unmatched();
    result
        .groups
        .push(group(0, 1, ReviewState::NeedsReview, Vec::new()));
    result
        .groups
        .push(group(1, 0, ReviewState::NeedsReview, Vec::new()));
    let report = validate_run(&valid, &a, &b, &result);
    assert!(!has(&report, InvariantId::I4), "{:?}", report.violations);
}

#[test]
fn group_compare_checks_every_member() {
    let cfg = config(None);
    let a = view(10, ["10.00", "20.00"]);
    let b = view(20, ["10.00", "11.00"]);
    let valid = validate_config(&cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let mut result = outcomes_all_unmatched();
    if let Some(item) = result.outcomes_a.first_mut() {
        item.outcome = Outcome::GroupMatched;
    }
    for item in &mut result.outcomes_b {
        item.outcome = Outcome::GroupMatched;
    }
    result.groups.push(group_many(
        MatchKind::Group,
        ReviewState::AutoConfirmed,
        vec![RowId(0)],
        vec![RowId(0), RowId(1)],
        Vec::new(),
    ));
    let report = validate_run(&valid, &a, &b, &result);
    assert!(has(&report, InvariantId::I5), "{:?}", report.violations);
}

#[test]
fn header_and_total_rows_do_not_count_as_unparseable() {
    let cfg = config(None);
    let mut a = view(10, ["not-a-number", "not-a-number"]);
    a.dataset.row_classes = vec![RowClass::Header, RowClass::TotalRow];
    let b = view(20, ["10.00", "20.00"]);
    let valid = validate_config(&cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let result = outcomes_all_unmatched();
    let report = validate_run(&valid, &a, &b, &result);
    assert_eq!(report.unparseable.get(&Box::<str>::from("amount")), None);
}
