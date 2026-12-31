use crate::config::ValidConfig;
use crate::rules::RuleError;
use acc_model::{
    CancelToken, ColumnPair, DatasetView, FieldDiff, GroupId, KeyPair, MatchGroup, MatchKind,
    Normalized, Origin, Outcome, PassKind, Proof, Rejection, ReviewState, RowClass, RowId,
    RowOutcome, RunResult, Sha256,
};
use rust_decimal::Decimal;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

fn err(message: impl Into<String>) -> RuleError {
    RuleError::new("REC-5001", message)
}

fn is_excluded(view: &DatasetView, row: usize) -> bool {
    view.dataset
        .row_classes
        .get(row)
        .is_some_and(|c| *c != RowClass::Data)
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

fn value_by_header(view: &DatasetView, header: &str, row: usize) -> Normalized {
    column_index_by_header(view, header)
        .map(|i| value_at(view, i, row))
        .unwrap_or(Normalized::Missing)
}

fn key_component(value: &Normalized, profile: &str) -> Option<String> {
    let raw = match value {
        Normalized::Missing | Normalized::Invalid(_) => return None,
        Normalized::Text(s) | Normalized::Code(s) => s.to_string(),
        Normalized::Integer(n) => format!("i:{n}"),
        Normalized::Decimal(n) => format!("d:{}", n.normalize()),
        Normalized::Money { amount, currency } => format!(
            "m:{}:{}",
            amount.normalize(),
            currency.as_ref().map_or("", |c| c.0.as_ref())
        ),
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

fn key_for(
    view: &DatasetView,
    row: usize,
    keys: &[KeyPair],
    side_a: bool,
    profile: &str,
) -> Option<String> {
    let mut out = String::new();
    for pair in keys {
        let header = if side_a { &pair.a } else { &pair.b };
        let value = value_by_header(view, header, row);
        out.push_str(&key_component(&value, profile)?);
        out.push('\u{1f}');
    }
    (!out.is_empty()).then_some(out)
}

fn guard_component(value: &Normalized) -> Option<String> {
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
    Some(if trimmed.is_empty() {
        "0".into()
    } else {
        trimmed.into()
    })
}

fn guard_key(view: &DatasetView, row: usize, keys: &[KeyPair], side_a: bool) -> Option<String> {
    let mut out = String::new();
    for pair in keys {
        let header = if side_a { &pair.a } else { &pair.b };
        let value = value_by_header(view, header, row);
        out.push_str(&guard_component(&value)?);
        out.push('\u{1f}');
    }
    (!out.is_empty()).then_some(out)
}

fn required_invalid(view: &DatasetView, row: usize, required: &[Box<str>]) -> bool {
    required.iter().any(|header| {
        let value = value_by_header(view, header, row);
        matches!(value, Normalized::Missing | Normalized::Invalid(_))
    })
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

fn compare_diffs(
    cfg: &ValidConfig,
    a: &DatasetView,
    b: &DatasetView,
    row_a: usize,
    row_b: usize,
) -> Vec<FieldDiff> {
    let mut diffs = Vec::new();
    for compare in &cfg.config().compare {
        let va = value_by_header(a, &compare.a, row_a);
        let vb = value_by_header(b, &compare.b, row_b);
        if matches!(va, Normalized::Missing | Normalized::Invalid(_))
            || matches!(vb, Normalized::Missing | Normalized::Invalid(_))
            || !compare_equal(&va, &vb, compare.tolerance, compare.tolerance_days)
        {
            diffs.push(FieldDiff {
                field: compare.a.clone(),
                a: Some(va),
                b: Some(vb),
            });
        }
    }
    diffs
}

fn canonical_pair_key(
    cfg: &ValidConfig,
    a: &DatasetView,
    b: &DatasetView,
    row_a: usize,
    row_b: usize,
    pass_keys: &[KeyPair],
) -> Sha256 {
    let mut input = String::new();
    for pair in pass_keys {
        input.push_str(
            &key_component(&value_by_header(a, &pair.a, row_a), "strict").unwrap_or_default(),
        );
        input.push('|');
        input.push_str(
            &key_component(&value_by_header(b, &pair.b, row_b), "strict").unwrap_or_default(),
        );
        input.push('\u{1f}');
    }
    for compare in &cfg.config().compare {
        input.push_str(
            format!(
                "{:?}|{:?}\u{1f}",
                value_by_header(a, &compare.a, row_a),
                value_by_header(b, &compare.b, row_b)
            )
            .as_str(),
        );
    }
    Sha256::digest(input.as_bytes())
}

fn pass_profile(pass: &acc_model::ReconPass) -> &str {
    pass.profile.as_ref().map_or("strict", |p| p.0.as_ref())
}

fn build_proof(
    pass_id: acc_model::PassId,
    keys: &[KeyPair],
    a: &DatasetView,
    b: &DatasetView,
    row_a: usize,
    row_b: usize,
    profile: &str,
) -> Proof {
    let mut key = Vec::new();
    for pair in keys {
        let Some(ca) = a
            .dataset
            .columns
            .get(column_index_by_header(a, &pair.a).unwrap_or(usize::MAX))
        else {
            continue;
        };
        let Some(cb) = b
            .dataset
            .columns
            .get(column_index_by_header(b, &pair.b).unwrap_or(usize::MAX))
        else {
            continue;
        };
        let value_a = value_by_header(a, &pair.a, row_a);
        let value_b = value_by_header(b, &pair.b, row_b);
        let canonical = key_component(&value_a, profile)
            .unwrap_or_else(|| key_component(&value_b, profile).unwrap_or_default());
        key.push((ColumnPair { a: ca.id, b: cb.id }, canonical));
    }
    Proof {
        pass: pass_id,
        key,
        steps: Vec::new(),
        uniqueness: (1, 1),
        aggregate: None,
        origin: Origin::System,
    }
}

#[allow(clippy::too_many_arguments)]
fn record_pair(
    cfg: &ValidConfig,
    a: &DatasetView,
    b: &DatasetView,
    pass: &acc_model::ReconPass,
    row_a: usize,
    row_b: usize,
    auto_allowed: bool,
    outcomes_a: &mut BTreeMap<RowId, Outcome>,
    outcomes_b: &mut BTreeMap<RowId, Outcome>,
    groups: &mut Vec<MatchGroup>,
    rejections: &[Rejection],
) {
    let profile = pass_profile(pass);
    let diffs = compare_diffs(cfg, a, b, row_a, row_b);
    let rejected = rejections
        .iter()
        .any(|r| r.key_hash == canonical_pair_key(cfg, a, b, row_a, row_b, &pass.keys));
    let outcome = if !diffs.is_empty() {
        Outcome::Conflict
    } else if pass.identity && auto_allowed && !rejected {
        Outcome::Matched
    } else {
        Outcome::PendingReview
    };
    let state = if outcome == Outcome::Matched {
        ReviewState::AutoConfirmed
    } else {
        ReviewState::NeedsReview
    };
    let kind = match pass.kind {
        PassKind::Exact => MatchKind::Exact,
        PassKind::Composite => MatchKind::Composite,
        PassKind::Normalized => MatchKind::Normalized,
        PassKind::Group => MatchKind::Group,
    };
    let proof = build_proof(pass.id.clone(), &pass.keys, a, b, row_a, row_b, profile);
    let group = MatchGroup::new(
        GroupId::from_u128(u128::try_from(groups.len()).unwrap_or(0).saturating_add(1)),
        kind,
        state,
        vec![RowId(u32::try_from(row_a).unwrap_or(0))],
        vec![RowId(u32::try_from(row_b).unwrap_or(0))],
        proof,
        diffs,
    );
    if let Ok(group) = group {
        groups.push(group);
    }
    let ra = RowId(u32::try_from(row_a).unwrap_or(0));
    let rb = RowId(u32::try_from(row_b).unwrap_or(0));
    outcomes_a.insert(ra, outcome);
    outcomes_b.insert(rb, outcome);
}

/// Reconcile exact/composite/normalized passes. Group and fuzzy passes are
/// intentionally deferred to P3.5/P3.6.
pub fn reconcile(
    cfg: &ValidConfig,
    a: &DatasetView,
    b: &DatasetView,
    prior: &[Rejection],
    cancel: &CancelToken,
) -> Result<RunResult, RuleError> {
    let mut outcomes_a: BTreeMap<RowId, Outcome> = BTreeMap::new();
    let mut outcomes_b: BTreeMap<RowId, Outcome> = BTreeMap::new();
    for row in 0..a.dataset.row_classes.len() {
        if row % 4096 == 0 && cancel.is_cancelled() {
            return Err(RuleError::new("RES-6001", "cancelled"));
        }
        let id = RowId(u32::try_from(row).unwrap_or(0));
        let outcome = if is_excluded(a, row) {
            Outcome::Excluded
        } else if required_invalid(a, row, &cfg.config().required) {
            Outcome::Invalid
        } else {
            Outcome::Unmatched
        };
        outcomes_a.insert(id, outcome);
    }
    for row in 0..b.dataset.row_classes.len() {
        if row % 4096 == 0 && cancel.is_cancelled() {
            return Err(RuleError::new("RES-6001", "cancelled"));
        }
        let id = RowId(u32::try_from(row).unwrap_or(0));
        let outcome = if is_excluded(b, row) {
            Outcome::Excluded
        } else if required_invalid(b, row, &cfg.config().required) {
            Outcome::Invalid
        } else {
            Outcome::Unmatched
        };
        outcomes_b.insert(id, outcome);
    }

    let mut locked_a: BTreeSet<usize> = BTreeSet::new();
    let mut locked_b: BTreeSet<usize> = BTreeSet::new();
    // Contradiction pre-check over all identity passes (T10).
    let mut candidates: Vec<(usize, usize)> = Vec::new();
    for pass in &cfg.config().passes {
        if !pass.identity {
            continue;
        }
        let profile = pass_profile(pass);
        let mut map_a: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        let mut map_b: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for row in 0..a.dataset.row_classes.len() {
            if is_excluded(a, row) || required_invalid(a, row, &cfg.config().required) {
                continue;
            }
            if let Some(key) = key_for(a, row, &pass.keys, true, profile) {
                map_a.entry(key).or_default().push(row);
            }
        }
        for row in 0..b.dataset.row_classes.len() {
            if is_excluded(b, row) || required_invalid(b, row, &cfg.config().required) {
                continue;
            }
            if let Some(key) = key_for(b, row, &pass.keys, false, profile) {
                map_b.entry(key).or_default().push(row);
            }
        }
        for (key, as_) in &map_a {
            if let Some(bs) = map_b.get(key)
                && as_.len() == 1
                && bs.len() == 1
                && let (Some(ra), Some(rb)) = (as_.first(), bs.first())
            {
                candidates.push((*ra, *rb));
            }
        }
    }
    let mut graph: BTreeMap<(u8, usize), BTreeSet<(u8, usize)>> = BTreeMap::new();
    for (ra, rb) in &candidates {
        graph.entry((0, *ra)).or_default().insert((1, *rb));
        graph.entry((1, *rb)).or_default().insert((0, *ra));
    }
    let mut visited: BTreeSet<(u8, usize)> = BTreeSet::new();
    for node in graph.keys() {
        if visited.contains(node) {
            continue;
        }
        let mut component = Vec::new();
        let mut queue = VecDeque::new();
        queue.push_back(*node);
        visited.insert(*node);
        while let Some(current) = queue.pop_front() {
            component.push(current);
            if let Some(neighbors) = graph.get(&current) {
                for next in neighbors {
                    if visited.insert(*next) {
                        queue.push_back(*next);
                    }
                }
            }
        }
        if component
            .iter()
            .any(|n| graph.get(n).is_some_and(|x| x.len() > 1))
        {
            for (side, row) in component {
                if side == 0 {
                    outcomes_a.insert(RowId(u32::try_from(row).unwrap_or(0)), Outcome::Ambiguous);
                    locked_a.insert(row);
                } else {
                    outcomes_b.insert(RowId(u32::try_from(row).unwrap_or(0)), Outcome::Ambiguous);
                    locked_b.insert(row);
                }
            }
        }
    }

    let mut groups: Vec<MatchGroup> = Vec::new();
    for pass in &cfg.config().passes {
        if matches!(pass.kind, PassKind::Group) {
            continue;
        }
        let profile = pass_profile(pass);
        let auto_allowed = pass.auto_confirming();
        // Guard-key collision maps over all non-excluded rows (including invalid)
        // using the keys of this pass.
        let mut guard_a: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        let mut guard_b: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for row in 0..a.dataset.row_classes.len() {
            if is_excluded(a, row) {
                continue;
            }
            if let Some(key) = guard_key(a, row, &pass.keys, true) {
                guard_a.entry(key).or_default().push(row);
            }
        }
        for row in 0..b.dataset.row_classes.len() {
            if is_excluded(b, row) {
                continue;
            }
            if let Some(key) = guard_key(b, row, &pass.keys, false) {
                guard_b.entry(key).or_default().push(row);
            }
        }
        let mut map_a: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        let mut map_b: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for row in 0..a.dataset.row_classes.len() {
            if row % 4096 == 0 && cancel.is_cancelled() {
                return Err(RuleError::new("RES-6001", "cancelled"));
            }
            if is_excluded(a, row)
                || required_invalid(a, row, &cfg.config().required)
                || locked_a.contains(&row)
            {
                continue;
            }
            if let Some(key) = key_for(a, row, &pass.keys, true, profile) {
                map_a.entry(key).or_default().push(row);
            }
        }
        for row in 0..b.dataset.row_classes.len() {
            if row % 4096 == 0 && cancel.is_cancelled() {
                return Err(RuleError::new("RES-6001", "cancelled"));
            }
            if is_excluded(b, row)
                || required_invalid(b, row, &cfg.config().required)
                || locked_b.contains(&row)
            {
                continue;
            }
            if let Some(key) = key_for(b, row, &pass.keys, false, profile) {
                map_b.entry(key).or_default().push(row);
            }
        }
        for (key, as_) in &map_a {
            let Some(bs) = map_b.get(key) else {
                continue;
            };
            let mut guard_collision = as_.len() > 1 || bs.len() > 1;
            if as_.len() == 1
                && bs.len() == 1
                && let (Some(ra), Some(rb)) = (as_.first(), bs.first())
                && let (Some(ga), Some(gb)) = (
                    guard_key(a, *ra, &pass.keys, true),
                    guard_key(b, *rb, &pass.keys, false),
                )
            {
                let collision_a = guard_a
                    .get(&ga)
                    .is_some_and(|rows| rows.len() != 1 || rows.first() != Some(ra));
                let collision_b = guard_b
                    .get(&gb)
                    .is_some_and(|rows| rows.len() != 1 || rows.first() != Some(rb));
                if collision_a || collision_b {
                    guard_collision = true;
                }
            }
            if as_.len() == 1 && bs.len() == 1 && !guard_collision {
                if let (Some(ra), Some(rb)) = (as_.first(), bs.first())
                    && !locked_a.contains(ra)
                    && !locked_b.contains(rb)
                {
                    record_pair(
                        cfg,
                        a,
                        b,
                        pass,
                        *ra,
                        *rb,
                        auto_allowed,
                        &mut outcomes_a,
                        &mut outcomes_b,
                        &mut groups,
                        prior,
                    );
                    locked_a.insert(*ra);
                    locked_b.insert(*rb);
                }
            } else {
                let mut guard_rows_a: BTreeSet<usize> = as_.iter().copied().collect();
                let mut guard_rows_b: BTreeSet<usize> = bs.iter().copied().collect();
                if guard_collision {
                    for row in as_ {
                        if let Some(g) = guard_key(a, *row, &pass.keys, true)
                            && let Some(rows) = guard_a.get(&g)
                        {
                            guard_rows_a.extend(rows.iter().copied());
                        }
                    }
                    for row in bs {
                        if let Some(g) = guard_key(b, *row, &pass.keys, false)
                            && let Some(rows) = guard_b.get(&g)
                        {
                            guard_rows_b.extend(rows.iter().copied());
                        }
                    }
                    for row in as_ {
                        if let Some(g) = guard_key(a, *row, &pass.keys, true)
                            && let Some(rows) = guard_b.get(&g)
                        {
                            guard_rows_b.extend(rows.iter().copied());
                        }
                    }
                    for row in bs {
                        if let Some(g) = guard_key(b, *row, &pass.keys, false)
                            && let Some(rows) = guard_a.get(&g)
                        {
                            guard_rows_a.extend(rows.iter().copied());
                        }
                    }
                }
                for row in guard_rows_a {
                    outcomes_a.insert(RowId(u32::try_from(row).unwrap_or(0)), Outcome::Ambiguous);
                    locked_a.insert(row);
                }
                for row in guard_rows_b {
                    outcomes_b.insert(RowId(u32::try_from(row).unwrap_or(0)), Outcome::Ambiguous);
                    locked_b.insert(row);
                }
            }
        }
    }

    groups.retain(|group| {
        group
            .rows_a()
            .iter()
            .all(|row| !matches!(outcomes_a.get(row), Some(Outcome::Ambiguous)))
            && group
                .rows_b()
                .iter()
                .all(|row| !matches!(outcomes_b.get(row), Some(Outcome::Ambiguous)))
    });
    let outcomes_a = build_outcomes(a, outcomes_a);
    let outcomes_b = build_outcomes(b, outcomes_b);
    let result = RunResult {
        outcomes_a,
        outcomes_b,
        groups,
        diagnostics: Vec::new(),
    };
    let report = crate::validate_run(cfg, a, b, &result);
    if !report.is_valid() {
        return Err(err(format!(
            "reconcile produced an invalid result: {:?}",
            report.violations
        )));
    }
    Ok(result)
}

fn build_outcomes(view: &DatasetView, map: BTreeMap<RowId, Outcome>) -> Vec<RowOutcome> {
    let mut out = Vec::new();
    for row in 0..view.dataset.row_classes.len() {
        let id = RowId(u32::try_from(row).unwrap_or(0));
        out.push(RowOutcome {
            row: id,
            outcome: map.get(&id).copied().unwrap_or(Outcome::Unmatched),
        });
    }
    out
}
