use acc_engine::{reconcile, validate_config};
use acc_model::{
    CancelToken, Column, ColumnData, ColumnId, ColumnSpec, ColumnValues, ComparePair, Dataset,
    DatasetId, DatasetView, FuzzyConfig, GroupConfig, KeyPair, LogicalType, MatchKind, NormSpec,
    Normalized, Outcome, PassId, PassKind, ReconConfig, ReconPass, Region, ReviewState, Revision,
    RowClass, RowId, SheetId, SideRef, TableSpec,
};
use rust_decimal::Decimal;
use std::collections::{BTreeMap, BTreeSet};

fn spec(dataset: u128) -> TableSpec {
    TableSpec {
        dataset: DatasetId::from_u128(dataset),
        sheet: SheetId::from_u128(dataset + 1),
        region: Region::new(0, 0, 5, 2).unwrap_or_else(|e| panic!("{e}")),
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
            ColumnSpec {
                source_col: 2,
                header: "tag".into(),
                logical: LogicalType::Text,
                norm: NormSpec::default(),
            },
        ],
    }
}

fn col(id: u128, header: &str, logical: LogicalType, source_col: u16) -> Column {
    Column {
        id: ColumnId::from_u128(id),
        source_col,
        header: header.into(),
        logical,
        norm: NormSpec::default(),
    }
}

