#[path = "common/reference.rs"]
mod reference;

use acc_model::{CurrencyCode, Normalized, Outcome, RowId};
use reference::{RefConfig, RefPass, RefResult, RefRow, reference_reconcile};
use std::collections::BTreeMap;

fn text(value: &str) -> Normalized {
    Normalized::Text(Box::from(value))
}

fn row(id: u32, values: &[(&str, Normalized)]) -> RefRow {
    RefRow {
        id: RowId(id),
        values: values
            .iter()
            .map(|(k, v)| ((*k).to_string(), v.clone()))
            .collect(),
        excluded: false,
    }
}

fn exact_pass(keys: &[(&str, &str)]) -> RefPass {
    RefPass {
        id: "p1".into(),
        identity: true,
        auto_confirm: true,
        keys: keys
            .iter()
            .map(|(a, b)| ((*a).to_string(), (*b).to_string()))
            .collect(),
        loose: false,
    }
}

fn cfg(passes: Vec<RefPass>) -> RefConfig {
    RefConfig {
        required: vec!["no".into()],
        passes,
        compare: Vec::new(),
    }
}

fn check_oracle(result: &RefResult, rows_a: &[RefRow], rows_b: &[RefRow]) {
    let ids_a: std::collections::BTreeSet<RowId> = rows_a.iter().map(|r| r.id).collect();
    let ids_b: std::collections::BTreeSet<RowId> = rows_b.iter().map(|r| r.id).collect();
    assert_eq!(result.outcomes_a.len(), rows_a.len());
    assert_eq!(result.outcomes_b.len(), rows_b.len());
    assert_eq!(
        result
            .outcomes_a
            .keys()
            .copied()
            .collect::<std::collections::BTreeSet<_>>(),
        ids_a
    );
    assert_eq!(
        result
            .outcomes_b
            .keys()
            .copied()
            .collect::<std::collections::BTreeSet<_>>(),
        ids_b
    );
}

#[test]
fn t08_duplicate_keys_are_ambiguous() {
    let a = vec![row(0, &[("no", text("X"))]), row(1, &[("no", text("X"))])];
    let b = vec![row(0, &[("no", text("X"))])];
    let result = reference_reconcile(&a, &b, &cfg(vec![exact_pass(&[("no", "no")])]));
    check_oracle(&result, &a, &b);
    assert_eq!(result.outcomes_a.get(&RowId(0)), Some(&Outcome::Ambiguous));
    assert_eq!(result.outcomes_a.get(&RowId(1)), Some(&Outcome::Ambiguous));
    assert_eq!(result.outcomes_b.get(&RowId(0)), Some(&Outcome::Ambiguous));
    assert!(result.pairs.is_empty());
}

#[test]
fn t09_second_equal_record_after_normalization_is_ambiguous() {
    let a = vec![row(0, &[("no", text("X"))])];
    let b = vec![row(0, &[("no", text("X"))]), row(1, &[("no", text("X "))])];
    let mut pass = exact_pass(&[("no", "no")]);
    pass.loose = true;
    let result = reference_reconcile(&a, &b, &cfg(vec![pass]));
    check_oracle(&result, &a, &b);
    assert!(
        result
            .outcomes_a
            .values()
            .all(|outcome| *outcome == Outcome::Ambiguous)
    );
    assert!(
        result
            .outcomes_b
            .values()
            .all(|outcome| *outcome == Outcome::Ambiguous)
    );
    assert!(result.pairs.is_empty());
}

#[test]
fn t10_two_identity_passes_point_to_different_partners() {
    let a = vec![row(0, &[("no", text("X")), ("alt", text("Y"))])];
    let b = vec![
        row(0, &[("no", text("X")), ("alt", text("Z"))]),
        row(1, &[("no", text("Z")), ("alt", text("Y"))]),
    ];
    let mut p1 = exact_pass(&[("no", "no")]);
    p1.id = "p1".into();
    let mut p2 = exact_pass(&[("alt", "alt")]);
    p2.id = "p2".into();
    let result = reference_reconcile(&a, &b, &cfg(vec![p1, p2]));
    check_oracle(&result, &a, &b);
    assert_eq!(result.outcomes_a.get(&RowId(0)), Some(&Outcome::Ambiguous));
    assert!(
        result
            .outcomes_b
            .values()
            .all(|outcome| *outcome == Outcome::Ambiguous)
    );
    assert!(result.pairs.is_empty());
}

