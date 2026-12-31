use crate::normalize;
use crate::rules::RuleError;
use acc_model::{
    AppliedPatch, ColumnId, ColumnValues, DatasetView, Normalized, Origin, PatchKind, PatchOp,
    PatchSet, PatchSetId, RawValue, Revision, RowClass, RowId, Sha256,
};
use rust_decimal::Decimal;

fn err(code: &'static str, message: impl Into<String>) -> RuleError {
    RuleError::new(code, message)
}

fn row_index(row: RowId) -> usize {
    usize::try_from(row.0).unwrap_or(usize::MAX)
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

fn value_canonical(value: &Normalized) -> String {
    match value {
        Normalized::Missing => "missing".into(),
        Normalized::Text(s) | Normalized::Code(s) => format!("s:{s}"),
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
        Normalized::Invalid(reason) => format!("invalid:{reason:?}"),
    }
}

#[must_use]
pub fn cell_hash(view: &DatasetView, column: &ColumnId, row: RowId) -> Option<Sha256> {
    let col_idx = view.dataset.columns.iter().position(|c| &c.id == column)?;
    let row_idx = row_index(row);
    if row_idx >= view.dataset.row_classes.len() {
        return None;
    }
    Some(Sha256::digest(
        value_canonical(&value_at(view, col_idx, row_idx)).as_bytes(),
    ))
}

#[must_use]
pub fn row_hash(view: &DatasetView, row: RowId) -> Option<Sha256> {
    let row_idx = row_index(row);
    if row_idx >= view.dataset.row_classes.len() {
        return None;
    }
    let class = view
        .dataset
        .row_classes
        .get(row_idx)
        .map(|c| c.tag())
        .unwrap_or("blank");
    let mut parts: Vec<Vec<u8>> = vec![class.as_bytes().to_vec()];
    for col_idx in 0..view.dataset.columns.len() {
        parts.push(value_canonical(&value_at(view, col_idx, row_idx)).into_bytes());
    }
    let refs: Vec<&[u8]> = parts.iter().map(Vec::as_slice).collect();
    Some(Sha256::digest_canonical(&refs))
}

#[must_use]
pub fn dataset_hash(view: &DatasetView) -> Sha256 {
    let mut parts: Vec<Vec<u8>> = vec![view.dataset.id.0.as_bytes().to_vec()];
    for row in 0..view.dataset.row_classes.len() {
        if let Some(hash) = row_hash(view, RowId(u32::try_from(row).unwrap_or(0))) {
            parts.push(hash.0.to_vec());
        }
    }
    let refs: Vec<&[u8]> = parts.iter().map(Vec::as_slice).collect();
    Sha256::digest_canonical(&refs)
}

fn set_value(
    view: &mut DatasetView,
    col_idx: usize,
    row: usize,
    normalized: &Normalized,
) -> Result<(), RuleError> {
    let Some(column) = view.dataset.columns.get(col_idx) else {
        return Err(err("PAT-4001", "column missing"));
    };
    let Some(data) = view.dataset.cells.get_mut(col_idx) else {
        return Err(err("PAT-4001", "column data missing"));
    };
    if matches!(
        normalized,
        Normalized::Missing | Normalized::Invalid(acc_model::InvalidReason::MissingValue)
    ) {
        let slot = match &mut data.values {
            ColumnValues::Text(v) => v.get_mut(row).map(|slot| *slot = None),
            ColumnValues::Code(v) => v.get_mut(row).map(|slot| *slot = None),
            ColumnValues::Integer(v) => v.get_mut(row).map(|slot| *slot = None),
            ColumnValues::Decimal(v) => v.get_mut(row).map(|slot| *slot = None),
            ColumnValues::Money(v) => v.get_mut(row).map(|slot| *slot = None),
            ColumnValues::Date(v) => v.get_mut(row).map(|slot| *slot = None),
            ColumnValues::DateTime(v) => v.get_mut(row).map(|slot| *slot = None),
            ColumnValues::Bool(v) => v.get_mut(row).map(|slot| *slot = None),
        };
        return if slot.is_some() {
            Ok(())
        } else {
            Err(err("PAT-4001", "row out of range"))
        };
    }
    let slot = match (&mut data.values, normalized) {
        (ColumnValues::Text(v), Normalized::Text(s) | Normalized::Code(s)) => {
            v.get_mut(row).map(|slot| *slot = Some(s.clone()))
        }
        (ColumnValues::Code(v), Normalized::Text(s) | Normalized::Code(s)) => {
            v.get_mut(row).map(|slot| *slot = Some(s.clone()))
        }
        (ColumnValues::Integer(v), Normalized::Integer(n)) => {
            v.get_mut(row).map(|slot| *slot = Some(*n))
        }
        (ColumnValues::Decimal(v), Normalized::Decimal(n)) => {
            v.get_mut(row).map(|slot| *slot = Some(*n))
        }
        (ColumnValues::Decimal(v), Normalized::Integer(n)) => {
            v.get_mut(row).map(|slot| *slot = Some(Decimal::from(*n)))
        }
        (ColumnValues::Decimal(v), Normalized::Money { amount, .. }) => {
            v.get_mut(row).map(|slot| *slot = Some(*amount))
        }
        (ColumnValues::Money(v), Normalized::Money { amount, .. }) => {
            v.get_mut(row).map(|slot| *slot = Some(*amount))
        }
        (ColumnValues::Money(v), Normalized::Decimal(n)) => {
            v.get_mut(row).map(|slot| *slot = Some(*n))
        }
        (ColumnValues::Date(v), Normalized::Date(d)) => v.get_mut(row).map(|slot| *slot = Some(*d)),
        (ColumnValues::Date(v), Normalized::DateTime(d)) => {
            v.get_mut(row).map(|slot| *slot = Some(d.date()))
        }
        (ColumnValues::DateTime(v), Normalized::DateTime(d)) => {
            v.get_mut(row).map(|slot| *slot = Some(*d))
        }
        (ColumnValues::Bool(v), Normalized::Bool(b)) => v.get_mut(row).map(|slot| *slot = Some(*b)),
        _ => {
            let _ = column;
            return Err(err("PAT-4001", "new value is not valid for column type"));
        }
    };
    if slot.is_none() {
        return Err(err("PAT-4001", "row out of range"));
    }
    Ok(())
}

pub fn apply_patch(view: &DatasetView, patch: &PatchSet) -> Result<AppliedPatch, RuleError> {
    if patch.dataset != view.dataset.id {
        return Err(err("PAT-4001", "patch targets another dataset"));
    }
    if patch.ops.is_empty() {
        return Err(err("PAT-4001", "patch has no operations"));
    }
    let before_hash = dataset_hash(view);
    let mut next = view.clone();
    let mut inverse_ops = Vec::new();
    for op in &patch.ops {
        match op {
            PatchOp::SetCell {
                row,
                column,
                expected,
                new,
            } => {
                let Some(col_idx) = next.dataset.columns.iter().position(|c| &c.id == column)
                else {
                    return Err(err("PAT-4001", "column not found"));
                };
                let row_idx = row_index(*row);
                if row_idx >= next.dataset.row_classes.len() {
                    return Err(err("PAT-4001", "row not found"));
                }
                if next.dataset.row_classes.get(row_idx) == Some(&RowClass::Excluded) {
                    return Err(err("PAT-4001", "row is excluded"));
                }
                let old_value = value_at(&next, col_idx, row_idx);
                let old_hash = Sha256::digest(value_canonical(&old_value).as_bytes());
                if old_hash != *expected {
                    return Err(err("PAT-4001", "stale cell hash"));
                }
                let Some(column_meta) = next.dataset.columns.get(col_idx).cloned() else {
                    return Err(err("PAT-4001", "column not found"));
                };
                let normalized = if patch.kind == PatchKind::Undo
                    && matches!(
                        column_meta.logical,
                        acc_model::LogicalType::Text | acc_model::LogicalType::Code
                    )
                    && let RawValue::Text(text) = new
                {
                    Normalized::Text(text.clone())
                } else {
                    normalize(new, &column_meta.norm).0
                };
                if matches!(normalized, Normalized::Invalid(_)) {
                    return Err(err("PAT-4001", "new value is invalid"));
                }
                set_value(&mut next, col_idx, row_idx, &normalized)?;
                let new_hash =
                    Sha256::digest(value_canonical(&value_at(&next, col_idx, row_idx)).as_bytes());
                inverse_ops.push(PatchOp::SetCellExact {
                    row: *row,
                    column: *column,
                    expected: new_hash,
                    value: old_value,
                });
            }
            PatchOp::SetCellExact {
                row,
                column,
                expected,
                value,
            } => {
                let Some(col_idx) = next.dataset.columns.iter().position(|c| &c.id == column)
                else {
                    return Err(err("PAT-4001", "column not found"));
                };
                let row_idx = row_index(*row);
                if row_idx >= next.dataset.row_classes.len() {
                    return Err(err("PAT-4001", "row not found"));
                }
                if next.dataset.row_classes.get(row_idx) == Some(&RowClass::Excluded) {
                    return Err(err("PAT-4001", "row is excluded"));
                }
                let old_value = value_at(&next, col_idx, row_idx);
                let old_hash = Sha256::digest(value_canonical(&old_value).as_bytes());
                if old_hash != *expected {
                    return Err(err("PAT-4001", "stale cell hash"));
                }
                set_value(&mut next, col_idx, row_idx, value)?;
                let new_hash =
                    Sha256::digest(value_canonical(&value_at(&next, col_idx, row_idx)).as_bytes());
                inverse_ops.push(PatchOp::SetCellExact {
                    row: *row,
                    column: *column,
                    expected: new_hash,
                    value: old_value,
                });
            }
            PatchOp::ExcludeRow {
                row,
                expected,
                reason: _,
            } => {
                let row_idx = row_index(*row);
                let Some(current_class) = next.dataset.row_classes.get(row_idx).copied() else {
                    return Err(err("PAT-4001", "row not found"));
                };
                if current_class != RowClass::Data {
                    return Err(err("PAT-4001", "only Data rows can be excluded"));
                }
                let current_hash =
                    row_hash(&next, *row).ok_or_else(|| err("PAT-4001", "row not found"))?;
                if current_hash != *expected {
                    return Err(err("PAT-4001", "stale row hash"));
                }
                if let Some(slot) = next.dataset.row_classes.get_mut(row_idx) {
                    *slot = RowClass::Excluded;
                }
                let after =
                    row_hash(&next, *row).ok_or_else(|| err("PAT-4001", "row not found"))?;
                inverse_ops.push(PatchOp::RestoreRow {
                    row: *row,
                    expected: after,
                });
            }
            PatchOp::RestoreRow { row, expected } => {
                let row_idx = row_index(*row);
                let Some(current_class) = next.dataset.row_classes.get(row_idx).copied() else {
                    return Err(err("PAT-4001", "row not found"));
                };
                if current_class != RowClass::Excluded {
                    return Err(err("PAT-4001", "row is not excluded"));
                }
                let current_hash =
                    row_hash(&next, *row).ok_or_else(|| err("PAT-4001", "row not found"))?;
                if current_hash != *expected {
                    return Err(err("PAT-4001", "stale row hash"));
                }
                if let Some(slot) = next.dataset.row_classes.get_mut(row_idx) {
                    *slot = RowClass::Data;
                }
                let after =
                    row_hash(&next, *row).ok_or_else(|| err("PAT-4001", "row not found"))?;
                inverse_ops.push(PatchOp::ExcludeRow {
                    row: *row,
                    expected: after,
                    reason: "restore".into(),
                });
            }
        }
    }
    let new_revision = Revision(next.revision.0.saturating_add(1));
    next.revision = new_revision;
    next.head_revision = new_revision;
    let after_hash = dataset_hash(&next);
    let mut applied_patch = patch.clone();
    applied_patch.applied_revision = Some(new_revision);
    let inverse = PatchSet {
        id: PatchSetId::from_u128(u128::from(new_revision.0.saturating_add(10_000))),
        dataset: patch.dataset,
        kind: PatchKind::Undo,
        ops: inverse_ops,
        origin: Origin::System,
        applied_revision: None,
        reverts: Some(patch.id),
    };
    Ok(AppliedPatch {
        view: next,
        patch: applied_patch,
        inverse,
        before_hash,
        after_hash,
    })
}