fn view(dataset: u128, rows: &[(&str, &str, &str)]) -> DatasetView {
    let n = rows.len();
    let cells = vec![
        ColumnData {
            values: ColumnValues::Code(
                rows.iter().map(|(no, _, _)| Some(Box::from(*no))).collect(),
            ),
            sparse: BTreeMap::new(),
        },
        ColumnData {
            values: ColumnValues::Decimal(
                rows.iter()
                    .map(|(_, amount, _)| Some(amount.parse().unwrap_or_default()))
                    .collect(),
            ),
            sparse: BTreeMap::new(),
        },
        ColumnData {
            values: ColumnValues::Text(
                rows.iter()
                    .map(|(_, _, tag)| Some(Box::from(*tag)))
                    .collect(),
            ),
            sparse: BTreeMap::new(),
        },
    ];
    DatasetView {
        dataset: Dataset {
            id: DatasetId::from_u128(dataset),
            sheet: SheetId::from_u128(dataset + 1),
            region: Region::new(0, 0, u32::try_from(n).unwrap_or(0), 2)
                .unwrap_or_else(|e| panic!("{e}")),
            columns: vec![
                col(1, "no", LogicalType::Code, 0),
                col(2, "amount", LogicalType::Decimal, 1),
                col(3, "tag", LogicalType::Text, 2),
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

fn value_at(view: &DatasetView, header: &str, row: usize) -> Normalized {
    let Some(col_idx) = view
        .dataset
        .columns
        .iter()
        .position(|c| c.header.as_ref() == header)
    else {
        return Normalized::Missing;
    };
    let Some(column) = view.dataset.columns.get(col_idx) else {
        return Normalized::Missing;
    };
    let Some(data) = view.dataset.cells.get(col_idx) else {
        return Normalized::Missing;
    };
    data.values
        .normalized_at(row, column.norm.currency.as_ref())
}

fn canonical(value: &Normalized, profile: &str) -> Option<String> {
    let raw = match value {
        Normalized::Missing | Normalized::Invalid(_) => return None,
        Normalized::Text(s) | Normalized::Code(s) => s.to_string(),
        Normalized::Integer(n) => format!("i:{n}"),
        Normalized::Decimal(n) => format!("d:{}", n.normalize()),
        Normalized::Money { amount, .. } => format!("m:{}", amount.normalize()),
        Normalized::Date(d) => format!("date:{d}"),
        Normalized::DateTime(d) => format!("dt:{d}"),
        Normalized::Bool(b) => format!("b:{b}"),
    };
    Some(match profile {
        "trim_case_nfc" => raw
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase(),
        "code_zero_strip" => raw.trim_start_matches('0').to_string(),
        _ => raw,
    })
}

fn pass_key(
    view: &DatasetView,
    row: usize,
    keys: &[KeyPair],
    side_a: bool,
    profile: &str,
) -> Option<String> {
    let mut out = String::new();
    for pair in keys {
        let header = if side_a { &pair.a } else { &pair.b };
        let value = value_at(view, header, row);
        out.push_str(&canonical(&value, profile)?);
        out.push('\u{1f}');
    }
    (!out.is_empty()).then_some(out)
}

fn guard_key(view: &DatasetView, row: usize, keys: &[KeyPair], side_a: bool) -> Option<String> {
    let mut out = String::new();
    for pair in keys {
        let header = if side_a { &pair.a } else { &pair.b };
        let value = value_at(view, header, row);
        let text = match value {
            Normalized::Missing | Normalized::Invalid(_) => return None,
            Normalized::Text(s) | Normalized::Code(s) => s.to_string(),
            Normalized::Integer(n) => n.to_string(),
            Normalized::Decimal(n) => n.normalize().to_string(),
            Normalized::Money { amount, .. } => amount.normalize().to_string(),
            Normalized::Date(d) => d.to_string(),
            Normalized::DateTime(d) => d.to_string(),
            Normalized::Bool(b) => b.to_string(),
        };
        let folded: String = text
            .chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect();
        let trimmed = folded.trim_start_matches('0');
        let part = if trimmed.is_empty() { "0" } else { trimmed };
        out.push_str(part);
        out.push('\u{1f}');
    }
    (!out.is_empty()).then_some(out)
}

fn decimal_at(view: &DatasetView, header: &str, row: usize) -> Option<Decimal> {
    match value_at(view, header, row) {
        Normalized::Decimal(n) => Some(n),
        Normalized::Money { amount, .. } => Some(amount),
        Normalized::Integer(n) => Some(Decimal::from(n)),
        _ => None,
    }
}

fn compare_equal(left: &Normalized, right: &Normalized, tolerance: Decimal, days: i64) -> bool {
    match (left, right) {
        (Normalized::Decimal(x), Normalized::Decimal(y)) => (*x - *y).abs() <= tolerance,
        (Normalized::Money { amount: x, .. }, Normalized::Money { amount: y, .. }) => {
            (*x - *y).abs() <= tolerance
        }
        (Normalized::Integer(x), Normalized::Integer(y)) => {
            Decimal::from(*x - *y).abs() <= tolerance
        }
        (Normalized::Date(x), Normalized::Date(y)) => (*x - *y).num_days().abs() <= days,
        _ => left == right,
    }
}

fn outcome_for(result: &acc_model::RunResult, row: RowId, side_a: bool) -> Option<Outcome> {
    let outcomes = if side_a {
        &result.outcomes_a
    } else {
        &result.outcomes_b
    };
    outcomes
        .iter()
        .find(|item| item.row == row)
        .map(|item| item.outcome)
}

fn assert_zero_false_auto(
    result: &acc_model::RunResult,
    a: &DatasetView,
    b: &DatasetView,
    cfg: &ReconConfig,
) {
    let data_rows = |view: &DatasetView| -> Vec<usize> {
        view.dataset
            .row_classes
            .iter()
            .enumerate()
            .filter_map(|(idx, class)| (*class == RowClass::Data).then_some(idx))
            .collect()
    };
    for group in &result.groups {
        if group.state() != ReviewState::AutoConfirmed {
            continue;
        }
        assert!(group.diffs().is_empty(), "auto group has diffs");
        let is_group = group.kind() == MatchKind::Group;
        if is_group {
            let one_to_many = (group.rows_a().len() == 1 && group.rows_b().len() >= 2)
                || (group.rows_b().len() == 1 && group.rows_a().len() >= 2);
            assert!(one_to_many, "auto group must be 1:N");
            let group_cfg = cfg
                .group
                .as_ref()
                .unwrap_or_else(|| panic!("auto group needs group config"));
            assert!(group_cfg.auto_confirm, "group autoConfirm must be true");
        } else {
            assert_eq!(group.rows_a().len(), 1, "auto pair must be 1:1");
            assert_eq!(group.rows_b().len(), 1, "auto pair must be 1:1");
            let pass = cfg
                .passes
                .iter()
                .find(|p| p.id == group.proof().pass)
                .unwrap_or_else(|| panic!("auto pair pass must exist"));
            assert!(
                pass.identity && pass.auto_confirming(),
                "auto pair pass must allow auto"
            );
        }
        let keys: Vec<KeyPair> = if is_group {
            cfg.group
                .as_ref()
                .map(|g| g.keys.clone())
                .unwrap_or_default()
        } else {
            cfg.passes
                .iter()
                .find(|p| p.id == group.proof().pass)
                .map(|p| p.keys.clone())
                .unwrap_or_default()
        };
        let profile = if is_group {
            "strict"
        } else {
            cfg.passes
                .iter()
                .find(|p| p.id == group.proof().pass)
                .and_then(|p| p.profile.as_ref())
                .map_or("strict", |p| p.0.as_ref())
        };
        let ga = group
            .rows_a()
            .first()
            .and_then(|r| guard_key(a, usize::try_from(r.0).unwrap_or(usize::MAX), &keys, true));
        let gb = group
            .rows_b()
            .first()
            .and_then(|r| guard_key(b, usize::try_from(r.0).unwrap_or(usize::MAX), &keys, false));
        assert!(
            ga.is_some() && gb.is_some(),
            "auto group rows need guard keys"
        );
        let ga = ga.unwrap_or_default();
        let gb = gb.unwrap_or_default();
        if is_group {
            let all_a: BTreeSet<usize> = data_rows(a)
                .into_iter()
                .filter(|row| guard_key(a, *row, &keys, true).as_deref() == Some(ga.as_str()))
                .collect();
            let all_b: BTreeSet<usize> = data_rows(b)
                .into_iter()
                .filter(|row| guard_key(b, *row, &keys, false).as_deref() == Some(gb.as_str()))
                .collect();
            let group_a: BTreeSet<usize> = group
                .rows_a()
                .iter()
                .filter_map(|r| usize::try_from(r.0).ok())
                .collect();
            let group_b: BTreeSet<usize> = group
                .rows_b()
                .iter()
                .filter_map(|r| usize::try_from(r.0).ok())
                .collect();
            assert_eq!(
                all_a, group_a,
                "group must contain all rows sharing guard key A"
            );
            assert_eq!(
                all_b, group_b,
                "group must contain all rows sharing guard key B"
            );
        } else {
            let Some(ra) = group.rows_a().first() else {
                continue;
            };
            let Some(rb) = group.rows_b().first() else {
                continue;
            };
            let ka = pass_key(a, usize::try_from(ra.0).unwrap_or(0), &keys, true, profile);
            let kb = pass_key(b, usize::try_from(rb.0).unwrap_or(0), &keys, false, profile);
            assert!(
                ka.is_some() && ka == kb,
                "auto pair pass keys must be equal"
            );
            let count_a = data_rows(a)
                .into_iter()
                .filter(|row| pass_key(a, *row, &keys, true, profile) == ka)
                .count();
            let count_b = data_rows(b)
                .into_iter()
                .filter(|row| pass_key(b, *row, &keys, false, profile) == kb)
                .count();
            assert_eq!(count_a, 1, "auto pair key must be unique on A");
            assert_eq!(count_b, 1, "auto pair key must be unique on B");
            let guard_a_count = data_rows(a)
                .into_iter()
                .filter(|row| guard_key(a, *row, &keys, true).as_deref() == Some(ga.as_str()))
                .count();
            let guard_b_count = data_rows(b)
                .into_iter()
                .filter(|row| guard_key(b, *row, &keys, false).as_deref() == Some(gb.as_str()))
                .count();
            assert_eq!(guard_a_count, 1, "auto pair guard key must be unique on A");
            assert_eq!(guard_b_count, 1, "auto pair guard key must be unique on B");
        }
        for compare in &cfg.compare {
            if is_group {
                let sum_a: Option<Decimal> = group
                    .rows_a()
                    .iter()
                    .map(|r| decimal_at(a, &compare.a, usize::try_from(r.0).unwrap_or(0)))
                    .sum();
                let sum_b: Option<Decimal> = group
                    .rows_b()
                    .iter()
                    .map(|r| decimal_at(b, &compare.b, usize::try_from(r.0).unwrap_or(0)))
                    .sum();
                if let (Some(x), Some(y)) = (sum_a, sum_b) {
                    assert!(
                        (x - y).abs() <= compare.tolerance,
                        "group compare sum must be within tolerance"
                    );
                    continue;
                }
            }
            let Some(ra) = group.rows_a().first() else {
                continue;
            };
            let Some(rb) = group.rows_b().first() else {
                continue;
            };
            let va = value_at(a, &compare.a, usize::try_from(ra.0).unwrap_or(0));
            let vb = value_at(b, &compare.b, usize::try_from(rb.0).unwrap_or(0));
            assert!(
                !matches!(va, Normalized::Missing | Normalized::Invalid(_))
                    && !matches!(vb, Normalized::Missing | Normalized::Invalid(_)),
                "auto compare field must be present"
            );
            assert!(
                compare_equal(&va, &vb, compare.tolerance, compare.tolerance_days),
                "auto compare field must be equal within tolerance"
            );
        }
        let expected = if is_group {
            Outcome::GroupMatched
        } else {
            Outcome::Matched
        };
        for row in group.rows_a() {
            assert_eq!(
                outcome_for(result, *row, true),
                Some(expected),
                "auto group outcome A mismatch"
            );
        }
        for row in group.rows_b() {
            assert_eq!(
                outcome_for(result, *row, false),
                Some(expected),
                "auto group outcome B mismatch"
            );
        }
    }
}

#[test]
fn golden_gate_zero_false_auto_matches() {
    let valid_cfg = cfg();
    let valid =
        validate_config(&valid_cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));

    // Duplicate key: nothing auto-confirmed.
    let a_dup = view(10, &[("X", "10", "T"), ("X", "10", "T")]);
    let b_dup = view(20, &[("X", "10", "T")]);
    let dup = reconcile(&valid, &a_dup, &b_dup, &[], &CancelToken::new())
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert!(
        dup.outcomes_a
            .iter()
            .all(|o| o.outcome == Outcome::Ambiguous)
    );
    assert_zero_false_auto(&dup, &a_dup, &b_dup, &valid_cfg);

    // Exact unique pair may be auto-confirmed.
    let a = view(10, &[("X", "10", "T")]);
    let b = view(20, &[("X", "10", "T")]);
    let matched =
        reconcile(&valid, &a, &b, &[], &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    assert_zero_false_auto(&matched, &a, &b, &valid_cfg);
    assert!(
        matched
            .groups
            .iter()
            .any(|g| g.state() == ReviewState::AutoConfirmed)
    );

    // Guard collision: X-1 and X1 collapse to the same guard key.
    let a_guard = view(10, &[("X-1", "10", "T"), ("X1", "10", "T")]);
    let b_guard = view(20, &[("X1", "10", "T")]);
    let guard = reconcile(&valid, &a_guard, &b_guard, &[], &CancelToken::new())
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert!(
        guard
            .outcomes_a
            .iter()
            .all(|o| o.outcome == Outcome::Ambiguous)
    );
    assert_zero_false_auto(&guard, &a_guard, &b_guard, &valid_cfg);

    // Composite key duplicate only partially across tuple.
    let mut composite_cfg = cfg();
    composite_cfg.passes = vec![ReconPass {
        id: PassId("p1".into()),
        kind: PassKind::Composite,
        identity: true,
        keys: vec![key("no", "no"), key("amount", "amount")],
        profile: None,
        auto_confirm: None,
    }];
    let valid_composite =
        validate_config(&composite_cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let a_comp = view(10, &[("X", "10", "T"), ("X", "20", "T")]);
    let b_comp = view(20, &[("X", "10", "T"), ("Y", "20", "T")]);
    let composite = reconcile(&valid_composite, &a_comp, &b_comp, &[], &CancelToken::new())
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert!(
        composite
            .groups
            .iter()
            .any(|g| g.state() == ReviewState::AutoConfirmed)
    );
    assert_zero_false_auto(&composite, &a_comp, &b_comp, &composite_cfg);

    // Second identity pass differs -> PendingReview, not auto.
    let mut contradiction_cfg = cfg();
    contradiction_cfg.passes.push(ReconPass {
        id: PassId("p2".into()),
        kind: PassKind::Exact,
        identity: true,
        keys: vec![key("tag", "tag")],
        profile: None,
        auto_confirm: None,
    });
    contradiction_cfg.compare.clear();
    let valid_contra = validate_config(&contradiction_cfg, &spec(10), &spec(20))
        .unwrap_or_else(|e| panic!("{e:?}"));
    let a_contra = view(10, &[("X", "10", "T1")]);
    let b_contra = view(20, &[("X", "10", "T2")]);
    let contra = reconcile(
        &valid_contra,
        &a_contra,
        &b_contra,
        &[],
        &CancelToken::new(),
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
    assert!(
        contra
            .outcomes_a
            .iter()
            .all(|o| o.outcome == Outcome::PendingReview)
    );
    assert_zero_false_auto(&contra, &a_contra, &b_contra, &contradiction_cfg);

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
    let a_near = view(10, &[("INV-001", "100", "T")]);
    let b_near = view(20, &[("INV-002", "100", "T")]);
    let fuzzy = reconcile(&valid_fuzzy, &a_near, &b_near, &[], &CancelToken::new())
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert!(fuzzy.groups.is_empty());
    assert!(
        fuzzy
            .outcomes_a
            .iter()
            .all(|o| o.outcome == Outcome::Potential)
    );
    assert_zero_false_auto(&fuzzy, &a_near, &b_near, &fuzzy_cfg);

    // Group sum matches but shared field differs -> Conflict.
    let mut group_cfg = cfg();
    group_cfg.group = Some(GroupConfig {
        keys: vec![key("no", "no")],
        tolerance: Default::default(),
        auto_confirm: true,
    });
    group_cfg.compare.push(ComparePair {
        a: "tag".into(),
        b: "tag".into(),
        tolerance: Default::default(),
        tolerance_days: 0,
    });
    let valid_group =
        validate_config(&group_cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let a_group = view(10, &[("G1", "30", "T1")]);
    let b_group = view(
        20,
        &[("G1", "10", "T1"), ("G1", "10", "T1"), ("G1", "10", "T2")],
    );
    let group = reconcile(&valid_group, &a_group, &b_group, &[], &CancelToken::new())
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert!(
        group
            .outcomes_a
            .iter()
            .all(|o| o.outcome == Outcome::Conflict)
    );
    assert_zero_false_auto(&group, &a_group, &b_group, &group_cfg);
}
