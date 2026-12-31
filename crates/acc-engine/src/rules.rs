use crate::profile::profile;
use acc_model::{
    CancelToken, CellRef, Column, ColumnId, ColumnProfile, ColumnSpec, DatasetView, Finding,
    InvalidReason, NormSpec, Normalized, QualityReport, RowClass, RuleClass, RuleConfig, RuleId,
    RuleMeta, RuleReport, RuleStatus, Severity, Sha256, TableSpec,
};
use rust_decimal::Decimal;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleError {
    pub code: &'static str,
    pub message: String,
}

impl RuleError {
    pub(crate) fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

pub trait FindingSink {
    fn emit(&mut self, finding: Finding);
}

pub struct RuleContext<'a> {
    pub view: &'a DatasetView,
    pub profiles: &'a [ColumnProfile],
    pub cancel: &'a CancelToken,
}

impl RuleContext<'_> {
    pub(crate) fn check_cancel(&self, row_idx: usize) -> Result<(), RuleError> {
        if row_idx % 4096 == 0 && self.cancel.is_cancelled() {
            Err(RuleError::new("RES-6001", "cancelled"))
        } else {
            Ok(())
        }
    }
}

pub trait Rule: Send + Sync {
    fn meta(&self) -> &RuleMeta;
    fn validate_config(&self, cfg: &RuleConfig, schema: &TableSpec) -> Result<(), RuleError>;
    fn evaluate(
        &self,
        ctx: &RuleContext<'_>,
        cfg: &RuleConfig,
        out: &mut dyn FindingSink,
    ) -> Result<(), RuleError>;
    fn skip_reason(&self, _ctx: &RuleContext<'_>, _cfg: &RuleConfig) -> Option<String> {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BuiltinKind {
    Required,
    TypeCheck,
    Date,
    DupKey,
    TaxIdShape,
    DupRow,
    Space,
    CodeZero,
    ZeroLostRisk,
    NameVariant,
    FormulaNoCache,
    Precision,
    TotalMismatch,
    OutlierMad,
    SchemaDiff,
}

pub struct BuiltinRule {
    meta: RuleMeta,
    kind: BuiltinKind,
}

fn meta_for(kind: BuiltinKind) -> RuleMeta {
    let (id, class, severity, priority) = match kind {
        BuiltinKind::Required => ("Q-REQUIRED", RuleClass::HardValidation, Severity::Error, 10),
        BuiltinKind::TypeCheck => ("Q-TYPE", RuleClass::HardValidation, Severity::Error, 20),
        BuiltinKind::Date => ("Q-DATE", RuleClass::HardValidation, Severity::Error, 30),
        BuiltinKind::DupKey => ("Q-DUP-KEY", RuleClass::HardValidation, Severity::Error, 40),
        BuiltinKind::TaxIdShape => (
            "Q-TAXID-SHAPE",
            RuleClass::SoftValidation,
            Severity::Warning,
            50,
        ),
        BuiltinKind::DupRow => (
            "Q-DUP-ROW",
            RuleClass::SoftValidation,
            Severity::Warning,
            60,
        ),
        BuiltinKind::Space => ("Q-SPACE", RuleClass::SoftValidation, Severity::Warning, 70),
        BuiltinKind::CodeZero => (
            "Q-CODE-ZERO",
            RuleClass::SoftValidation,
            Severity::Warning,
            80,
        ),
        BuiltinKind::ZeroLostRisk => (
            "Q-ZERO-LOST-RISK",
            RuleClass::SoftValidation,
            Severity::Warning,
            90,
        ),
        BuiltinKind::NameVariant => (
            "Q-NAME-VARIANT",
            RuleClass::SoftValidation,
            Severity::Warning,
            100,
        ),
        BuiltinKind::FormulaNoCache => (
            "Q-FORMULA-NOCACHE",
            RuleClass::HardValidation,
            Severity::Error,
            110,
        ),
        BuiltinKind::Precision => (
            "Q-PRECISION",
            RuleClass::SoftValidation,
            Severity::Warning,
            120,
        ),
        BuiltinKind::TotalMismatch => (
            "Q-TOTAL-MISMATCH",
            RuleClass::SoftValidation,
            Severity::Warning,
            130,
        ),
        BuiltinKind::OutlierMad => ("Q-OUTLIER-MAD", RuleClass::Anomaly, Severity::Info, 140),
        BuiltinKind::SchemaDiff => (
            "Q-SCHEMA-DIFF",
            RuleClass::SoftValidation,
            Severity::Warning,
            150,
        ),
    };
    RuleMeta {
        id: RuleId(id.into()),
        version: 1,
        class,
        default_severity: severity,
        depends_on: Vec::new(),
        priority,
    }
}

impl BuiltinRule {
    fn new(kind: BuiltinKind) -> Self {
        Self {
            meta: meta_for(kind),
            kind,
        }
    }
}

#[must_use]
pub fn builtin_rules() -> Vec<Box<dyn Rule>> {
    [
        BuiltinKind::Required,
        BuiltinKind::TypeCheck,
        BuiltinKind::Date,
        BuiltinKind::DupKey,
        BuiltinKind::TaxIdShape,
        BuiltinKind::DupRow,
        BuiltinKind::Space,
        BuiltinKind::CodeZero,
        BuiltinKind::ZeroLostRisk,
        BuiltinKind::NameVariant,
        BuiltinKind::FormulaNoCache,
        BuiltinKind::Precision,
        BuiltinKind::TotalMismatch,
        BuiltinKind::OutlierMad,
        BuiltinKind::SchemaDiff,
    ]
    .into_iter()
    .map(|kind| {
        let rule: Box<dyn Rule> = Box::new(BuiltinRule::new(kind));
        rule
    })
    .collect()
}

pub struct RuleSet {
    rules: Vec<Box<dyn Rule>>,
    configs: BTreeMap<RuleId, RuleConfig>,
}

impl RuleSet {
    #[must_use]
    pub fn new(rules: Vec<Box<dyn Rule>>) -> Self {
        Self {
            rules,
            configs: BTreeMap::new(),
        }
    }

