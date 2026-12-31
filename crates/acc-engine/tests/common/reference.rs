//! Independent O(n*m) reference model for reconciliation tests.
//! Test-only: never imported by production code.

use acc_model::{Normalized, Outcome, RowId};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Clone, Debug)]
pub struct RefRow {
    pub id: RowId,
    pub values: BTreeMap<String, Normalized>,
    pub excluded: bool,
}

#[derive(Clone, Debug)]
pub struct RefPass {
    pub id: String,
    pub identity: bool,
    pub auto_confirm: bool,
    pub keys: Vec<(String, String)>,
    pub loose: bool,
}

#[derive(Clone, Debug)]
pub struct RefConfig {
    pub required: Vec<String>,
    pub passes: Vec<RefPass>,
    pub compare: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefPair {
    pub a: RowId,
    pub b: RowId,
    pub pass: String,
    pub outcome: Outcome,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefResult {
    pub outcomes_a: BTreeMap<RowId, Outcome>,
    pub outcomes_b: BTreeMap<RowId, Outcome>,
    pub pairs: Vec<RefPair>,
}

fn canonical_key(value: &Normalized, loose: bool) -> Option<String> {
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
    Some(if loose {
        raw.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    } else {
        raw
    })
}

fn row_key(row: &RefRow, pass: &RefPass, side_a: bool) -> Option<String> {
    let mut out = String::new();
    for (a, b) in &pass.keys {
        let col = if side_a { a } else { b };
        let value = row.values.get(col)?;
        out.push_str(&canonical_key(value, pass.loose)?);
        out.push('\u{1f}');
    }
    (!out.is_empty()).then_some(out)
}

fn invalid_row(row: &RefRow, required: &[String]) -> bool {
    required.iter().any(|field| {
        row.values
            .get(field)
            .is_none_or(|value| matches!(value, Normalized::Missing | Normalized::Invalid(_)))
    })
}

fn compare_diffs(a: &RefRow, b: &RefRow, compare: &[(String, String)]) -> bool {
    compare.iter().any(|(ca, cb)| {
        let va = a.values.get(ca).unwrap_or(&Normalized::Missing);
        let vb = b.values.get(cb).unwrap_or(&Normalized::Missing);
        va != vb
    })
}

#[must_use]
pub fn reference_reconcile(rows_a: &[RefRow], rows_b: &[RefRow], cfg: &RefConfig) -> RefResult {
    let mut outcomes_a = BTreeMap::new();
    let mut outcomes_b = BTreeMap::new();
    for row in rows_a {
        outcomes_a.insert(row.id, Outcome::Unmatched);
    }
    for row in rows_b {
        outcomes_b.insert(row.id, Outcome::Unmatched);
    }
    let mut excluded_or_invalid = BTreeSet::new();
    for row in rows_a {
        let outcome = if row.excluded {
            Some(Outcome::Excluded)
        } else if invalid_row(row, &cfg.required) {
            Some(Outcome::Invalid)
        } else {
            None
        };
        if let Some(o) = outcome {
            outcomes_a.insert(row.id, o);
            excluded_or_invalid.insert((0usize, row.id));
        }
    }
    for row in rows_b {
        let outcome = if row.excluded {
            Some(Outcome::Excluded)
        } else if invalid_row(row, &cfg.required) {
            Some(Outcome::Invalid)
        } else {
            None
        };
        if let Some(o) = outcome {
            outcomes_b.insert(row.id, o);
            excluded_or_invalid.insert((1usize, row.id));
        }
    }

    // Collect every candidate pairing from every pass, independently of locks.
    let mut candidates: Vec<(usize, RowId, RowId)> = Vec::new();
    for (pass_idx, pass) in cfg.passes.iter().enumerate() {
        let mut map_a: BTreeMap<String, Vec<&RefRow>> = BTreeMap::new();
        let mut map_b: BTreeMap<String, Vec<&RefRow>> = BTreeMap::new();
        for row in rows_a {
            if excluded_or_invalid.contains(&(0, row.id)) {
                continue;
            }
            if let Some(key) = row_key(row, pass, true) {
                map_a.entry(key).or_default().push(row);
            }
        }
        for row in rows_b {
            if excluded_or_invalid.contains(&(1, row.id)) {
                continue;
            }
            if let Some(key) = row_key(row, pass, false) {
                map_b.entry(key).or_default().push(row);
            }
        }
        for (key, as_) in &map_a {
            let Some(bs) = map_b.get(key) else {
                continue;
            };
            if as_.len() == 1
                && bs.len() == 1
                && let (Some(a), Some(b)) = (as_.first(), bs.first())
                && pass.identity
            {
                candidates.push((pass_idx, a.id, b.id));
            }
        }
    }

    // Contradiction: two identity passes link a row to different partners.
    let mut ambiguous_nodes: BTreeSet<(usize, RowId)> = BTreeSet::new();
    let mut graph: BTreeMap<(usize, RowId), BTreeSet<(usize, RowId)>> = BTreeMap::new();
    for (_, a, b) in &candidates {
        graph.entry((0, *a)).or_default().insert((1, *b));
        graph.entry((1, *b)).or_default().insert((0, *a));
    }
    let mut visited: BTreeSet<(usize, RowId)> = BTreeSet::new();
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
        let conflict = component
            .iter()
            .any(|n| graph.get(n).is_some_and(|neighbors| neighbors.len() > 1));
        if conflict {
            ambiguous_nodes.extend(component);
        }
    }

    let mut locked: BTreeSet<(usize, RowId)> = BTreeSet::new();
    for (side, id) in &ambiguous_nodes {
        if *side == 0 {
            outcomes_a.insert(*id, Outcome::Ambiguous);
        } else {
            outcomes_b.insert(*id, Outcome::Ambiguous);
        }
        locked.insert((*side, *id));
    }
    let mut pairs = Vec::new();
    for pass in &cfg.passes {
        let mut map_a: BTreeMap<String, Vec<&RefRow>> = BTreeMap::new();
        let mut map_b: BTreeMap<String, Vec<&RefRow>> = BTreeMap::new();
        for row in rows_a {
            if excluded_or_invalid.contains(&(0, row.id)) || locked.contains(&(0, row.id)) {
                continue;
            }
            if let Some(key) = row_key(row, pass, true) {
                map_a.entry(key).or_default().push(row);
            }
        }
        for row in rows_b {
            if excluded_or_invalid.contains(&(1, row.id)) || locked.contains(&(1, row.id)) {
                continue;
            }
            if let Some(key) = row_key(row, pass, false) {
                map_b.entry(key).or_default().push(row);
            }
        }
        for (key, as_) in &map_a {
            let Some(bs) = map_b.get(key) else {
                continue;
            };
            let all_ambiguous = as_.iter().any(|r| ambiguous_nodes.contains(&(0, r.id)))
                || bs.iter().any(|r| ambiguous_nodes.contains(&(1, r.id)));
            if as_.len() != 1 || bs.len() != 1 || all_ambiguous {
                for row in as_ {
                    outcomes_a.insert(row.id, Outcome::Ambiguous);
                    locked.insert((0, row.id));
                }
                for row in bs {
                    outcomes_b.insert(row.id, Outcome::Ambiguous);
                    locked.insert((1, row.id));
                }
                continue;
            }
            let (Some(a), Some(b)) = (as_.first(), bs.first()) else {
                continue;
            };
            let diffs = compare_diffs(a, b, &cfg.compare);
            let outcome = if diffs {
                Outcome::Conflict
            } else if pass.identity && pass.auto_confirm {
                Outcome::Matched
            } else {
                Outcome::PendingReview
            };
            outcomes_a.insert(a.id, outcome);
            outcomes_b.insert(b.id, outcome);
            locked.insert((0, a.id));
            locked.insert((1, b.id));
            pairs.push(RefPair {
                a: a.id,
                b: b.id,
                pass: pass.id.clone(),
                outcome,
            });
        }
    }

    RefResult {
        outcomes_a,
        outcomes_b,
        pairs,
    }
}
