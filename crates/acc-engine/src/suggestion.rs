use crate::rules::{column_index, row_of, value_at};
use acc_model::{CellRef, DatasetView, Finding, Normalized, Sha256, Suggestion, SuggestionId};
use std::collections::BTreeMap;

fn row_index_map(view: &DatasetView) -> BTreeMap<acc_model::RowId, usize> {
    view.dataset
        .row_classes
        .iter()
        .enumerate()
        .map(|(idx, _)| (row_of(view, idx), idx))
        .collect()
}

fn trimmed_proposal(value: &Normalized) -> Option<Normalized> {
    match value {
        Normalized::Text(s) => {
            let trimmed = s.trim();
            (trimmed != s.as_ref()).then(|| Normalized::Text(trimmed.into()))
        }
        Normalized::Code(s) => {
            let trimmed = s.trim();
            (trimmed != s.as_ref()).then(|| Normalized::Code(trimmed.into()))
        }
        _ => None,
    }
}

fn suggestion_id(
    cell: &CellRef,
    current: &Normalized,
    proposed: &Normalized,
    findings: &[Sha256],
) -> SuggestionId {
    let mut parts: Vec<Vec<u8>> = vec![
        cell.column.0.as_bytes().to_vec(),
        cell.row.0.to_le_bytes().to_vec(),
        format!("{current:?}").into_bytes(),
        format!("{proposed:?}").into_bytes(),
    ];
    for f in findings {
        parts.push(f.0.to_vec());
    }
    let refs: Vec<&[u8]> = parts.iter().map(Vec::as_slice).collect();
    SuggestionId(Sha256::digest_canonical(&refs))
}

#[must_use]
pub fn suggest(view: &DatasetView, findings: &[Finding]) -> Vec<Suggestion> {
    let mut suggestions = Vec::new();
    let row_indexes = row_index_map(view);
    for finding in findings {
        if finding.cells.len() != 1 {
            continue;
        }
        let Some(cell) = finding.cells.first() else {
            continue;
        };
        let Some(col_idx) = column_index(view, &cell.column) else {
            continue;
        };
        let Some(row_idx) = row_indexes.get(&cell.row).copied() else {
            continue;
        };
        let current = value_at(view, col_idx, row_idx);
        let proposed = match finding.message_key.as_ref() {
            "q.space" | "u.assert" => trimmed_proposal(&current),
            _ => None,
        };
        let Some(proposed) = proposed else {
            continue;
        };
        if proposed == current {
            continue;
        }
        let Some(some_col) = view.dataset.columns.get(col_idx) else {
            continue;
        };
        let some_cell = CellRef {
            column: some_col.id,
            row: cell.row,
        };
        let rule_hint = finding.rule.0.to_string();
        let evidence = vec![format!("rule:{rule_hint}"), "deterministic:trim".into()];
        suggestions.push(Suggestion {
            id: suggestion_id(&some_cell, &current, &proposed, &[finding.fingerprint]),
            findings: vec![finding.fingerprint],
            cell: some_cell,
            current,
            proposed,
            evidence,
            bulk_acceptable: true,
            conflict: false,
        });
    }
    let mut by_cell: BTreeMap<(acc_model::ColumnId, acc_model::RowId), Vec<usize>> =
        BTreeMap::new();
    for (idx, suggestion) in suggestions.iter().enumerate() {
        by_cell
            .entry((suggestion.cell.column, suggestion.cell.row))
            .or_default()
            .push(idx);
    }
    for indexes in by_cell.values() {
        let mut values: Vec<String> = indexes
            .iter()
            .filter_map(|i| suggestions.get(*i).map(|s| format!("{:?}", s.proposed)))
            .collect();
        values.sort();
        values.dedup();
        if values.len() > 1 {
            for idx in indexes {
                if let Some(s) = suggestions.get_mut(*idx) {
                    s.conflict = true;
                    s.bulk_acceptable = false;
                }
            }
        }
    }
    suggestions
}