    #[must_use]
    pub fn builtin() -> Self {
        Self::new(builtin_rules())
    }

    #[must_use]
    pub fn with_rules(mut self, mut rules: Vec<Box<dyn Rule>>) -> Self {
        self.rules.append(&mut rules);
        self
    }

    #[must_use]
    pub fn with_config(mut self, config: RuleConfig) -> Self {
        self.configs.insert(config.rule.clone(), config);
        self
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

pub(crate) fn normalized_key(value: &Normalized) -> String {
    match value {
        Normalized::Missing => "".into(),
        Normalized::Text(s) | Normalized::Code(s) => format!("s:{s}"),
        Normalized::Integer(n) => format!("i:{n}"),
        Normalized::Decimal(n) => format!("d:{}", n.normalize()),
        Normalized::Money { amount, currency } => {
            format!(
                "m:{}:{}",
                amount.normalize(),
                currency.as_ref().map_or("", |c| c.0.as_ref())
            )
        }
        Normalized::Date(d) => format!("date:{d}"),
        Normalized::DateTime(d) => format!("dt:{d}"),
        Normalized::Bool(b) => format!("b:{b}"),
        Normalized::Invalid(reason) => format!("invalid:{}", reason_tag(reason)),
    }
}

pub(crate) fn data_rows(view: &DatasetView) -> Vec<usize> {
    view.dataset
        .row_classes
        .iter()
        .enumerate()
        .filter_map(|(idx, class)| (*class == RowClass::Data).then_some(idx))
        .collect()
}

pub(crate) fn column_index(view: &DatasetView, id: &ColumnId) -> Option<usize> {
    view.dataset.columns.iter().position(|c| &c.id == id)
}

pub(crate) fn value_at(view: &DatasetView, col_idx: usize, row_idx: usize) -> Normalized {
    let Some(column) = view.dataset.columns.get(col_idx) else {
        return Normalized::Missing;
    };
    let Some(data) = view.dataset.cells.get(col_idx) else {
        return Normalized::Missing;
    };
    data.values
        .normalized_at(row_idx, column.norm.currency.as_ref())
}

pub(crate) fn row_of(view: &DatasetView, row_idx: usize) -> acc_model::RowId {
    view.dataset
        .row_classes
        .iter()
        .enumerate()
        .find_map(|(idx, _)| {
            (idx == row_idx).then_some(acc_model::RowId(u32::try_from(idx).unwrap_or(0)))
        })
        .unwrap_or(acc_model::RowId(0))
}

pub(crate) fn finding(
    meta: &RuleMeta,
    severity: Severity,
    cells: Vec<CellRef>,
    message_key: &str,
    params: BTreeMap<String, String>,
) -> Finding {
    let mut input = String::new();
    input.push_str(meta.id.0.as_ref());
    input.push_str(&meta.version.to_string());
    input.push_str(message_key);
    for cell in &cells {
        input.push_str(&cell.column.0.to_string());
        input.push_str(&cell.row.0.to_string());
    }
    for (key, value) in &params {
        input.push_str(key);
        input.push('=');
        input.push_str(value);
    }
    Finding {
        rule: meta.id.clone(),
        rule_version: meta.version,
        severity,
        class: meta.class,
        cells,
        message_key: message_key.into(),
        params,
        fingerprint: Sha256::digest(input.as_bytes()),
    }
}

fn columns_for(
    view: &DatasetView,
    cfg: &RuleConfig,
    predicate: impl Fn(&Column) -> bool + Copy,
) -> Vec<(usize, ColumnId)> {
    if !cfg.columns.is_empty() {
        cfg.columns
            .iter()
            .filter_map(|id| column_index(view, id).map(|idx| (idx, *id)))
            .collect()
    } else {
        view.dataset
            .columns
            .iter()
            .enumerate()
            .filter_map(|(idx, c)| predicate(c).then_some((idx, c.id)))
            .collect()
    }
}

fn text_value(value: &Normalized) -> Option<String> {
    match value {
        Normalized::Text(s) | Normalized::Code(s) => Some(s.to_string()),
        _ => None,
    }
}

fn decimal_value(value: &Normalized) -> Option<Decimal> {
    match value {
        Normalized::Decimal(n) => Some(*n),
        Normalized::Money { amount, .. } => Some(*amount),
        Normalized::Integer(n) => Some(Decimal::from(*n)),
        _ => None,
    }
}

impl Rule for BuiltinRule {
    fn meta(&self) -> &RuleMeta {
        &self.meta
    }

    fn validate_config(&self, cfg: &RuleConfig, _schema: &TableSpec) -> Result<(), RuleError> {
        if cfg.rule != self.meta.id {
            return Err(RuleError::new(
                "VAL-3001",
                "rule config targets another rule",
            ));
        }
        Ok(())
    }

    fn evaluate(
        &self,
        ctx: &RuleContext<'_>,
        cfg: &RuleConfig,
        out: &mut dyn FindingSink,
    ) -> Result<(), RuleError> {
        let view = ctx.view;
        let meta = &self.meta;
        let severity = cfg.severity.unwrap_or(meta.default_severity);
        let rows = data_rows(view);
        match self.kind {
            BuiltinKind::Required => {
                for (col_idx, col_id) in columns_for(view, cfg, |_| true) {
                    for &row_idx in &rows {
                        ctx.check_cancel(row_idx)?;
                        if value_at(view, col_idx, row_idx) == Normalized::Missing {
                            out.emit(finding(
                                meta,
                                severity,
                                vec![CellRef {
                                    column: col_id,
                                    row: row_of(view, row_idx),
                                }],
                                "q.required.missing",
                                BTreeMap::new(),
                            ));
                        }
                    }
                }
            }
            BuiltinKind::TypeCheck => {
                for (col_idx, col_id) in columns_for(view, cfg, |_| true) {
                    for &row_idx in &rows {
                        ctx.check_cancel(row_idx)?;
                        if let Normalized::Invalid(reason) = value_at(view, col_idx, row_idx) {
                            let mut params = BTreeMap::new();
                            params.insert("reason".into(), reason_tag(&reason).into());
                            out.emit(finding(
                                meta,
                                severity,
                                vec![CellRef {
                                    column: col_id,
                                    row: row_of(view, row_idx),
                                }],
                                "q.type.invalid",
                                params,
                            ));
                        }
                    }
                }
            }
            BuiltinKind::Date => {
                for (col_idx, col_id) in columns_for(view, cfg, |c| {
                    c.logical == acc_model::LogicalType::Date
                        || c.logical == acc_model::LogicalType::DateTime
                }) {
                    for &row_idx in &rows {
                        ctx.check_cancel(row_idx)?;
                        if let Normalized::Invalid(reason) = value_at(view, col_idx, row_idx) {
                            let mut params = BTreeMap::new();
                            params.insert("reason".into(), reason_tag(&reason).into());
                            out.emit(finding(
                                meta,
                                severity,
                                vec![CellRef {
                                    column: col_id,
                                    row: row_of(view, row_idx),
                                }],
                                "q.date.invalid",
                                params,
                            ));
                        }
                    }
                }
            }
            BuiltinKind::DupKey => {
                if cfg.columns.is_empty() {
                    return Ok(());
                }
                let key_cols: Vec<(usize, ColumnId)> = cfg
                    .columns
                    .iter()
                    .filter_map(|id| column_index(view, id).map(|idx| (idx, *id)))
                    .collect();
                let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
                for &row_idx in &rows {
                    ctx.check_cancel(row_idx)?;
                    let mut key = String::new();
                    for (col_idx, _) in &key_cols {
                        key.push_str(&normalized_key(&value_at(view, *col_idx, row_idx)));
                        key.push('\u{1f}');
                    }
                    if !key.is_empty() {
                        groups.entry(key).or_default().push(row_idx);
                    }
                }
                for (_, group) in groups {
                    if group.len() > 1 {
                        let mut cells = Vec::new();
                        for row_idx in &group {
                            for (_, col_id) in &key_cols {
                                cells.push(CellRef {
                                    column: *col_id,
                                    row: row_of(view, *row_idx),
                                });
                            }
                        }
                        let mut params = BTreeMap::new();
                        params.insert("count".into(), group.len().to_string());
                        out.emit(finding(meta, severity, cells, "q.dup-key", params));
                    }
                }
            }
            BuiltinKind::TaxIdShape => {
                if cfg.columns.is_empty() {
                    return Ok(());
                }
                for (col_idx, col_id) in columns_for(view, cfg, |_| true) {
                    for &row_idx in &rows {
                        ctx.check_cancel(row_idx)?;
                        let Some(text) = text_value(&value_at(view, col_idx, row_idx)) else {
                            continue;
                        };
                        let text = text.trim();
                        let valid = (text.len() == 10 && text.chars().all(|c| c.is_ascii_digit()))
                            || (text.len() == 14
                                && text.chars().take(10).all(|c| c.is_ascii_digit())
                                && text.get(10..11) == Some("-")
                                && text.chars().skip(11).all(|c| c.is_ascii_digit()));
                        if !valid {
                            out.emit(finding(
                                meta,
                                severity,
                                vec![CellRef {
                                    column: col_id,
                                    row: row_of(view, row_idx),
                                }],
                                "q.taxid.shape",
                                BTreeMap::new(),
                            ));
                        }
                    }
                }
            }
            BuiltinKind::DupRow => {
                let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
                for &row_idx in &rows {
                    ctx.check_cancel(row_idx)?;
                    let mut key = String::new();
                    for col_idx in 0..view.dataset.columns.len() {
                        key.push_str(&normalized_key(&value_at(view, col_idx, row_idx)));
                        key.push('|');
                    }
                    groups.entry(key).or_default().push(row_idx);
                }
                for (_, group) in groups {
                    if group.len() > 1 {
                        let first_col = view.dataset.columns.first().map(|c| c.id);
                        if let Some(col) = first_col {
                            let cells = group
                                .iter()
                                .map(|row_idx| CellRef {
                                    column: col,
                                    row: row_of(view, *row_idx),
                                })
                                .collect();
                            out.emit(finding(meta, severity, cells, "q.dup-row", BTreeMap::new()));
                        }
                    }
                }
            }
            BuiltinKind::Space => {
                for (col_idx, col_id) in columns_for(view, cfg, |c| {
                    c.logical == acc_model::LogicalType::Text
                        || c.logical == acc_model::LogicalType::Code
                }) {
                    for &row_idx in &rows {
                        ctx.check_cancel(row_idx)?;
                        let Some(text) = text_value(&value_at(view, col_idx, row_idx)) else {
                            continue;
                        };
                        if text.trim() != text || text.contains("  ") || text.contains('\u{a0}') {
                            out.emit(finding(
                                meta,
                                severity,
                                vec![CellRef {
                                    column: col_id,
                                    row: row_of(view, row_idx),
                                }],
                                "q.space",
                                BTreeMap::new(),
                            ));
                        }
                    }
                }
            }
            BuiltinKind::CodeZero => {
                for (col_idx, col_id) in
                    columns_for(view, cfg, |c| c.logical == acc_model::LogicalType::Code)
                {
                    let mut groups: BTreeMap<String, Vec<(usize, String)>> = BTreeMap::new();
                    for &row_idx in &rows {
                        ctx.check_cancel(row_idx)?;
                        let Some(text) = text_value(&value_at(view, col_idx, row_idx)) else {
                            continue;
                        };
                        let normalized = text.trim_start_matches('0');
                        let key = if normalized.is_empty() {
                            "0".to_string()
                        } else {
                            normalized.to_string()
                        };
                        groups.entry(key).or_default().push((row_idx, text));
                    }
                    for (_, group) in groups {
                        let mut distinct: BTreeSet<&str> = BTreeSet::new();
                        for (_, text) in &group {
                            distinct.insert(text.as_str());
                        }
                        if distinct.len() >= 2 {
                            let cells: Vec<CellRef> = group
                                .iter()
                                .map(|(row_idx, _)| CellRef {
                                    column: col_id,
                                    row: row_of(view, *row_idx),
                                })
                                .collect();
                            out.emit(finding(
                                meta,
                                severity,
                                cells,
                                "q.code-zero",
                                BTreeMap::new(),
                            ));
                        }
                    }
                }
            }
            BuiltinKind::ZeroLostRisk => {
                for (col_idx, col_id) in
                    columns_for(view, cfg, |c| c.logical == acc_model::LogicalType::Code)
                {
                    if let Some(data) = view.dataset.cells.get(col_idx) {
                        for (row_idx, metadata) in &data.sparse {
                            let is_numeric_without_format =
                                matches!(metadata.raw, Some(acc_model::RawValue::Number(_)))
                                    && metadata.number_format.is_none();
                            if is_numeric_without_format {
                                out.emit(finding(
                                    meta,
                                    severity,
                                    vec![CellRef {
                                        column: col_id,
                                        row: row_of(view, usize::try_from(*row_idx).unwrap_or(0)),
                                    }],
                                    "q.zero-lost-risk",
                                    BTreeMap::new(),
                                ));
                            }
                        }
                    }
                }
            }
            BuiltinKind::NameVariant => {
                if cfg.columns.len() >= 2
                    && let (Some(code_idx), Some(name_idx)) = (
                        cfg.columns.first().and_then(|id| column_index(view, id)),
                        cfg.columns.get(1).and_then(|id| column_index(view, id)),
                    )
                {
                    let mut groups: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
                    for &row_idx in &rows {
                        ctx.check_cancel(row_idx)?;
                        if let (Some(code), Some(name)) = (
                            text_value(&value_at(view, code_idx, row_idx)),
                            text_value(&value_at(view, name_idx, row_idx)),
                        ) {
                            groups.entry(code).or_default().insert(name);
                        }
                    }
                    for (_, names) in groups {
                        if names.len() > 1 {
                            let mut params = BTreeMap::new();
                            params.insert("names".into(), names.len().to_string());
                            out.emit(finding(
                                meta,
                                severity,
                                Vec::new(),
                                "q.name-variant",
                                params,
                            ));
                        }
                    }
                }
            }
            BuiltinKind::FormulaNoCache => {
                for (col_idx, col_id) in view
                    .dataset
                    .columns
                    .iter()
                    .enumerate()
                    .map(|(i, c)| (i, c.id))
                {
                    if let Some(data) = view.dataset.cells.get(col_idx) {
                        for (row_idx, metadata) in &data.sparse {
                            if let Some(formula) = &metadata.formula
                                && formula.cached == acc_model::CachedState::Absent
                            {
                                out.emit(finding(
                                    meta,
                                    severity,
                                    vec![CellRef {
                                        column: col_id,
                                        row: row_of(view, usize::try_from(*row_idx).unwrap_or(0)),
                                    }],
                                    "q.formula.nocache",
                                    BTreeMap::new(),
                                ));
                            }
                        }
                    }
                }
            }
            BuiltinKind::Precision => {
                for (col_idx, col_id) in columns_for(view, cfg, |_| true) {
                    for &row_idx in &rows {
                        ctx.check_cancel(row_idx)?;
                        if value_at(view, col_idx, row_idx)
                            == Normalized::Invalid(InvalidReason::PrecisionLost)
                        {
                            out.emit(finding(
                                meta,
                                severity,
                                vec![CellRef {
                                    column: col_id,
                                    row: row_of(view, row_idx),
                                }],
                                "q.precision",
                                BTreeMap::new(),
                            ));
                        }
                    }
                }
            }
            BuiltinKind::TotalMismatch => {
                if let Some(col_id) = cfg.columns.first()
                    && let Some(col_idx) = column_index(view, col_id)
                {
                    let mut data_sum = Decimal::ZERO;
                    let mut have_data = false;
                    for &row_idx in &rows {
                        ctx.check_cancel(row_idx)?;
                        if let Some(value) = decimal_value(&value_at(view, col_idx, row_idx))
                            && let Some(next) = data_sum.checked_add(value)
                        {
                            data_sum = next;
                            have_data = true;
                        }
                    }
                    let total_rows: Vec<usize> = view
                        .dataset
                        .row_classes
                        .iter()
                        .enumerate()
                        .filter_map(|(idx, class)| (*class == RowClass::TotalRow).then_some(idx))
                        .collect();
                    for row_idx in total_rows {
                        if let Some(total) = decimal_value(&value_at(view, col_idx, row_idx))
                            && have_data
                            && total != data_sum
                        {
                            let mut params = BTreeMap::new();
                            params.insert("total".into(), total.to_string());
                            params.insert("sum".into(), data_sum.to_string());
                            out.emit(finding(
                                meta,
                                severity,
                                vec![CellRef {
                                    column: *col_id,
                                    row: row_of(view, row_idx),
                                }],
                                "q.total-mismatch",
                                params,
                            ));
                        }
                    }
                }
            }
            BuiltinKind::OutlierMad => {
                if let Some(col_id) = cfg.columns.first()
                    && let Some(col_idx) = column_index(view, col_id)
                {
                    let mut values: Vec<(usize, Decimal)> = Vec::new();
                    for &row_idx in &rows {
                        ctx.check_cancel(row_idx)?;
                        if let Some(value) = decimal_value(&value_at(view, col_idx, row_idx)) {
                            values.push((row_idx, value));
                        }
                    }
                    if values.len() >= 30 {
                        let mut sorted: Vec<Decimal> = values.iter().map(|(_, v)| *v).collect();
                        sorted.sort();
                        let median = sorted.get(sorted.len() / 2).copied().unwrap_or_default();
                        let mut deviations: Vec<Decimal> = values
                            .iter()
                            .filter_map(|(_, v)| v.checked_sub(median).map(|d| d.abs()))
                            .collect();
                        deviations.sort();
                        let mad = deviations
                            .get(deviations.len() / 2)
                            .copied()
                            .unwrap_or_default();
                        if mad != Decimal::ZERO {
                            let threshold = mad.checked_mul(Decimal::from(3)).unwrap_or(mad);
                            for (row_idx, value) in values {
                                if let Some(diff) = value.checked_sub(median).map(|d| d.abs())
                                    && diff > threshold
                                {
                                    out.emit(finding(
                                        meta,
                                        severity,
                                        vec![CellRef {
                                            column: *col_id,
                                            row: row_of(view, row_idx),
                                        }],
                                        "q.outlier.mad",
                                        BTreeMap::new(),
                                    ));
                                }
                            }
                        }
                    }
                }
            }
            BuiltinKind::SchemaDiff => {}
        }
        Ok(())
    }

    fn skip_reason(&self, _ctx: &RuleContext<'_>, _cfg: &RuleConfig) -> Option<String> {
        (self.kind == BuiltinKind::SchemaDiff)
            .then(|| "schema-diff needs a compared table".to_string())
    }
}

struct Collector {
    findings: Vec<Finding>,
}

impl FindingSink for Collector {
    fn emit(&mut self, finding: Finding) {
        self.findings.push(finding);
    }
}

fn spec_from_view(view: &DatasetView) -> TableSpec {
    TableSpec {
        dataset: view.dataset.id,
        sheet: view.dataset.sheet,
        region: view.dataset.region,
        header_row: 0,
        data_start_row: 0,
        total_rows: Vec::new(),
        date_1904: false,
        columns: view
            .dataset
            .columns
            .iter()
            .map(|c| ColumnSpec {
                source_col: c.source_col,
                header: c.header.clone(),
                logical: c.logical,
                norm: NormSpec::default(),
            })
            .collect(),
    }
}

fn ordered_rules(rule_set: &RuleSet) -> Result<Vec<&dyn Rule>, RuleError> {
    let mut by_id: BTreeMap<String, &dyn Rule> = BTreeMap::new();
    for rule in &rule_set.rules {
        let id = rule.meta().id.0.to_string();
        if by_id.insert(id.clone(), rule.as_ref()).is_some() {
            return Err(RuleError::new("VAL-3003", "duplicate rule id"));
        }
    }
    let mut ordered: Vec<&dyn Rule> = Vec::new();
    let mut remaining: Vec<&dyn Rule> = rule_set.rules.iter().map(Box::as_ref).collect();
    while !remaining.is_empty() {
        let mut ready: Vec<&dyn Rule> = Vec::new();
        for rule in &remaining {
            let deps = &rule.meta().depends_on;
            if deps.iter().all(|dep| {
                by_id.contains_key(dep.0.as_ref()) && ordered.iter().any(|r| r.meta().id == *dep)
            }) {
                ready.push(*rule);
            }
        }
        if ready.is_empty() {
            return Err(RuleError::new(
                "VAL-3004",
                "depends_on cycle or missing rule",
            ));
        }
        ready.sort_by_key(|rule| (rule.meta().priority, rule.meta().id.0.clone()));
        for rule in ready {
            ordered.push(rule);
            remaining.retain(|r| r.meta().id != rule.meta().id);
        }
    }
    Ok(ordered)
}

pub fn inspect(
    view: &DatasetView,
    rule_set: &RuleSet,
    cancel: &CancelToken,
) -> Result<QualityReport, RuleError> {
    let profiles = profile(view);
    let ctx = RuleContext {
        view,
        profiles: &profiles,
        cancel,
    };
    let schema = spec_from_view(view);
    let ordered = ordered_rules(rule_set)?;
    let mut findings = Vec::new();
    let mut rule_reports = Vec::new();
    let mut incomplete = false;
    for rule in ordered {
        if cancel.is_cancelled() {
            return Err(RuleError::new("RES-6001", "cancelled"));
        }
        let meta = rule.meta();
        let cfg = rule_set
            .configs
            .get(&meta.id)
            .cloned()
            .unwrap_or(RuleConfig {
                rule: meta.id.clone(),
                severity: None,
                columns: Vec::new(),
                params: BTreeMap::new(),
            });
        if let Some(reason) = rule.skip_reason(&ctx, &cfg) {
            rule_reports.push(RuleReport {
                rule: meta.id.clone(),
                version: meta.version,
                status: RuleStatus::Skipped(reason),
                findings: 0,
            });
            continue;
        }
        let mut collector = Collector {
            findings: Vec::new(),
        };
        let status = if let Err(err) = rule.validate_config(&cfg, &schema) {
            incomplete = true;
            RuleStatus::Errored(err.message)
        } else if let Err(err) = rule.evaluate(&ctx, &cfg, &mut collector) {
            if err.code == "RES-6001" {
                return Err(err);
            }
            incomplete = true;
            RuleStatus::Errored(err.message)
        } else {
            RuleStatus::Ran
        };
        let count = u64::try_from(collector.findings.len()).unwrap_or(u64::MAX);
        findings.extend(collector.findings);
        rule_reports.push(RuleReport {
            rule: meta.id.clone(),
            version: meta.version,
            status,
            findings: count,
        });
    }
    Ok(QualityReport {
        findings,
        rules: rule_reports,
        incomplete,
    })
}
