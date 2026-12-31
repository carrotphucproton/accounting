use crate::config::ValidConfig;
use acc_model::{
    DatasetView, InvariantId, LogicalType, MatchGroup, MatchKind, Normalized, Outcome, ReviewState,
    RowId, RowOutcome, RunResult, ValidationReport, ValidationViolation,
};
use rust_decimal::Decimal;
use std::collections::{BTreeMap, BTreeSet};

fn violation(invariant: InvariantId, message: impl Into<String>) -> ValidationViolation {
    ValidationViolation {
        invariant,
        message: message.into().into(),
    }
}

fn row_index(row: RowId) -> usize {
    usize::try_from(row.0).unwrap_or(usize::MAX)
}

fn dataset_row_count(view: &DatasetView) -> usize {
    view.dataset.row_classes.len()
}

fn is_data_row(view: &DatasetView, row: usize) -> bool {
    view.dataset
        .row_classes
        .get(row)
        .is_some_and(|class| *class == acc_model::RowClass::Data)
}

fn column_index_by_header(view: &DatasetView, header: &str) -> Option<usize> {
    view.dataset
        .columns
        .iter()
        .position(|c| c.header.as_ref() == header)
}

fn value_at(view: &DatasetView, col_idx: usize, row: usize) -> Normalized {
    let Some(column) = view.dataset.columns.get(col_idx) else {
        return Normalized::Missing;
    };
    let Some(data) = view.dataset.cells.get(col_idx) else {
        return Normalized::Missing;
    };
    data.values
        .normalized_at(row, column.norm.currency.as_ref())
}

fn outcome_set(side: &[RowOutcome]) -> BTreeMap<RowId, Vec<Outcome>> {
    let mut map: BTreeMap<RowId, Vec<Outcome>> = BTreeMap::new();
    for item in side {
        map.entry(item.row).or_default().push(item.outcome);
    }
    map
}

fn check_side_outcomes(
    side: &[RowOutcome],
    view: &DatasetView,
    label: &str,
    violations: &mut Vec<ValidationViolation>,
) {
    let count = u64::try_from(dataset_row_count(view)).unwrap_or(u64::MAX);
    let map = outcome_set(side);
    for row in 0..dataset_row_count(view) {
        let id = RowId(u32::try_from(row).unwrap_or(0));
        match map.get(&id).map(Vec::as_slice) {
            Some([_]) => {}
            Some(values) => violations.push(violation(
                InvariantId::I1,
                format!("side {label} row {} has {} outcomes", id.0, values.len()),
            )),
            None => violations.push(violation(
                InvariantId::I1,
                format!("side {label} row {} has no outcome", id.0),
            )),
        }
    }
    for id in map.keys() {
        if row_index(*id) >= dataset_row_count(view) {
            violations.push(violation(
                InvariantId::I1,
                format!("side {label} row {} is not in the dataset", id.0),
            ));
        }
    }
    let total = u64::try_from(side.len()).unwrap_or(u64::MAX);
    if total != count {
        violations.push(violation(
            InvariantId::I2,
            format!("side {label} outcome count {total} differs from row count {count}"),
        ));
    }
}

fn decimal_sum(view: &DatasetView, header: &str) -> (Decimal, u64) {
    let Some(col_idx) = column_index_by_header(view, header) else {
        return (Decimal::ZERO, 0);
    };
    let mut sum = Decimal::ZERO;
    let mut unparseable = 0u64;
    for row in 0..dataset_row_count(view) {
        if !is_data_row(view, row) {
            continue;
        }
        match value_at(view, col_idx, row) {
            Normalized::Decimal(n) => sum += n,
            Normalized::Money { amount, .. } => sum += amount,
            Normalized::Integer(n) => sum += Decimal::from(n),
            Normalized::Missing | Normalized::Invalid(_) => unparseable += 1,
            _ => {}
        }
    }
    (sum, unparseable)
}

fn sum_for_outcomes(view: &DatasetView, header: &str, outcomes: &[RowOutcome]) -> Decimal {
    let Some(col_idx) = column_index_by_header(view, header) else {
        return Decimal::ZERO;
    };
    let mut sum = Decimal::ZERO;
    for item in outcomes {
        if !is_data_row(view, row_index(item.row)) {
            continue;
        }
        match value_at(view, col_idx, row_index(item.row)) {
            Normalized::Decimal(n) => sum += n,
            Normalized::Money { amount, .. } => sum += amount,
            Normalized::Integer(n) => sum += Decimal::from(n),
            _ => {}
        }
    }
    sum
}

