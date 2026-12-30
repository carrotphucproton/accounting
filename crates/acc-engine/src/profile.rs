use acc_model::{ColumnProfile, DatasetView, InvalidReason, Normalized};
use std::collections::BTreeSet;

fn value_key(value: &Normalized) -> String {
    match value {
        Normalized::Missing => "missing".into(),
        Normalized::Text(s) | Normalized::Code(s) => format!("s:{s}"),
        Normalized::Integer(n) => format!("i:{n}"),
        Normalized::Decimal(n) => format!("d:{n}"),
        Normalized::Money { amount, currency } => {
            format!(
                "m:{amount}:{}",
                currency.as_ref().map_or("", |c| c.0.as_ref())
            )
        }
        Normalized::Date(d) => format!("date:{d}"),
        Normalized::DateTime(d) => format!("dt:{d}"),
        Normalized::Bool(b) => format!("b:{b}"),
        Normalized::Invalid(reason) => format!("invalid:{}", reason_tag(reason)),
    }
}

fn reason_tag(reason: &InvalidReason) -> &'static str {
    match reason {
        InvalidReason::MissingValue => "missing_value",
        InvalidReason::NotParseable => "not_parseable",
        InvalidReason::OutOfRange => "out_of_range",
        InvalidReason::AmbiguousDate => "ambiguous_date",
        InvalidReason::AmbiguousSeparator => "ambiguous_separator",
        InvalidReason::Series60 => "series60",
        InvalidReason::NoCachedValue => "no_cached_value",
        InvalidReason::FormulaError => "formula_error",
        InvalidReason::PrecisionLost => "precision_lost",
    }
}

/// Profile every column over data rows only.
#[must_use]
pub fn profile(view: &DatasetView) -> Vec<ColumnProfile> {
    let dataset = &view.dataset;
    let data_rows: Vec<usize> = dataset
        .row_classes
        .iter()
        .enumerate()
        .filter_map(|(idx, class)| (*class == acc_model::RowClass::Data).then_some(idx))
        .collect();
    let mut out = Vec::with_capacity(dataset.columns.len());
    for (col_idx, column) in dataset.columns.iter().enumerate() {
        let Some(data) = dataset.cells.get(col_idx) else {
            continue;
        };
        let mut missing = 0u64;
        let mut invalid = 0u64;
        let mut distinct: BTreeSet<String> = BTreeSet::new();
        for &row_idx in &data_rows {
            let value = data
                .values
                .normalized_at(row_idx, column.norm.currency.as_ref());
            if value == Normalized::Missing {
                missing += 1;
            }
            if matches!(value, Normalized::Invalid(_)) {
                invalid += 1;
            }
            if value != Normalized::Missing && !matches!(value, Normalized::Invalid(_)) {
                distinct.insert(value_key(&value));
            }
        }
        out.push(ColumnProfile {
            column: column.id,
            logical: column.logical,
            total: u64::try_from(data_rows.len()).unwrap_or(u64::MAX),
            missing,
            invalid,
            distinct: u64::try_from(distinct.len()).unwrap_or(u64::MAX),
        });
    }
    out
}