#[test]
fn exact_unique_pair_is_matched_and_compared() {
    let a = vec![row(0, &[("no", text("X")), ("amount", text("10"))])];
    let b = vec![row(0, &[("no", text("X")), ("amount", text("10"))])];
    let mut config = cfg(vec![exact_pass(&[("no", "no")])]);
    config.compare = vec![("amount".into(), "amount".into())];
    let result = reference_reconcile(&a, &b, &config);
    check_oracle(&result, &a, &b);
    assert_eq!(result.outcomes_a.get(&RowId(0)), Some(&Outcome::Matched));
    assert_eq!(result.outcomes_b.get(&RowId(0)), Some(&Outcome::Matched));
    assert_eq!(result.pairs.len(), 1);
    assert_eq!(
        result.pairs.first().map(|p| p.outcome),
        Some(Outcome::Matched)
    );
}

#[test]
fn compare_difference_is_conflict_and_unmatched_rows_stay_unmatched() {
    let a = vec![
        row(0, &[("no", text("X")), ("amount", text("10"))]),
        row(1, &[("no", text("Y")), ("amount", text("5"))]),
    ];
    let b = vec![row(0, &[("no", text("X")), ("amount", text("11"))])];
    let mut config = cfg(vec![exact_pass(&[("no", "no")])]);
    config.compare = vec![("amount".into(), "amount".into())];
    let result = reference_reconcile(&a, &b, &config);
    check_oracle(&result, &a, &b);
    assert_eq!(result.outcomes_a.get(&RowId(0)), Some(&Outcome::Conflict));
    assert_eq!(result.outcomes_b.get(&RowId(0)), Some(&Outcome::Conflict));
    assert_eq!(result.outcomes_a.get(&RowId(1)), Some(&Outcome::Unmatched));
}

#[test]
fn excluded_and_invalid_rows_are_classified() {
    let a = vec![
        RefRow {
            id: RowId(0),
            values: BTreeMap::new(),
            excluded: true,
        },
        row(1, &[("no", Normalized::Missing)]),
    ];
    let b = vec![row(0, &[("no", text("X"))])];
    let result = reference_reconcile(&a, &b, &cfg(vec![exact_pass(&[("no", "no")])]));
    check_oracle(&result, &a, &b);
    assert_eq!(result.outcomes_a.get(&RowId(0)), Some(&Outcome::Excluded));
    assert_eq!(result.outcomes_a.get(&RowId(1)), Some(&Outcome::Invalid));
}

#[test]
fn more_a_rows_than_b_rows_preserves_every_outcome_key() {
    let a = vec![
        row(0, &[("no", text("X"))]),
        row(1, &[("no", text("Y"))]),
        row(2, &[("no", text("Z"))]),
    ];
    let b = vec![row(0, &[("no", text("X"))])];
    let result = reference_reconcile(&a, &b, &cfg(vec![exact_pass(&[("no", "no")])]));
    check_oracle(&result, &a, &b);
    assert_eq!(result.outcomes_a.get(&RowId(0)), Some(&Outcome::Matched));
    assert_eq!(result.outcomes_a.get(&RowId(1)), Some(&Outcome::Unmatched));
    assert_eq!(result.outcomes_a.get(&RowId(2)), Some(&Outcome::Unmatched));
    assert_eq!(result.outcomes_b.get(&RowId(0)), Some(&Outcome::Matched));
}

#[test]
fn money_currency_is_part_of_key() {
    let money = |amount: &str, currency: &str| Normalized::Money {
        amount: amount.parse().unwrap_or_default(),
        currency: Some(CurrencyCode(Box::from(currency))),
    };
    let a = vec![row(0, &[("no", text("X")), ("amount", money("10", "VND"))])];
    let b = vec![row(0, &[("no", text("X")), ("amount", money("10", "USD"))])];
    let result = reference_reconcile(&a, &b, &cfg(vec![exact_pass(&[("amount", "amount")])]));
    check_oracle(&result, &a, &b);
    assert_eq!(result.outcomes_a.get(&RowId(0)), Some(&Outcome::Unmatched));
    assert_eq!(result.outcomes_b.get(&RowId(0)), Some(&Outcome::Unmatched));
    assert!(result.pairs.is_empty());
}