fn check_amounts(
    cfg: &ValidConfig,
    a: &DatasetView,
    b: &DatasetView,
    result: &RunResult,
    violations: &mut Vec<ValidationViolation>,
) {
    for compare in foreach_numeric_compare(cfg) {
        let sums = [
            (a, &compare.0, &compare.1, &result.outcomes_a, "A"),
            (b, &compare.1, &compare.0, &result.outcomes_b, "B"),
        ];
        for (view, col, _, outcomes, label) in sums {
            let (expected, unparseable) = decimal_sum(view, col);
            let actual = sum_for_outcomes(view, col, outcomes);
            if expected != actual {
                violations.push(violation(
                    InvariantId::I3,
                    format!("side {label} column {col} sum {actual} differs from input sum {expected} (unparseable {unparseable})"),
                ));
            }
        }
    }
}

fn foreach_numeric_compare(cfg: &ValidConfig) -> Vec<(Box<str>, Box<str>)> {
    let mut out = Vec::new();
    for compare in &cfg.config().compare {
        let ca = cfg
            .a()
            .columns
            .iter()
            .find(|c| c.header.as_ref() == compare.a.as_ref());
        let cb = cfg
            .b()
            .columns
            .iter()
            .find(|c| c.header.as_ref() == compare.b.as_ref());
        let numeric = |t: LogicalType| {
            matches!(
                t,
                LogicalType::Integer | LogicalType::Decimal | LogicalType::Money
            )
        };
        if let (Some(ca), Some(cb)) = (ca, cb)
            && numeric(ca.logical)
            && numeric(cb.logical)
        {
            out.push((compare.a.clone(), compare.b.clone()));
        }
    }
    out
}

fn check_groups(
    cfg: &ValidConfig,
    a: &DatasetView,
    b: &DatasetView,
    result: &RunResult,
    violations: &mut Vec<ValidationViolation>,
) {
    let mut seen_rows: BTreeSet<(u8, RowId)> = BTreeSet::new();
    for group in &result.groups {
        for row in group.rows_a() {
            if !seen_rows.insert((0, *row)) {
                violations.push(violation(
                    InvariantId::I4,
                    format!("side A row {} appears in more than one match group", row.0),
                ));
            }
        }
        for row in group.rows_b() {
            if !seen_rows.insert((1, *row)) {
                violations.push(violation(
                    InvariantId::I4,
                    format!("side B row {} appears in more than one match group", row.0),
                ));
            }
        }
        if group.state() == ReviewState::AutoConfirmed {
            if !group.diffs().is_empty() {
                violations.push(violation(InvariantId::I6, "auto-confirmed group has diffs"));
            }
            if group.kind() == MatchKind::Manual {
                violations.push(violation(
                    InvariantId::I5,
                    "manual group cannot be auto-confirmed",
                ));
            }
            if (group.rows_a().len() != 1 || group.rows_b().len() != 1)
                && group.kind() != MatchKind::Group
            {
                violations.push(violation(
                    InvariantId::I5,
                    "auto-confirmed pair is not one-to-one",
                ));
            }
            if group.kind() == MatchKind::Group {
                let allowed = cfg.config().group.as_ref().is_some_and(|g| g.auto_confirm);
                if !allowed {
                    violations.push(violation(
                        InvariantId::I5,
                        "auto-confirmed group is not allowed by group config",
                    ));
                }
            } else {
                let pass = cfg
                    .config()
                    .passes
                    .iter()
                    .find(|p| p.id == group.proof().pass);
                match pass {
                    Some(p) if p.identity && p.auto_confirming() => {}
                    Some(_) => violations.push(violation(
                        InvariantId::I5,
                        "auto-confirmed group uses a pass that cannot auto-confirm",
                    )),
                    None => violations.push(violation(
                        InvariantId::I5,
                        "auto-confirmed group references an unknown pass",
                    )),
                }
                check_compare_values(cfg, a, b, group, violations);
            }
        }
    }
    // I8: a row whose outcome is Ambiguous or Potential cannot be in an
    // auto-confirmed group.
    let auto_rows_a: BTreeSet<RowId> = result
        .groups
        .iter()
        .filter(|g| g.state() == ReviewState::AutoConfirmed)
        .flat_map(|g| g.rows_a().iter().copied())
        .collect();
    let auto_rows_b: BTreeSet<RowId> = result
        .groups
        .iter()
        .filter(|g| g.state() == ReviewState::AutoConfirmed)
        .flat_map(|g| g.rows_b().iter().copied())
        .collect();
    for outcome in &result.outcomes_a {
        if matches!(outcome.outcome, Outcome::Ambiguous | Outcome::Potential)
            && auto_rows_a.contains(&outcome.row)
        {
            violations.push(violation(
                InvariantId::I8,
                format!(
                    "row {} is Ambiguous/Potential but in an auto-confirmed group",
                    outcome.row.0
                ),
            ));
        }
    }
    for outcome in &result.outcomes_b {
        if matches!(outcome.outcome, Outcome::Ambiguous | Outcome::Potential)
            && auto_rows_b.contains(&outcome.row)
        {
            violations.push(violation(
                InvariantId::I8,
                format!(
                    "row {} is Ambiguous/Potential but in an auto-confirmed group",
                    outcome.row.0
                ),
            ));
        }
    }
    // I7 for group matches: one side has exactly one row and the other side at
    // least two. MatchGroup's constructor enforces this, but a mutated result
    // must still be checked.
    for group in &result.groups {
        if group.kind() == MatchKind::Group {
            let one_to_many = (group.rows_a().len() == 1 && group.rows_b().len() >= 2)
                || (group.rows_b().len() == 1 && group.rows_a().len() >= 2);
            if !one_to_many {
                violations.push(violation(InvariantId::I7, "group match is not one-to-many"));
            }
        }
    }
}

