use crate::config::ValidConfig;
use crate::patch::row_hash;
use crate::reconcile::canonical_pair_key;
use crate::rules::RuleError;
use acc_model::{
    ColumnPair, DatasetView, Decision, DecisionAction, FieldDiff, GroupId, MatchGroup, MatchKind,
    Outcome, PassId, Proof, Rejection, ReviewState, RowId, RunDelta, RunResult, ValidationReport,
};
use std::collections::BTreeSet;

fn err(code: &'static str, message: impl Into<String>) -> RuleError {
    RuleError::new(code, message)
}

fn outcome_of(run: &RunResult, row: RowId, side_a: bool) -> Option<Outcome> {
    let outcomes = if side_a {
        &run.outcomes_a
    } else {
        &run.outcomes_b
    };
    outcomes
        .iter()
        .find(|item| item.row == row)
        .map(|item| item.outcome)
}

fn row_in_group(group: &MatchGroup, row: RowId, side_a: bool) -> bool {
    if side_a {
        group.rows_a().contains(&row)
    } else {
        group.rows_b().contains(&row)
    }
}

fn group_for_rows(run: &RunResult, rows_a: &[RowId], rows_b: &[RowId]) -> Option<usize> {
    run.groups.iter().position(|group| {
        rows_a.iter().all(|row| row_in_group(group, *row, true))
            && rows_b.iter().all(|row| row_in_group(group, *row, false))
    })
}

fn updated_group(group: &MatchGroup, state: ReviewState) -> Option<MatchGroup> {
    MatchGroup::new(
        group.id(),
        group.kind(),
        state,
        group.rows_a().to_vec(),
        group.rows_b().to_vec(),
        group.proof().clone(),
        group.diffs().to_vec(),
    )
    .ok()
}

fn manual_proof(cfg: &ValidConfig, rows_a: &[RowId], rows_b: &[RowId]) -> Proof {
    let mut key = Vec::new();
    if let Some(pass) = cfg.config().passes.first() {
        for pair in &pass.keys {
            let ca = cfg
                .a()
                .columns
                .iter()
                .find(|c| c.header.as_ref() == pair.a.as_ref());
            let cb = cfg
                .b()
                .columns
                .iter()
                .find(|c| c.header.as_ref() == pair.b.as_ref());
            if let (Some(ca), Some(cb)) = (ca, cb) {
                key.push((
                    ColumnPair {
                        a: acc_model::ColumnId::derive(cfg.a().dataset, ca.source_col),
                        b: acc_model::ColumnId::derive(cfg.b().dataset, cb.source_col),
                    },
                    "manual".into(),
                ));
            }
        }
    }
    if key.is_empty() {
        let ca = cfg.a().columns.first();
        let cb = cfg.b().columns.first();
        if let (Some(ca), Some(cb)) = (ca, cb) {
            key.push((
                ColumnPair {
                    a: acc_model::ColumnId::derive(cfg.a().dataset, ca.source_col),
                    b: acc_model::ColumnId::derive(cfg.b().dataset, cb.source_col),
                },
                "manual".into(),
            ));
        }
    }
    Proof {
        pass: PassId("manual".into()),
        key,
        steps: Vec::new(),
        uniqueness: (
            u32::try_from(rows_a.len()).unwrap_or(0),
            u32::try_from(rows_b.len()).unwrap_or(0),
        ),
        aggregate: None,
        origin: acc_model::Origin::User(acc_model::TaskId::from_u128(0)),
    }
}

fn verify_hashes(a: &DatasetView, b: &DatasetView, decision: &Decision) -> Result<(), RuleError> {
    let mut expected = Vec::new();
    for row in decision.rows_a() {
        expected.push(row_hash(a, *row).ok_or_else(|| err("PAT-4001", "row not found"))?);
    }
    for row in decision.rows_b() {
        expected.push(row_hash(b, *row).ok_or_else(|| err("PAT-4001", "row not found"))?);
    }
    if expected != decision.expected_row_hashes() {
        return Err(err("PAT-4001", "stale decision row hashes"));
    }
    Ok(())
}

fn check_exclusivity(
    run: &RunResult,
    decision: &Decision,
    target_group: Option<usize>,
) -> Result<(), RuleError> {
    for (idx, group) in run.groups.iter().enumerate() {
        if Some(idx) == target_group {
            continue;
        }
        if !matches!(
            group.state(),
            ReviewState::AutoConfirmed | ReviewState::UserConfirmed
        ) {
            continue;
        }
        for row in decision.rows_a() {
            if group.rows_a().contains(row) {
                return Err(err("REC-5004", "row A already confirmed in another group"));
            }
        }
        for row in decision.rows_b() {
            if group.rows_b().contains(row) {
                return Err(err("REC-5004", "row B already confirmed in another group"));
            }
        }
    }
    let target_rows_a: BTreeSet<RowId> = target_group
        .and_then(|idx| run.groups.get(idx))
        .map(|g| g.rows_a().iter().copied().collect())
        .unwrap_or_default();
    let target_rows_b: BTreeSet<RowId> = target_group
        .and_then(|idx| run.groups.get(idx))
        .map(|g| g.rows_b().iter().copied().collect())
        .unwrap_or_default();
    for row in decision.rows_a() {
        if !target_rows_a.contains(row) && outcome_of(run, *row, true) == Some(Outcome::Matched) {
            return Err(err("REC-5004", "row A already matched"));
        }
    }
    for row in decision.rows_b() {
        if !target_rows_b.contains(row) && outcome_of(run, *row, false) == Some(Outcome::Matched) {
            return Err(err("REC-5004", "row B already matched"));
        }
    }
    Ok(())
}

