use acc_model::{
    GroupId, InvariantId, MatchGroup, Outcome, ReviewState, RowId, RunDelta, RunResult,
    ValidationReport, ValidationViolation,
};
use std::collections::BTreeMap;

fn is_paired(outcome: Outcome) -> bool {
    matches!(
        outcome,
        Outcome::Matched | Outcome::GroupMatched | Outcome::PendingReview
    )
}

#[must_use]
pub fn cross_check(runs: &[RunResult]) -> Vec<RunDelta> {
    let mut occurrences: BTreeMap<RowId, Vec<(usize, usize)>> = BTreeMap::new();
    for (run_index, run) in runs.iter().enumerate() {
        for (group_index, group) in run.groups.iter().enumerate() {
            if !is_paired(group.outcome()) {
                continue;
            }
            for row in group.rows_a() {
                occurrences
                    .entry(*row)
                    .or_default()
                    .push((run_index, group_index));
            }
        }
    }
    let mut deltas = Vec::new();
    for (row_a, refs) in occurrences {
        let distinct_runs: std::collections::BTreeSet<usize> =
            refs.iter().map(|(run_idx, _)| *run_idx).collect();
        if distinct_runs.len() < 2 {
            continue;
        }
        for (run_index, group_index) in refs {
            let Some(run) = runs.get(run_index) else {
                continue;
            };
            let Some(group) = run.groups.get(group_index) else {
                continue;
            };
            deltas.push(RunDelta {
                run_index,
                group_index,
                rows_a: vec![row_a],
                rows_b: group.rows_b().to_vec(),
                from: group.outcome(),
                to: Outcome::PendingReview,
                flag: "DoubleClaim".into(),
            });
        }
    }
    deltas.sort_by(|left, right| {
        left.run_index
            .cmp(&right.run_index)
            .then(left.group_index.cmp(&right.group_index))
            .then(left.rows_a.cmp(&right.rows_a))
    });
    deltas
}

pub fn apply_cross_check(runs: &mut [RunResult], deltas: &[RunDelta]) {
    for delta in deltas {
        let Some(run) = runs.get_mut(delta.run_index) else {
            continue;
        };
        if let Some(group) = run.groups.get(delta.group_index)
            && let Ok(updated) = MatchGroup::new(
                group.id(),
                group.kind(),
                ReviewState::NeedsReview,
                group.rows_a().to_vec(),
                group.rows_b().to_vec(),
                group.proof().clone(),
                group.diffs().to_vec(),
            )
            && let Some(slot) = run.groups.get_mut(delta.group_index)
        {
            *slot = updated;
        }
        for item in &mut run.outcomes_a {
            if delta.rows_a.contains(&item.row) {
                item.outcome = delta.to;
            }
        }
        for item in &mut run.outcomes_b {
            if delta.rows_b.contains(&item.row) {
                item.outcome = delta.to;
            }
        }
    }
}

#[must_use]
pub fn validate_run_group(runs: &[RunResult]) -> ValidationReport {
    let mut auto_by_row: BTreeMap<RowId, BTreeMap<usize, GroupId>> = BTreeMap::new();
    for (run_index, run) in runs.iter().enumerate() {
        for group in &run.groups {
            if group.state() != ReviewState::AutoConfirmed {
                continue;
            }
            if !matches!(group.outcome(), Outcome::Matched | Outcome::GroupMatched) {
                continue;
            }
            for row in group.rows_a() {
                auto_by_row
                    .entry(*row)
                    .or_default()
                    .insert(run_index, group.id());
            }
        }
    }
    let mut violations = Vec::new();
    for (row, groups) in auto_by_row {
        if groups.len() >= 2 {
            violations.push(ValidationViolation {
                invariant: InvariantId::I11,
                message: format!(
                    "side A row {} is auto-confirmed in {} runs",
                    row.0,
                    groups.len()
                )
                .into(),
            });
        }
    }
    ValidationReport {
        violations,
        unparseable: BTreeMap::new(),
    }
}
