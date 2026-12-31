use crate::config::ValidConfig;
use crate::rules::RuleError;
use acc_model::{
    CancelToken, Candidate, ColumnPair, ComparePair, DatasetView, FieldDiff, GroupId, KeyPair,
    MatchGroup, MatchKind, Normalized, Origin, Outcome, PassId, PassKind, Proof, Rejection,
    ReviewState, RowClass, RowId, RowOutcome, RunResult, Sha256, Signal, SumCheck,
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

pub(crate) fn compare_diffs(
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

pub(crate) fn canonical_pair_key(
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
    let rejected = rejections.iter().any(|r| {
        cfg.config().passes.iter().any(|candidate| {
            r.key_hash == canonical_pair_key(cfg, a, b, row_a, row_b, &candidate.keys)
        })
    });
    let key_conflict = cfg.config().passes.iter().any(|other| {
        other.identity
            && other.id != pass.id
            && match (
                key_for(a, row_a, &other.keys, true, pass_profile(other)),
                key_for(b, row_b, &other.keys, false, pass_profile(other)),
            ) {
                (Some(ka), Some(kb)) => ka != kb,
                _ => false,
            }
    });
    let outcome = if !diffs.is_empty() {
        Outcome::Conflict
    } else if pass.identity && auto_allowed && !rejected && !key_conflict {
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

fn strict_key_for(
    view: &DatasetView,
    row: usize,
    keys: &[KeyPair],
    side_a: bool,
) -> Option<String> {
    key_for(view, row, keys, side_a, "strict")
}

fn group_numeric_compare(cfg: &ValidConfig) -> Option<(ComparePair, usize)> {
    for (idx, compare) in cfg.config().compare.iter().enumerate() {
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
        let numeric = |t: acc_model::LogicalType| {
            matches!(
                t,
                acc_model::LogicalType::Integer
                    | acc_model::LogicalType::Decimal
                    | acc_model::LogicalType::Money
            )
        };
        if let (Some(ca), Some(cb)) = (ca, cb)
            && numeric(ca.logical)
            && numeric(cb.logical)
        {
            return Some((compare.clone(), idx));
        }
    }
    None
}

fn decimal_at(view: &DatasetView, header: &str, row: usize) -> Option<Decimal> {
    match value_by_header(view, header, row) {
        Normalized::Decimal(n) => Some(n),
        Normalized::Money { amount, .. } => Some(amount),
        Normalized::Integer(n) => Some(Decimal::from(n)),
        _ => None,
    }
}

fn group_shared_fields_agree(
    cfg: &ValidConfig,
    a: &DatasetView,
    b: &DatasetView,
    rows_a: &[usize],
    rows_b: &[usize],
    skip_compare_idx: Option<usize>,
) -> bool {
    for (idx, compare) in cfg.config().compare.iter().enumerate() {
        if Some(idx) == skip_compare_idx {
            continue;
        }
        let values_a: Vec<Normalized> = rows_a
            .iter()
            .map(|row| value_by_header(a, &compare.a, *row))
            .collect();
        let values_b: Vec<Normalized> = rows_b
            .iter()
            .map(|row| value_by_header(b, &compare.b, *row))
            .collect();
        let Some(reference) = values_a.first().or_else(|| values_b.first()) else {
            continue;
        };
        if matches!(reference, Normalized::Missing | Normalized::Invalid(_)) {
            return false;
        }
        for value in values_a.iter().chain(values_b.iter()) {
            if matches!(value, Normalized::Missing | Normalized::Invalid(_))
                || !compare_equal(reference, value, compare.tolerance, compare.tolerance_days)
            {
                return false;
            }
        }
    }
    true
}

#[allow(clippy::too_many_arguments)]
fn run_group_stage(
    cfg: &ValidConfig,
    a: &DatasetView,
    b: &DatasetView,
    outcomes_a: &mut BTreeMap<RowId, Outcome>,
    outcomes_b: &mut BTreeMap<RowId, Outcome>,
    locked_a: &mut BTreeSet<usize>,
    locked_b: &mut BTreeSet<usize>,
    groups: &mut Vec<MatchGroup>,
    prior: &[Rejection],
) {
    let Some(group_cfg) = cfg.config().group.as_ref() else {
        return;
    };
    let mut guard_a: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let mut guard_b: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for row in 0..a.dataset.row_classes.len() {
        if is_excluded(a, row) {
            continue;
        }
        if let Some(key) = guard_key(a, row, &group_cfg.keys, true) {
            guard_a.entry(key).or_default().push(row);
        }
    }
    for row in 0..b.dataset.row_classes.len() {
        if is_excluded(b, row) {
            continue;
        }
        if let Some(key) = guard_key(b, row, &group_cfg.keys, false) {
            guard_b.entry(key).or_default().push(row);
        }
    }
    let sum_compare = group_numeric_compare(cfg);
    for (key, rows_a) in &guard_a {
        let Some(rows_b) = guard_b.get(key) else {
            continue;
        };
        let one_to_many =
            (rows_a.len() == 1 && rows_b.len() >= 2) || (rows_b.len() == 1 && rows_a.len() >= 2);
        if !one_to_many {
            continue;
        }
        let open_rows_a: Vec<usize> = rows_a
            .iter()
            .copied()
            .filter(|row| !required_invalid(a, *row, &cfg.config().required))
            .collect();
        let open_rows_b: Vec<usize> = rows_b
            .iter()
            .copied()
            .filter(|row| !required_invalid(b, *row, &cfg.config().required))
            .collect();
        let any_invalid = open_rows_a.len() != rows_a.len() || open_rows_b.len() != rows_b.len();
        if any_invalid {
            for row in open_rows_a {
                outcomes_a.insert(RowId(u32::try_from(row).unwrap_or(0)), Outcome::Ambiguous);
                locked_a.insert(row);
            }
            for row in open_rows_b {
                outcomes_b.insert(RowId(u32::try_from(row).unwrap_or(0)), Outcome::Ambiguous);
                locked_b.insert(row);
            }
            continue;
        }
        let strict_same = rows_a
            .iter()
            .all(|row| strict_key_for(a, *row, &group_cfg.keys, true).is_some())
            && rows_b
                .iter()
                .all(|row| strict_key_for(b, *row, &group_cfg.keys, false).is_some());
        let strict_values: BTreeSet<String> = rows_a
            .iter()
            .filter_map(|row| strict_key_for(a, *row, &group_cfg.keys, true))
            .chain(
                rows_b
                    .iter()
                    .filter_map(|row| strict_key_for(b, *row, &group_cfg.keys, false)),
            )
            .collect();
        if !strict_same || strict_values.len() != 1 {
            for row in rows_a {
                outcomes_a.insert(RowId(u32::try_from(*row).unwrap_or(0)), Outcome::Ambiguous);
                locked_a.insert(*row);
            }
            for row in rows_b {
                outcomes_b.insert(RowId(u32::try_from(*row).unwrap_or(0)), Outcome::Ambiguous);
                locked_b.insert(*row);
            }
            continue;
        }
        let (expected, actual) = if let Some((compare, _)) = &sum_compare {
            if rows_a.len() == 1 {
                let single = rows_a
                    .first()
                    .and_then(|row| decimal_at(a, &compare.a, *row));
                let many: Option<Decimal> = rows_b
                    .iter()
                    .map(|row| decimal_at(b, &compare.b, *row))
                    .sum();
                match (single, many) {
                    (Some(s), Some(m)) => (s, m),
                    _ => {
                        for row in rows_a {
                            outcomes_a
                                .insert(RowId(u32::try_from(*row).unwrap_or(0)), Outcome::Conflict);
                            locked_a.insert(*row);
                        }
                        for row in rows_b {
                            outcomes_b
                                .insert(RowId(u32::try_from(*row).unwrap_or(0)), Outcome::Conflict);
                            locked_b.insert(*row);
                        }
                        continue;
                    }
                }
            } else {
                let single = rows_b
                    .first()
                    .and_then(|row| decimal_at(b, &compare.b, *row));
                let many: Option<Decimal> = rows_a
                    .iter()
                    .map(|row| decimal_at(a, &compare.a, *row))
                    .sum();
                match (single, many) {
                    (Some(s), Some(m)) => (s, m),
                    _ => {
                        for row in rows_a {
                            outcomes_a
                                .insert(RowId(u32::try_from(*row).unwrap_or(0)), Outcome::Conflict);
                            locked_a.insert(*row);
                        }
                        for row in rows_b {
                            outcomes_b
                                .insert(RowId(u32::try_from(*row).unwrap_or(0)), Outcome::Conflict);
                            locked_b.insert(*row);
                        }
                        continue;
                    }
                }
            }
        } else {
            (Decimal::ZERO, Decimal::ZERO)
        };
        let sum_ok = (expected - actual).abs() <= group_cfg.tolerance;
        let shared_ok = group_shared_fields_agree(
            cfg,
            a,
            b,
            rows_a,
            rows_b,
            sum_compare.as_ref().map(|(_, idx)| *idx),
        );
        let keys_identical = strict_values.len() == 1;
        if !sum_ok || !shared_ok || !keys_identical {
            let mut diffs = Vec::new();
            if !sum_ok {
                diffs.push(FieldDiff {
                    field: "aggregate".into(),
                    a: Some(Normalized::Decimal(expected)),
                    b: Some(Normalized::Decimal(actual)),
                });
            }
            let proof = build_proof(
                PassId("group".into()),
                &group_cfg.keys,
                a,
                b,
                *rows_a.first().unwrap_or(&0),
                *rows_b.first().unwrap_or(&0),
                "strict",
            );
            if let Ok(group) = MatchGroup::new(
                GroupId::from_u128(u128::try_from(groups.len()).unwrap_or(0).saturating_add(1)),
                MatchKind::Group,
                ReviewState::NeedsReview,
                rows_a
                    .iter()
                    .map(|row| RowId(u32::try_from(*row).unwrap_or(0)))
                    .collect(),
                rows_b
                    .iter()
                    .map(|row| RowId(u32::try_from(*row).unwrap_or(0)))
                    .collect(),
                proof,
                diffs,
            ) {
                groups.push(group);
            }
            for row in rows_a {
                outcomes_a.insert(RowId(u32::try_from(*row).unwrap_or(0)), Outcome::Conflict);
                locked_a.insert(*row);
            }
            for row in rows_b {
                outcomes_b.insert(RowId(u32::try_from(*row).unwrap_or(0)), Outcome::Conflict);
                locked_b.insert(*row);
            }
            continue;
        }
        let rejected = prior
            .iter()
            .any(|r| r.key_hash == Sha256::digest(key.as_bytes()));
        let auto = group_cfg.auto_confirm && !rejected;
        let mut proof = build_proof(
            PassId("group".into()),
            &group_cfg.keys,
            a,
            b,
            *rows_a.first().unwrap_or(&0),
            *rows_b.first().unwrap_or(&0),
            "strict",
        );
        proof.aggregate = Some(SumCheck { expected, actual });
        proof.uniqueness = (
            u32::try_from(rows_a.len()).unwrap_or(0),
            u32::try_from(rows_b.len()).unwrap_or(0),
        );
        let state = if auto {
            ReviewState::AutoConfirmed
        } else {
            ReviewState::NeedsReview
        };
        if let Ok(group) = MatchGroup::new(
            GroupId::from_u128(u128::try_from(groups.len()).unwrap_or(0).saturating_add(1)),
            MatchKind::Group,
            state,
            rows_a
                .iter()
                .map(|row| RowId(u32::try_from(*row).unwrap_or(0)))
                .collect(),
            rows_b
                .iter()
                .map(|row| RowId(u32::try_from(*row).unwrap_or(0)))
                .collect(),
            proof,
            Vec::new(),
        ) {
            groups.push(group);
        }
        let outcome = if auto {
            Outcome::GroupMatched
        } else {
            Outcome::PendingReview
        };
        for row in rows_a {
            outcomes_a.insert(RowId(u32::try_from(*row).unwrap_or(0)), outcome);
            locked_a.insert(*row);
        }
        for row in rows_b {
            outcomes_b.insert(RowId(u32::try_from(*row).unwrap_or(0)), outcome);
            locked_b.insert(*row);
        }
    }
}

fn text_similarity(a: &str, b: &str) -> f32 {
    let ca: Vec<char> = a.chars().collect();
    let cb: Vec<char> = b.chars().collect();
    if ca.is_empty() && cb.is_empty() {
        return 1.0;
    }
    let max_len = ca.len().max(cb.len());
    let mut prev: Vec<usize> = (0..=cb.len()).collect();
    let mut curr = vec![0usize; cb.len() + 1];
    for (i, x) in ca.iter().enumerate() {
        if let Some(first) = curr.first_mut() {
            *first = i + 1;
        }
        for (j, y) in cb.iter().enumerate() {
            let cost = usize::from(x != y);
            let deletion = prev.get(j + 1).copied().unwrap_or(usize::MAX);
            let insertion = curr.get(j).copied().unwrap_or(usize::MAX);
            let substitution = prev.get(j).copied().unwrap_or(usize::MAX) + cost;
            let value = deletion.min(insertion).min(substitution);
            if let Some(slot) = curr.get_mut(j + 1) {
                *slot = value;
            }
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    let dist = prev.get(cb.len()).copied().unwrap_or(0);
    let dist_f = u16::try_from(dist).map(f32::from).unwrap_or(f32::MAX);
    let max_f = u16::try_from(max_len).map(f32::from).unwrap_or(f32::MAX);
    let score = 1.0f32 - (dist_f / max_f.max(1.0));
    score.clamp(0.0, 1.0)
}

fn fuzzy_block_key(
    view: &DatasetView,
    row: usize,
    block: &[Box<str>],
    pass_keys: &[KeyPair],
    side_a: bool,
) -> Option<String> {
    if !block.is_empty() {
        let mut out = String::new();
        for header in block {
            let value = value_by_header(view, header, row);
            out.push_str(&key_component(&value, "strict")?);
            out.push('\u{1f}');
        }
        return Some(out);
    }
    let pair = pass_keys.first()?;
    let header = if side_a { &pair.a } else { &pair.b };
    let value = value_by_header(view, header, row);
    let key = key_component(&value, "strict")?;
    let prefix: String = key.chars().take(3).collect();
    Some(prefix)
}

#[allow(clippy::too_many_arguments)]
fn run_fuzzy_candidates(
    cfg: &ValidConfig,
    a: &DatasetView,
    b: &DatasetView,
    outcomes_a: &BTreeMap<RowId, Outcome>,
    outcomes_b: &BTreeMap<RowId, Outcome>,
    locked_a: &BTreeSet<usize>,
    locked_b: &BTreeSet<usize>,
    cancel: &CancelToken,
) -> Result<(Vec<Candidate>, Vec<Box<str>>), RuleError> {
    let Some(fuzzy) = cfg.config().fuzzy.as_ref() else {
        return Ok((Vec::new(), Vec::new()));
    };
    if !fuzzy.enabled {
        return Ok((Vec::new(), Vec::new()));
    }
    let pass_keys = cfg
        .config()
        .passes
        .first()
        .map(|p| p.keys.clone())
        .unwrap_or_default();
    let mut blocks_a: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let mut blocks_b: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for row in 0..a.dataset.row_classes.len() {
        if a.dataset.row_classes.get(row) != Some(&RowClass::Data) || locked_a.contains(&row) {
            continue;
        }
        let id = RowId(u32::try_from(row).unwrap_or(0));
        if outcomes_a.get(&id) != Some(&Outcome::Unmatched) {
            continue;
        }
        if let Some(key) = fuzzy_block_key(a, row, &fuzzy.block, &pass_keys, true) {
            blocks_a.entry(key).or_default().push(row);
        }
    }
    for row in 0..b.dataset.row_classes.len() {
        if b.dataset.row_classes.get(row) != Some(&RowClass::Data) || locked_b.contains(&row) {
            continue;
        }
        let id = RowId(u32::try_from(row).unwrap_or(0));
        if outcomes_b.get(&id) != Some(&Outcome::Unmatched) {
            continue;
        }
        if let Some(key) = fuzzy_block_key(b, row, &fuzzy.block, &pass_keys, false) {
            blocks_b.entry(key).or_default().push(row);
        }
    }
    let mut diagnostics: Vec<Box<str>> = Vec::new();
    let mut all: Vec<Candidate> = Vec::new();
    let key_header_a = pass_keys.first().map(|k| k.a.clone());
    let key_header_b = pass_keys.first().map(|k| k.b.clone());
    let amount_compare = group_numeric_compare(cfg).map(|(c, _)| c);
    for (block, rows_a) in &blocks_a {
        let Some(rows_b) = blocks_b.get(block) else {
            continue;
        };
        let product = rows_a.len().saturating_mul(rows_b.len());
        if product > 25_000_000 {
            diagnostics.push(format!("fuzzy block skipped: {product} pairs").into());
            continue;
        }
        for ra in rows_a {
            if ra % 4096 == 0 && cancel.is_cancelled() {
                return Err(RuleError::new("RES-6001", "cancelled"));
            }
            for rb in rows_b {
                let mut score = 0.0f32;
                let mut signals = Vec::new();
                if let (Some(ha), Some(hb)) = (&key_header_a, &key_header_b) {
                    let va = value_by_header(a, ha, *ra);
                    let vb = value_by_header(b, hb, *rb);
                    let sa = key_component(&va, "strict").unwrap_or_default();
                    let sb = key_component(&vb, "strict").unwrap_or_default();
                    let sim = text_similarity(&sa, &sb);
                    score = sim * 0.7;
                    signals.push(Signal::KeySimilar);
                }
                if let Some(compare) = &amount_compare {
                    let va = value_by_header(a, &compare.a, *ra);
                    let vb = value_by_header(b, &compare.b, *rb);
                    if let (Some(x), Some(y)) = (
                        decimal_at(a, &compare.a, *ra),
                        decimal_at(b, &compare.b, *rb),
                    ) && (x - y).abs() <= compare.tolerance
                    {
                        score = (score + 0.2).min(1.0);
                        signals.push(Signal::AmountEqual);
                    }
                    if matches!(va, Normalized::Date(_)) && matches!(vb, Normalized::Date(_)) {
                        signals.push(Signal::DateClose);
                    }
                }
                if score >= fuzzy.min_score {
                    all.push(Candidate {
                        a: RowId(u32::try_from(*ra).unwrap_or(0)),
                        b: RowId(u32::try_from(*rb).unwrap_or(0)),
                        score,
                        signals,
                    });
                }
            }
        }
    }
    all.sort_by(|left, right| {
        right
            .score
            .partial_cmp(&left.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(left.a.cmp(&right.a))
            .then(left.b.cmp(&right.b))
    });
    let top_k = usize::from(fuzzy.top_k);
    let mut selected: BTreeMap<(RowId, RowId), Candidate> = BTreeMap::new();
    let mut count_a: BTreeMap<RowId, usize> = BTreeMap::new();
    for cand in &all {
        let count = count_a.entry(cand.a).or_default();
        if *count < top_k {
            selected.insert((cand.a, cand.b), cand.clone());
            *count += 1;
        }
    }
    let mut count_b: BTreeMap<RowId, usize> = BTreeMap::new();
    for cand in &all {
        let count = count_b.entry(cand.b).or_default();
        if *count < top_k {
            selected.insert((cand.a, cand.b), cand.clone());
            *count += 1;
        }
    }
    let mut selected: Vec<Candidate> = selected.into_values().collect();
    selected.sort_by(|left, right| {
        right
            .score
            .partial_cmp(&left.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(left.a.cmp(&right.a))
            .then(left.b.cmp(&right.b))
    });
    Ok((selected, diagnostics))
}

/// Reconcile exact/composite/normalized passes and the group stage.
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
    let mut groups: Vec<MatchGroup> = Vec::new();
    run_group_stage(
        cfg,
        a,
        b,
        &mut outcomes_a,
        &mut outcomes_b,
        &mut locked_a,
        &mut locked_b,
        &mut groups,
        prior,
    );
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
    let (candidates, diagnostics) = run_fuzzy_candidates(
        cfg,
        a,
        b,
        &outcomes_a,
        &outcomes_b,
        &locked_a,
        &locked_b,
        cancel,
    )?;
    for candidate in &candidates {
        if outcomes_a.get(&candidate.a) == Some(&Outcome::Unmatched) {
            outcomes_a.insert(candidate.a, Outcome::Potential);
        }
        if outcomes_b.get(&candidate.b) == Some(&Outcome::Unmatched) {
            outcomes_b.insert(candidate.b, Outcome::Potential);
        }
    }
    let outcomes_a = build_outcomes(a, outcomes_a);
    let outcomes_b = build_outcomes(b, outcomes_b);
    let result = RunResult {
        outcomes_a,
        outcomes_b,
        groups,
        candidates,
        diagnostics,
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
