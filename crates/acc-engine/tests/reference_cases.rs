#[path = "common/reference.rs"]
mod reference;

use acc_model::{Normalized, Outcome, RowId};
use reference::{RefConfig, RefPass, RefRow, reference_reconcile};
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

#[test]
fn t08_duplicate_keys_are_ambiguous() {
    let a = vec![row(0, &[("no", text("X"))]), row(1, &[("no", text("X"))])];
    let b = vec![row(0, &[("no", text("X"))])];
    let result = reference_reconcile(&a, &b, &cfg(vec![exact_pass(&[("no", "no")])]));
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
    assert_eq!(result.outcomes_a.get(&RowId(0)), Some(&Outcome::Excluded));
    assert_eq!(result.outcomes_a.get(&RowId(1)), Some(&Outcome::Invalid));
}
