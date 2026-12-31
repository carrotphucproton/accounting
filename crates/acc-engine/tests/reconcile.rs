#[path = "common/reference.rs"]
mod reference;

use acc_engine::{reconcile, validate_config};
use acc_model::{
    CancelToken, Column, ColumnData, ColumnId, ColumnSpec, ColumnValues, ComparePair, Dataset,
    DatasetId, DatasetView, KeyPair, LogicalType, NormSpec, Normalized, Outcome, PassId, PassKind,
    ReconConfig, ReconPass, Region, Revision, RowClass, RowId, RunResult, SheetId, SideRef,
    TableSpec,
};
use reference::{RefConfig, RefPass, RefRow, reference_reconcile};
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

fn pass(id: &str, kind: PassKind, keys: Vec<KeyPair>, auto: Option<bool>) -> ReconPass {
    ReconPass {
        id: PassId(id.into()),
        kind,
        identity: true,
        keys,
        profile: None,
        auto_confirm: auto,
    }
}

fn key(a: &str, b: &str) -> KeyPair {
    KeyPair {
        a: a.into(),
        b: b.into(),
    }
}

fn config(a: u128, b: u128, passes: Vec<ReconPass>) -> ReconConfig {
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
        passes,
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

fn outcome_map(result: &RunResult) -> (BTreeMap<RowId, Outcome>, BTreeMap<RowId, Outcome>) {
    let mut a = BTreeMap::new();
    let mut b = BTreeMap::new();
    for item in &result.outcomes_a {
        a.insert(item.row, item.outcome);
    }
    for item in &result.outcomes_b {
        b.insert(item.row, item.outcome);
    }
    (a, b)
}

#[test]
fn t08_duplicate_keys_are_ambiguous() {
    let cfg = config(
        10,
        20,
        vec![pass("p1", PassKind::Exact, vec![key("no", "no")], None)],
    );
    let a = view(10, &[("X", "10"), ("X", "10")]);
    let b = view(20, &[("X", "10")]);
    let valid = validate_config(&cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let result =
        reconcile(&valid, &a, &b, &[], &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    let (oa, ob) = outcome_map(&result);
    assert_eq!(oa.get(&RowId(0)), Some(&Outcome::Ambiguous));
    assert_eq!(oa.get(&RowId(1)), Some(&Outcome::Ambiguous));
    assert_eq!(ob.get(&RowId(0)), Some(&Outcome::Ambiguous));
    assert!(result.groups.is_empty());
}

#[test]
fn t09_second_equal_record_after_normalization_is_ambiguous() {
    let mut p = pass(
        "p1",
        PassKind::Normalized,
        vec![key("no", "no")],
        Some(true),
    );
    p.profile = Some(acc_model::ProfileId("trim_case_nfc".into()));
    let cfg = config(10, 20, vec![p]);
    let a = view(10, &[("X", "10")]);
    let b = view(20, &[("X", "10"), ("X ", "10")]);
    let valid = validate_config(&cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let result =
        reconcile(&valid, &a, &b, &[], &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    let (oa, ob) = outcome_map(&result);
    assert!(oa.values().all(|o| *o == Outcome::Ambiguous));
    assert!(ob.values().all(|o| *o == Outcome::Ambiguous));
}

#[test]
fn t10_two_identity_passes_point_to_different_partners() {
    let cfg = config(
        10,
        20,
        vec![
            pass("p1", PassKind::Exact, vec![key("no", "no")], None),
            pass("p2", PassKind::Exact, vec![key("amount", "amount")], None),
        ],
    );
    let a = view(10, &[("X", "10")]);
    let b = view(20, &[("X", "20"), ("Z", "10")]);
    let valid = validate_config(&cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let result =
        reconcile(&valid, &a, &b, &[], &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    let (oa, ob) = outcome_map(&result);
    assert_eq!(oa.get(&RowId(0)), Some(&Outcome::Ambiguous));
    assert!(ob.values().all(|o| *o == Outcome::Ambiguous));
}

#[test]
fn unique_pair_matches_or_conflicts_on_compare() {
    let cfg = config(
        10,
        20,
        vec![pass("p1", PassKind::Exact, vec![key("no", "no")], None)],
    );
    let a = view(10, &[("X", "10"), ("Y", "5")]);
    let b = view(20, &[("X", "10"), ("Y", "6")]);
    let valid = validate_config(&cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let result =
        reconcile(&valid, &a, &b, &[], &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    let (oa, ob) = outcome_map(&result);
    assert_eq!(oa.get(&RowId(0)), Some(&Outcome::Matched));
    assert_eq!(ob.get(&RowId(0)), Some(&Outcome::Matched));
    assert_eq!(oa.get(&RowId(1)), Some(&Outcome::Conflict));
    assert_eq!(ob.get(&RowId(1)), Some(&Outcome::Conflict));
}

fn lcg(state: &mut u64) -> u64 {
    *state = state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    *state
}

fn diff_case(seed: u64, count_a: usize, count_b: usize) -> (DatasetView, DatasetView) {
    let mut s = seed;
    let keys = ["A", "B", "C"];
    let amounts = ["10", "20", "30"];
    let make = |dataset: u128, count: usize, state: &mut u64| {
        let rows: Vec<(String, String)> = (0..count)
            .map(|_| {
                let k = keys
                    .get(usize::try_from(lcg(state) % 3).unwrap_or(0))
                    .copied()
                    .unwrap_or("A");
                let amt = amounts
                    .get(usize::try_from(lcg(state) % 3).unwrap_or(0))
                    .copied()
                    .unwrap_or("10");
                (k.to_string(), amt.to_string())
            })
            .collect();
        let pairs: Vec<(&str, &str)> = rows.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        view(dataset, &pairs)
    };
    let a = make(10, count_a, &mut s);
    let b = make(20, count_b, &mut s);
    (a, b)
}

#[test]
fn differential_against_reference_for_exact_and_composite() {
    let mut seed = 42u64;
    for case in 0..200u64 {
        let count_a = usize::try_from(lcg(&mut seed) % 5 + 1).unwrap_or(1);
        let count_b = usize::try_from(lcg(&mut seed) % 5 + 1).unwrap_or(1);
        let (a, b) = diff_case(seed + case, count_a, count_b);
        let cfg = config(
            10,
            20,
            vec![pass("p1", PassKind::Exact, vec![key("no", "no")], None)],
        );
        let valid = validate_config(&cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
        let result = reconcile(&valid, &a, &b, &[], &CancelToken::new())
            .unwrap_or_else(|e| panic!("case {case}: {e:?}"));
        let (oa, ob) = outcome_map(&result);
        let ref_rows = |v: &DatasetView| -> Vec<RefRow> {
            (0..v.dataset.row_classes.len())
                .map(|row| {
                    let get = |col: usize| {
                        v.dataset
                            .cells
                            .get(col)
                            .map(|data| {
                                let col_meta = v.dataset.columns.get(col);
                                data.values.normalized_at(
                                    row,
                                    col_meta.and_then(|c| c.norm.currency.as_ref()),
                                )
                            })
                            .unwrap_or(Normalized::Missing)
                    };
                    RefRow {
                        id: RowId(u32::try_from(row).unwrap_or(0)),
                        values: [("no".to_string(), get(0)), ("amount".to_string(), get(1))]
                            .into_iter()
                            .collect(),
                        excluded: false,
                    }
                })
                .collect()
        };
        let ref_cfg = RefConfig {
            required: Vec::new(),
            passes: vec![RefPass {
                id: "p1".into(),
                identity: true,
                auto_confirm: true,
                keys: vec![("no".into(), "no".into())],
                loose: false,
            }],
            compare: vec![("amount".into(), "amount".into())],
        };
        let ref_result = reference_reconcile(&ref_rows(&a), &ref_rows(&b), &ref_cfg);
        assert_eq!(oa, ref_result.outcomes_a, "case {case} side A");
        assert_eq!(ob, ref_result.outcomes_b, "case {case} side B");
    }
}

#[test]
fn composite_key_matches_on_full_tuple() {
    let cfg = config(
        10,
        20,
        vec![pass(
            "p1",
            PassKind::Composite,
            vec![key("no", "no"), key("amount", "amount")],
            None,
        )],
    );
    let a = view(10, &[("X", "10"), ("X", "20")]);
    let b = view(20, &[("X", "10"), ("X", "20")]);
    let valid = validate_config(&cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let result =
        reconcile(&valid, &a, &b, &[], &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    let (oa, ob) = outcome_map(&result);
    assert!(oa.values().all(|o| *o == Outcome::Matched));
    assert!(ob.values().all(|o| *o == Outcome::Matched));
    assert_eq!(result.groups.len(), 2);
}

#[test]
fn guard_collision_marks_whole_guard_group_ambiguous() {
    let cfg = config(
        10,
        20,
        vec![pass("p1", PassKind::Exact, vec![key("no", "no")], None)],
    );
    let a = view(10, &[("X-1", "10"), ("X1", "10")]);
    let b = view(20, &[("X1", "10")]);
    let valid = validate_config(&cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let result =
        reconcile(&valid, &a, &b, &[], &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    let (oa, ob) = outcome_map(&result);
    assert!(oa.values().all(|o| *o == Outcome::Ambiguous));
    assert!(ob.values().all(|o| *o == Outcome::Ambiguous));
}

#[test]
fn guard_key_is_computed_for_each_pass_keys() {
    let cfg = config(
        10,
        20,
        vec![
            pass("p1", PassKind::Exact, vec![key("no", "no")], None),
            pass("p2", PassKind::Exact, vec![key("amount", "amount")], None),
        ],
    );
    let a = view(10, &[("A1", "1.01"), ("A2", "101")]);
    let b = view(20, &[("B1", "101")]);
    let valid = validate_config(&cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let result =
        reconcile(&valid, &a, &b, &[], &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    let (oa, ob) = outcome_map(&result);
    assert!(oa.values().all(|o| *o == Outcome::Ambiguous));
    assert!(ob.values().all(|o| *o == Outcome::Ambiguous));
}

fn config_with_group(
    a: u128,
    b: u128,
    passes: Vec<ReconPass>,
    group: acc_model::GroupConfig,
) -> ReconConfig {
    let mut cfg = config(a, b, passes);
    cfg.group = Some(group);
    cfg
}

#[test]
fn t11_group_sum_matches_or_conflicts() {
    let group = acc_model::GroupConfig {
        keys: vec![key("no", "no")],
        tolerance: Default::default(),
        auto_confirm: true,
    };
    let cfg = config_with_group(
        10,
        20,
        vec![pass("p1", PassKind::Exact, vec![key("no", "no")], None)],
        group.clone(),
    );
    let valid = validate_config(&cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    // A has one row; B has three rows summing to the same amount.
    let a = view(10, &[("G1", "30")]);
    let b = view(20, &[("G1", "10"), ("G1", "10"), ("G1", "10")]);
    let result =
        reconcile(&valid, &a, &b, &[], &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    let (oa, ob) = outcome_map(&result);
    assert!(oa.values().all(|o| *o == Outcome::GroupMatched));
    assert!(ob.values().all(|o| *o == Outcome::GroupMatched));
    assert_eq!(result.groups.len(), 1);

    // Off by one -> Conflict.
    let b_bad = view(20, &[("G1", "10"), ("G1", "10"), ("G1", "11")]);
    let bad =
        reconcile(&valid, &a, &b_bad, &[], &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    let (oa, ob) = outcome_map(&bad);
    assert!(oa.values().all(|o| *o == Outcome::Conflict));
    assert!(ob.values().all(|o| *o == Outcome::Conflict));
}

#[test]
fn t23_group_keys_differ_loosely_is_ambiguous_not_group() {
    let cfg = config_with_group(
        10,
        20,
        vec![pass("p1", PassKind::Exact, vec![key("no", "no")], None)],
        acc_model::GroupConfig {
            keys: vec![key("no", "no")],
            tolerance: Default::default(),
            auto_confirm: true,
        },
    );
    let valid = validate_config(&cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let a = view(10, &[("HD01", "20")]);
    let b = view(20, &[("HD01", "10"), ("hd01 ", "10")]);
    let result =
        reconcile(&valid, &a, &b, &[], &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    let (oa, ob) = outcome_map(&result);
    assert!(oa.values().all(|o| *o == Outcome::Ambiguous));
    assert!(ob.values().all(|o| *o == Outcome::Ambiguous));
    assert!(result.groups.is_empty());
}

#[test]
fn other_identity_pass_key_mismatch_blocks_auto_confirm() {
    let mut cfg = config(
        10,
        20,
        vec![
            pass("p1", PassKind::Exact, vec![key("no", "no")], None),
            pass("p2", PassKind::Exact, vec![key("amount", "amount")], None),
        ],
    );
    cfg.compare.clear();
    let a = view(10, &[("X", "10")]);
    let b = view(20, &[("X", "20")]);
    let valid = validate_config(&cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let result =
        reconcile(&valid, &a, &b, &[], &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    let (oa, ob) = outcome_map(&result);
    assert_eq!(oa.get(&RowId(0)), Some(&Outcome::PendingReview));
    assert_eq!(ob.get(&RowId(0)), Some(&Outcome::PendingReview));
}

#[test]
fn fuzzy_candidates_are_potential_only_and_never_confirm() {
    let mut cfg = config(
        10,
        20,
        vec![pass("p1", PassKind::Exact, vec![key("no", "no")], None)],
    );
    cfg.fuzzy = Some(acc_model::FuzzyConfig {
        enabled: true,
        top_k: 5,
        block: vec!["amount".into()],
        min_score: 0.75,
    });
    let a = view(10, &[("INV-001", "100")]);
    let b = view(20, &[("INV-002", "100")]);
    let valid = validate_config(&cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let result =
        reconcile(&valid, &a, &b, &[], &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    let (oa, ob) = outcome_map(&result);
    assert_eq!(oa.get(&RowId(0)), Some(&Outcome::Potential));
    assert_eq!(ob.get(&RowId(0)), Some(&Outcome::Potential));
    assert!(result.groups.is_empty());
    assert_eq!(result.candidates.len(), 1);
    let cand = result
        .candidates
        .first()
        .unwrap_or_else(|| panic!("no candidate"));
    assert!(cand.score >= 0.75);
    assert!(cand.signals.contains(&acc_model::Signal::AmountEqual));
}

#[test]
fn fuzzy_below_min_score_leaves_unmatched() {
    let mut cfg = config(
        10,
        20,
        vec![pass("p1", PassKind::Exact, vec![key("no", "no")], None)],
    );
    cfg.fuzzy = Some(acc_model::FuzzyConfig {
        enabled: true,
        top_k: 5,
        block: vec!["amount".into()],
        min_score: 0.99,
    });
    let a = view(10, &[("INV-001", "100")]);
    let b = view(20, &[("INV-002", "100")]);
    let valid = validate_config(&cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let result =
        reconcile(&valid, &a, &b, &[], &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    let (oa, ob) = outcome_map(&result);
    assert_eq!(oa.get(&RowId(0)), Some(&Outcome::Unmatched));
    assert_eq!(ob.get(&RowId(0)), Some(&Outcome::Unmatched));
    assert!(result.candidates.is_empty());
}