fn compare_equal(
    left: &Normalized,
    right: &Normalized,
    tolerance: Decimal,
    tolerance_days: i64,
) -> bool {
    match (left, right) {
        (Normalized::Decimal(x), Normalized::Decimal(y)) => (*x - *y).abs() <= tolerance,
        (Normalized::Money { amount: x, .. }, Normalized::Money { amount: y, .. }) => {
            (*x - *y).abs() <= tolerance
        }
        (Normalized::Integer(x), Normalized::Integer(y)) => {
            Decimal::from(*x - *y).abs() <= tolerance
        }
        (Normalized::Date(x), Normalized::Date(y)) => (*x - *y).num_days().abs() <= tolerance_days,
        _ => left == right,
    }
}

fn check_compare_values(
    cfg: &ValidConfig,
    a: &DatasetView,
    b: &DatasetView,
    group: &MatchGroup,
    violations: &mut Vec<ValidationViolation>,
) {
    for compare in &cfg.config().compare {
        let Some(ca) = column_index_by_header(a, &compare.a) else {
            continue;
        };
        let Some(cb) = column_index_by_header(b, &compare.b) else {
            continue;
        };
        let mut values: Vec<Normalized> = Vec::new();
        for row in group.rows_a() {
            values.push(value_at(a, ca, row_index(*row)));
        }
        for row in group.rows_b() {
            values.push(value_at(b, cb, row_index(*row)));
        }
        let Some(reference) = values.first() else {
            continue;
        };
        let invalid = values.iter().any(|value| {
            matches!(value, Normalized::Missing | Normalized::Invalid(_))
                || !compare_equal(reference, value, compare.tolerance, compare.tolerance_days)
        });
        if invalid {
            violations.push(violation(
                InvariantId::I5,
                format!(
                    "auto-confirmed group differs in compare field {}",
                    compare.a
                ),
            ));
        }
    }
}

#[must_use]
pub fn validate_run(
    cfg: &ValidConfig,
    a: &DatasetView,
    b: &DatasetView,
    result: &RunResult,
) -> ValidationReport {
    let mut violations = Vec::new();
    check_side_outcomes(&result.outcomes_a, a, "A", &mut violations);
    check_side_outcomes(&result.outcomes_b, b, "B", &mut violations);
    check_amounts(cfg, a, b, result, &mut violations);
    check_groups(cfg, a, b, result, &mut violations);
    let mut unparseable = BTreeMap::new();
    for compare in &cfg.config().compare {
        let (_, n) = decimal_sum(a, &compare.a);
        if n > 0 {
            unparseable.insert(compare.a.clone(), n);
        }
        let (_, n) = decimal_sum(b, &compare.b);
        if n > 0 {
            unparseable.insert(compare.b.clone(), n);
        }
    }
    ValidationReport {
        violations,
        unparseable,
    }
}
