use crate::normalize;
use crate::rules::RuleError;
use acc_model::{
    ColumnSpec, LogicalType, MappingProposal, MappingReason, NormSpec, Normalized, RawValue,
    ReconConfig, ReconPass, TableSpec,
};
use std::collections::BTreeSet;

#[derive(Clone, Debug)]
pub struct ValidConfig {
    config: ReconConfig,
    a: TableSpec,
    b: TableSpec,
}

impl ValidConfig {
    #[must_use]
    pub fn config(&self) -> &ReconConfig {
        &self.config
    }

    #[must_use]
    pub fn a(&self) -> &TableSpec {
        &self.a
    }

    #[must_use]
    pub fn b(&self) -> &TableSpec {
        &self.b
    }
}

fn err(code: &'static str, message: impl Into<String>) -> RuleError {
    RuleError::new(code, message)
}

fn compatible(a: LogicalType, b: LogicalType) -> bool {
    if a == b {
        return true;
    }
    matches!(
        (a, b),
        (LogicalType::Text, LogicalType::Code)
            | (LogicalType::Code, LogicalType::Text)
            | (LogicalType::Integer, LogicalType::Decimal)
            | (LogicalType::Decimal, LogicalType::Integer)
            | (LogicalType::Date, LogicalType::DateTime)
            | (LogicalType::DateTime, LogicalType::Date)
    )
}

fn find_column<'a>(spec: &'a TableSpec, header: &str) -> Option<&'a ColumnSpec> {
    spec.columns.iter().find(|c| c.header.as_ref() == header)
}

fn require_column<'a>(
    spec: &'a TableSpec,
    header: &str,
    side: &str,
) -> Result<&'a ColumnSpec, RuleError> {
    find_column(spec, header).ok_or_else(|| {
        err(
            "VAL-3101",
            format!("mapped column {header} is missing on side {side}"),
        )
    })
}

fn require_key_pair(a: &ColumnSpec, b: &ColumnSpec) -> Result<(), RuleError> {
    if compatible(a.logical, b.logical) {
        Ok(())
    } else {
        Err(err(
            "VAL-3102",
            format!(
                "type mismatch between {} and {}",
                a.header.as_ref(),
                b.header.as_ref()
            ),
        ))
    }
}

fn validate_pass(
    pass: &ReconPass,
    a: &TableSpec,
    b: &TableSpec,
    seen: &mut BTreeSet<String>,
) -> Result<(), RuleError> {
    if pass.id.0.trim().is_empty() {
        return Err(err("VAL-3103", "pass id is empty"));
    }
    if !seen.insert(pass.id.0.to_string()) {
        return Err(err("VAL-3103", "duplicate pass id"));
    }
    match pass.kind {
        acc_model::PassKind::Exact => {
            if pass.keys.len() != 1 {
                return Err(err("VAL-3103", "exact pass needs exactly one key"));
            }
        }
        acc_model::PassKind::Composite => {
            if pass.keys.len() < 2 {
                return Err(err("VAL-3103", "composite pass needs at least two keys"));
            }
        }
        acc_model::PassKind::Normalized | acc_model::PassKind::Group => {
            if pass.keys.is_empty() {
                return Err(err("VAL-3103", "pass needs at least one key"));
            }
        }
    }
    if let Some(profile) = &pass.profile
        && profile.0.trim().is_empty()
    {
        return Err(err("VAL-3103", "pass profile is empty"));
    }
    if pass.kind == acc_model::PassKind::Normalized {
        let Some(profile) = &pass.profile else {
            return Err(err("VAL-3103", "normalized pass needs an explicit profile"));
        };
        if !matches!(
            profile.0.as_ref(),
            "strict" | "trim_case_nfc" | "code_zero_strip"
        ) {
            return Err(err("VAL-3103", "unknown normalized profile"));
        }
    }
    for key in &pass.keys {
        if key.a.trim().is_empty() || key.b.trim().is_empty() {
            return Err(err("VAL-3103", "empty key column"));
        }
        let ca = require_column(a, &key.a, "A")?;
        let cb = require_column(b, &key.b, "B")?;
        require_key_pair(ca, cb)?;
    }
    Ok(())
}