fn set_outcome(run: &mut RunResult, rows_a: &[RowId], rows_b: &[RowId], outcome: Outcome) {
    for item in &mut run.outcomes_a {
        if rows_a.contains(&item.row) {
            item.outcome = outcome;
        }
    }
    for item in &mut run.outcomes_b {
        if rows_b.contains(&item.row) {
            item.outcome = outcome;
        }
    }
}

/// Apply a review decision and return its delta. Use `apply_decision_to_run` to
/// obtain the updated `RunResult` as well.
pub fn apply_decision(
    cfg: &ValidConfig,
    a: &DatasetView,
    b: &DatasetView,
    run: &RunResult,
    decision: &Decision,
) -> Result<RunDelta, RuleError> {
    let (_, delta) = apply_decision_to_run(cfg, a, b, run, decision)?;
    Ok(delta)
}

pub fn apply_decision_to_run(
    cfg: &ValidConfig,
    a: &DatasetView,
    b: &DatasetView,
    run: &RunResult,
    decision: &Decision,
) -> Result<(RunResult, RunDelta), RuleError> {
    verify_hashes(a, b, decision)?;
    let mut next = run.clone();
    let rows_a = decision.rows_a();
    let rows_b = decision.rows_b();
    let from = outcome_of(run, rows_a.first().copied().unwrap_or(RowId(0)), true)
        .unwrap_or(Outcome::Unmatched);
    let mut target_group = group_for_rows(run, rows_a, rows_b);
    let mut flag: Box<str> = "decision".into();
    let to;
    match decision.action() {
        DecisionAction::Note => {
            to = from;
            flag = "note".into();
        }
        DecisionAction::Reject | DecisionAction::Unmatch => {
            check_exclusivity(run, decision, target_group)?;
            if let Some(idx) = target_group
                && let Some(group) = run.groups.get(idx)
                && let Some(updated) = updated_group(group, ReviewState::UserRejected)
                && let Some(slot) = next.groups.get_mut(idx)
            {
                *slot = updated;
            }
            set_outcome(&mut next, rows_a, rows_b, Outcome::Unmatched);
            to = Outcome::Unmatched;
            flag = "user_rejected".into();
        }
        DecisionAction::Confirm => {
            check_exclusivity(run, decision, target_group)?;
            if let Some(idx) = target_group {
                if let Some(group) = run.groups.get(idx) {
                    if let Some(updated) = updated_group(group, ReviewState::UserConfirmed)
                        && let Some(slot) = next.groups.get_mut(idx)
                    {
                        *slot = updated;
                    }
                    to = if group.diffs().is_empty() {
                        if group.kind() == MatchKind::Group {
                            Outcome::GroupMatched
                        } else {
                            Outcome::Matched
                        }
                    } else {
                        Outcome::Conflict
                    };
                } else {
                    to = Outcome::Conflict;
                }
            } else {
                // Potential or Ambiguous: create a manual group for the chosen rows.
                let proof = manual_proof(cfg, rows_a, rows_b);
                let diffs: Vec<FieldDiff> =
                    if let (Some(ra), Some(rb)) = (rows_a.first(), rows_b.first()) {
                        match (usize::try_from(ra.0), usize::try_from(rb.0)) {
                            (Ok(ra), Ok(rb)) => crate::reconcile::compare_diffs(cfg, a, b, ra, rb),
                            _ => Vec::new(),
                        }
                    } else {
                        Vec::new()
                    };
                let new_id = GroupId::from_u128(
                    u128::try_from(run.groups.len())
                        .unwrap_or(0)
                        .saturating_add(1000),
                );
                let group = MatchGroup::new(
                    new_id,
                    MatchKind::Manual,
                    ReviewState::UserConfirmed,
                    rows_a.to_vec(),
                    rows_b.to_vec(),
                    proof,
                    diffs,
                )
                .map_err(|_| err("REC-5004", "cannot create manual match group"))?;
                let has_diffs = !group.diffs().is_empty();
                next.groups.push(group);
                target_group = Some(next.groups.len().saturating_sub(1));
                to = if has_diffs {
                    Outcome::Conflict
                } else if rows_a.len() == 1 && rows_b.len() == 1 {
                    Outcome::Matched
                } else {
                    Outcome::Conflict
                };
            }
            set_outcome(&mut next, rows_a, rows_b, to);
        }
    }
    let group_index = target_group.unwrap_or(usize::MAX);
    let delta = RunDelta {
        run_index: 0,
        group_index,
        rows_a: rows_a.to_vec(),
        rows_b: rows_b.to_vec(),
        from,
        to,
        flag,
    };
    let report: ValidationReport = crate::validate_run(cfg, a, b, &next);
    if !report.is_valid() {
        return Err(err(
            "REC-5004",
            format!("decision produced invalid run: {:?}", report.violations),
        ));
    }
    Ok((next, delta))
}

/// Build a rejection marker for a decision so a later reconcile run will not
/// auto-confirm the same pair, even if unrelated cells changed.
#[must_use]
pub fn decision_rejection(
    cfg: &ValidConfig,
    a: &DatasetView,
    b: &DatasetView,
    decision: &Decision,
) -> Option<Rejection> {
    if !matches!(
        decision.action(),
        DecisionAction::Reject | DecisionAction::Unmatch
    ) {
        return None;
    }
    let row_a = decision.rows_a().first().copied()?;
    let row_b = decision.rows_b().first().copied()?;
    let keys = cfg.config().passes.first()?.keys.clone();
    let hash = canonical_pair_key(
        cfg,
        a,
        b,
        usize::try_from(row_a.0).ok()?,
        usize::try_from(row_b.0).ok()?,
        &keys,
    );
    Some(Rejection { key_hash: hash })
}