pub fn validate_config(
    cfg: &ReconConfig,
    a: &TableSpec,
    b: &TableSpec,
) -> Result<ValidConfig, RuleError> {
    if cfg.side_a.dataset != a.dataset || cfg.side_b.dataset != b.dataset {
        return Err(err("VAL-3104", "config side references another dataset"));
    }
    if cfg.passes.is_empty() {
        return Err(err("VAL-3103", "config needs at least one pass"));
    }
    for required in &cfg.required {
        if required.trim().is_empty() {
            return Err(err("VAL-3103", "empty required column"));
        }
        require_column(a, required, "A")?;
        require_column(b, required, "B")?;
    }
    let mut seen = BTreeSet::new();
    for pass in &cfg.passes {
        validate_pass(pass, a, b, &mut seen)?;
    }
    for compare in &cfg.compare {
        if compare.a.trim().is_empty() || compare.b.trim().is_empty() {
            return Err(err("VAL-3103", "empty compare column"));
        }
        if compare.tolerance < rust_decimal::Decimal::ZERO || compare.tolerance_days < 0 {
            return Err(err("VAL-3103", "negative compare tolerance"));
        }
        let ca = require_column(a, &compare.a, "A")?;
        let cb = require_column(b, &compare.b, "B")?;
        require_key_pair(ca, cb)?;
        let numeric = matches!(
            ca.logical,
            LogicalType::Integer | LogicalType::Decimal | LogicalType::Money
        );
        let date_like = matches!(ca.logical, LogicalType::Date | LogicalType::DateTime);
        if numeric {
            if compare.tolerance_days != 0 {
                return Err(err(
                    "VAL-3103",
                    "toleranceDays is only valid for date comparisons",
                ));
            }
        } else if date_like {
            if compare.tolerance != rust_decimal::Decimal::ZERO {
                return Err(err(
                    "VAL-3103",
                    "numeric tolerance is only valid for numeric comparisons",
                ));
            }
        } else if compare.tolerance != rust_decimal::Decimal::ZERO || compare.tolerance_days != 0 {
            return Err(err(
                "VAL-3103",
                "tolerance is not valid for text or boolean comparisons",
            ));
        }
    }
    if let Some(group) = &cfg.group {
        if group.keys.is_empty() {
            return Err(err("VAL-3103", "group rule needs at least one key"));
        }
        if group.tolerance < rust_decimal::Decimal::ZERO {
            return Err(err("VAL-3103", "negative group tolerance"));
        }
        for key in &group.keys {
            if key.a.trim().is_empty() || key.b.trim().is_empty() {
                return Err(err("VAL-3103", "empty group key column"));
            }
            let ca = require_column(a, &key.a, "A")?;
            let cb = require_column(b, &key.b, "B")?;
            require_key_pair(ca, cb)?;
        }
    }
    if let Some(fuzzy) = &cfg.fuzzy {
        if fuzzy.top_k == 0 {
            return Err(err("VAL-3103", "fuzzy topK must be positive"));
        }
        if !fuzzy.min_score.is_finite() || !(0.0..=1.0).contains(&fuzzy.min_score) {
            return Err(err("VAL-3103", "fuzzy minScore must be between 0 and 1"));
        }
        for block in &fuzzy.block {
            require_column(a, block, "A")?;
            require_column(b, block, "B")?;
        }
    }
    Ok(ValidConfig {
        config: cfg.clone(),
        a: a.clone(),
        b: b.clone(),
    })
}

fn canonical_header(header: &str) -> String {
    let normalized = match normalize(&RawValue::Text(header.into()), &NormSpec::default()) {
        (Normalized::Text(text), _) | (Normalized::Code(text), _) => text.to_string(),
        _ => header.to_string(),
    };
    normalized
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '_' | '-' | '.' | '/'))
        .flat_map(char::to_lowercase)
        .collect()
}

fn levenshtein(a: &[char], b: &[char]) -> usize {
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut curr = vec![0usize; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        if let Some(first) = curr.first_mut() {
            *first = i + 1;
        }
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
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
    prev.get(b.len()).copied().unwrap_or(0)
}

fn header_score(a: &str, b: &str) -> Option<(u8, MappingReason)> {
    if a == b {
        return Some((100, MappingReason::ExactHeader));
    }
    let ca: Vec<char> = canonical_header(a).chars().collect();
    let cb: Vec<char> = canonical_header(b).chars().collect();
    if ca.is_empty() || cb.is_empty() {
        return None;
    }
    if ca == cb {
        return Some((95, MappingReason::NormalizedHeader));
    }
    let max_len = ca.len().max(cb.len());
    let distance = levenshtein(&ca, &cb);
    let score = 100usize.saturating_sub(distance.saturating_mul(100) / max_len);
    if score >= 60 {
        Some((
            u8::try_from(score).unwrap_or(100),
            MappingReason::SimilarHeader,
        ))
    } else {
        None
    }
}

#[must_use]
pub fn propose_mapping(a: &TableSpec, b: &TableSpec) -> Vec<MappingProposal> {
    let mut candidates: Vec<(u8, usize, usize, MappingReason)> = Vec::new();
    for (ia, ca) in a.columns.iter().enumerate() {
        for (ib, cb) in b.columns.iter().enumerate() {
            if !compatible(ca.logical, cb.logical) {
                continue;
            }
            if let Some((score, reason)) = header_score(&ca.header, &cb.header) {
                candidates.push((score, ia, ib, reason));
            }
        }
    }
    candidates.sort_by(|x, y| y.0.cmp(&x.0).then(x.1.cmp(&y.1)).then(x.2.cmp(&y.2)));
    let mut used_a = BTreeSet::new();
    let mut used_b = BTreeSet::new();
    let mut out = Vec::new();
    for (score, ia, ib, reason) in candidates {
        if !used_a.insert(ia) || !used_b.insert(ib) {
            continue;
        }
        if let (Some(ca), Some(cb)) = (a.columns.get(ia), b.columns.get(ib)) {
            out.push(MappingProposal {
                a_source: ca.source_col,
                b_source: cb.source_col,
                a_header: ca.header.clone(),
                b_header: cb.header.clone(),
                score,
                reason,
            });
        }
    }
    out
}
