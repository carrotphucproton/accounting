use crate::rules::FindingSink;
use crate::rules::{
    Rule, RuleContext, RuleError, data_rows, finding, normalized_key, row_of, value_at,
};
use acc_model::{
    ColumnId, DatasetView, Normalized, RuleClass, RuleConfig, RuleId, RuleMeta, Severity, TableSpec,
};
use chrono::NaiveDate;
use regex::Regex;
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::str::FromStr;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RuleDoc {
    rules: Vec<RuleDef>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RuleDef {
    id: String,
    version: u32,
    severity: Severity,
    #[serde(default)]
    priority: Option<u16>,
    #[serde(default)]
    depends_on: Vec<String>,
    when: Option<ConditionDef>,
    assert: ConditionDef,
}

#[derive(Deserialize)]
struct RawConditionDef {
    column: String,
    op: String,
    #[serde(default)]
    value: Option<Value>,
    #[serde(default)]
    values: Option<Vec<Value>>,
    #[serde(default)]
    cmp: Option<String>,
    #[serde(default)]
    min: Option<usize>,
    #[serde(default)]
    max: Option<usize>,
    #[serde(default)]
    pattern: Option<String>,
    #[serde(default)]
    from: Option<String>,
    #[serde(default)]
    to: Option<String>,
    #[serde(default)]
    columns: Option<Vec<String>>,
}

#[derive(Clone)]
struct ConditionDef {
    column: String,
    op: String,
    value: Option<Value>,
    values: Option<Vec<Value>>,
    cmp: Option<String>,
    min: Option<usize>,
    max: Option<usize>,
    pattern: Option<String>,
    from: Option<String>,
    to: Option<String>,
    columns: Option<Vec<String>>,
}

impl<'de> Deserialize<'de> for ConditionDef {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        let Value::Object(map) = &value else {
            return Err(serde::de::Error::custom("condition must be an object"));
        };
        let op = map
            .get("op")
            .and_then(Value::as_str)
            .ok_or_else(|| serde::de::Error::custom("condition missing op"))?;
        let allowed: &[&str] = match op {
            "required" | "unique" => &["column", "op"],
            "equals" => &["column", "op", "value"],
            "compare" => &["column", "op", "value", "cmp"],
            "in_set" => &["column", "op", "values"],
            "length" => &["column", "op", "min", "max"],
            "regex" => &["column", "op", "pattern"],
            "date_between" => &["column", "op", "from", "to"],
            "sum_equals" => &["column", "op", "value", "columns"],
            _ => &["column", "op"],
        };
        for key in map.keys() {
            if !allowed.contains(&key.as_str()) {
                return Err(serde::de::Error::custom(format!(
                    "field {key} is not allowed for operator {op}"
                )));
            }
        }
        let raw: RawConditionDef =
            serde_json::from_value(value).map_err(serde::de::Error::custom)?;
        Ok(ConditionDef {
            column: raw.column,
            op: raw.op,
            value: raw.value,
            values: raw.values,
            cmp: raw.cmp,
            min: raw.min,
            max: raw.max,
            pattern: raw.pattern,
            from: raw.from,
            to: raw.to,
            columns: raw.columns,
        })
    }
}

#[derive(Clone)]
enum Cond {
    Required,
    Unique,
    Equals(Value),
    Compare(String, Value),
    InSet(Vec<Value>),
    Length {
        min: Option<usize>,
        max: Option<usize>,
    },
    Regex(Regex),
    DateBetween {
        from: NaiveDate,
        to: NaiveDate,
    },
    SumEquals {
        columns: Vec<String>,
        expected: Decimal,
    },
}

#[derive(Clone)]
struct Condition {
    column: String,
    cond: Cond,
}

pub struct UserRule {
    meta: RuleMeta,
    when: Option<Condition>,
    assert: Condition,
}

fn parse_error(code: &'static str, message: impl Into<String>) -> RuleError {
    RuleError::new(code, message)
}

fn compile_condition(def: &ConditionDef, allow_unique: bool) -> Result<Condition, RuleError> {
    let op = def.op.as_str();
    if def.column.trim().is_empty() {
        return Err(parse_error("VAL-3002", "condition column is empty"));
    }
    let value = || {
        def.value
            .clone()
            .ok_or_else(|| parse_error("VAL-3002", "missing value"))
    };
    let cond = match op {
        "required" => Cond::Required,
        "unique" => {
            if !allow_unique {
                return Err(parse_error("VAL-3002", "unique is not allowed in when"));
            }
            Cond::Unique
        }
        "equals" => Cond::Equals(value()?),
        "compare" => {
            let cmp = def
                .cmp
                .clone()
                .ok_or_else(|| parse_error("VAL-3002", "missing compare operator"))?;
            if !matches!(cmp.as_str(), "lt" | "lte" | "gt" | "gte" | "eq" | "ne") {
                return Err(parse_error("VAL-3002", "unknown compare operator"));
            }
            Cond::Compare(cmp, value()?)
        }
        "in_set" => Cond::InSet(
            def.values
                .clone()
                .ok_or_else(|| parse_error("VAL-3002", "missing values"))?,
        ),
        "length" => {
            if def.min.is_none() && def.max.is_none() {
                return Err(parse_error("VAL-3002", "length needs min or max"));
            }
            if let (Some(min), Some(max)) = (def.min, def.max)
                && min > max
            {
                return Err(parse_error("VAL-3002", "length min > max"));
            }
            Cond::Length {
                min: def.min,
                max: def.max,
            }
        }
        "regex" => {
            let pattern = def
                .pattern
                .clone()
                .ok_or_else(|| parse_error("VAL-3002", "missing regex pattern"))?;
            if pattern.len() > 512 {
                return Err(parse_error("VAL-3002", "regex pattern too long"));
            }
            let re = Regex::new(&pattern)
                .map_err(|_| parse_error("VAL-3002", "invalid regex pattern"))?;
            Cond::Regex(re)
        }
        "date_between" => {
            let from = NaiveDate::parse_from_str(
                def.from
                    .as_deref()
                    .ok_or_else(|| parse_error("VAL-3002", "missing from date"))?,
                "%Y-%m-%d",
            )
            .map_err(|_| parse_error("VAL-3002", "invalid from date"))?;
            let to = NaiveDate::parse_from_str(
                def.to
                    .as_deref()
                    .ok_or_else(|| parse_error("VAL-3002", "missing to date"))?,
                "%Y-%m-%d",
            )
            .map_err(|_| parse_error("VAL-3002", "invalid to date"))?;
            if from > to {
                return Err(parse_error("VAL-3002", "from date after to date"));
            }
            Cond::DateBetween { from, to }
        }
        "sum_equals" => {
            let expected = match value()? {
                Value::String(s) => Decimal::from_str(&s)
                    .map_err(|_| parse_error("VAL-3002", "invalid decimal value"))?,
                Value::Number(n) => Decimal::from_str(&n.to_string())
                    .map_err(|_| parse_error("VAL-3002", "invalid decimal value"))?,
                _ => return Err(parse_error("VAL-3002", "sum_equals value must be numeric")),
            };
            let columns = def
                .columns
                .clone()
                .unwrap_or_else(|| vec![def.column.clone()]);
            if columns.is_empty() || columns.iter().any(|c| c.trim().is_empty()) {
                return Err(parse_error("VAL-3002", "sum_equals columns empty"));
            }
            Cond::SumEquals { columns, expected }
        }
        other => {
            return Err(parse_error("VAL-3002", format!("unknown operator {other}")));
        }
    };
    Ok(Condition {
        column: def.column.clone(),
        cond,
    })
}

fn json_eq(value: &Normalized, expected: &Value) -> bool {
    match (value, expected) {
        (Normalized::Text(s), Value::String(e)) | (Normalized::Code(s), Value::String(e)) => {
            s.as_ref() == e.as_str()
        }
        (Normalized::Integer(n), Value::Number(e)) => e.as_i64() == Some(*n),
        (Normalized::Decimal(d), Value::Number(e)) => {
            Decimal::from_str(&e.to_string()).is_ok_and(|v| v == *d)
        }
        (Normalized::Bool(b), Value::Bool(e)) => b == e,
        _ => false,
    }
}

fn as_decimal(value: &Normalized) -> Option<Decimal> {
    match value {
        Normalized::Integer(n) => Some(Decimal::from(*n)),
        Normalized::Decimal(n) => Some(*n),
        Normalized::Money { amount, .. } => Some(*amount),
        _ => None,
    }
}

fn as_text(value: &Normalized) -> Option<&str> {
    match value {
        Normalized::Text(s) | Normalized::Code(s) => Some(s),
        _ => None,
    }
}

fn compare_value(left: &Normalized, right: &Value, cmp: &str) -> bool {
    let ordering = if let (Some(l), Some(r)) = (
        as_decimal(left),
        match right {
            Value::Number(n) => Decimal::from_str(&n.to_string()).ok(),
            Value::String(s) => Decimal::from_str(s).ok(),
            _ => None,
        },
    ) {
        Some(l.cmp(&r))
    } else if let (Some(l), Some(r)) = (
        as_text(left),
        match right {
            Value::String(s) => Some(s.as_str()),
            _ => None,
        },
    ) {
        Some(l.cmp(r))
    } else if let (Some(l), Value::String(r)) = (
        match left {
            Normalized::Date(d) => Some(*d),
            _ => None,
        },
        right,
    ) {
        NaiveDate::parse_from_str(r, "%Y-%m-%d")
            .ok()
            .map(|r| l.cmp(&r))
    } else {
        None
    };
    matches!(
        (ordering, cmp),
        (Some(std::cmp::Ordering::Less), "lt" | "lte")
            | (Some(std::cmp::Ordering::Equal), "lte" | "gte" | "eq")
            | (Some(std::cmp::Ordering::Greater), "gt" | "gte")
            | (
                Some(std::cmp::Ordering::Less | std::cmp::Ordering::Greater),
                "ne"
            )
    )
}

fn eval_condition(view: &DatasetView, row_idx: usize, condition: &Condition) -> bool {
    let Some(col_idx) = column_header_index(view, &condition.column) else {
        return false;
    };
    let value = value_at(view, col_idx, row_idx);
    match &condition.cond {
        Cond::Required => value != Normalized::Missing,
        Cond::Unique => true,
        Cond::Equals(expected) => json_eq(&value, expected),
        Cond::Compare(cmp, expected) => compare_value(&value, expected, cmp),
        Cond::InSet(values) => values.iter().any(|v| json_eq(&value, v)),
        Cond::Length { min, max } => {
            let Some(text) = as_text(&value) else {
                return false;
            };
            let len = text.chars().count();
            min.is_none_or(|m| len >= m) && max.is_none_or(|m| len <= m)
        }
        Cond::Regex(re) => as_text(&value).is_some_and(|text| re.is_match(text)),
        Cond::DateBetween { from, to } => match value {
            Normalized::Date(d) => d >= *from && d <= *to,
            Normalized::DateTime(d) => {
                let d = d.date();
                d >= *from && d <= *to
            }
            _ => false,
        },
        Cond::SumEquals { columns, expected } => {
            let mut sum = Decimal::ZERO;
            for name in columns {
                let Some(idx) = column_header_index(view, name) else {
                    return false;
                };
                let Some(number) = as_decimal(&value_at(view, idx, row_idx)) else {
                    return false;
                };
                sum += number;
            }
            sum == *expected
        }
    }
}

fn column_header_index(view: &DatasetView, header: &str) -> Option<usize> {
    view.dataset
        .columns
        .iter()
        .position(|c| c.header.as_ref() == header)
}

fn schema_has_column(schema: &TableSpec, header: &str) -> bool {
    schema.columns.iter().any(|c| c.header.as_ref() == header)
}

impl UserRule {
    fn columns(&self) -> Vec<&str> {
        let mut out = Vec::new();
        if let Some(when) = &self.when {
            out.push(when.column.as_str());
        }
        out.push(self.assert.column.as_str());
        if let Cond::SumEquals { columns, .. } = &self.assert.cond {
            if !columns.iter().any(|c| c == &self.assert.column) {
                out.extend(columns.iter().map(String::as_str));
            } else {
                out.extend(
                    columns
                        .iter()
                        .filter(|c| c.as_str() != self.assert.column)
                        .map(String::as_str),
                );
            }
        }
        out
    }
}

impl Rule for UserRule {
    fn meta(&self) -> &RuleMeta {
        &self.meta
    }

    fn validate_config(&self, cfg: &RuleConfig, schema: &TableSpec) -> Result<(), RuleError> {
        if cfg.rule != self.meta.id {
            return Err(RuleError::new(
                "VAL-3001",
                "rule config targets another rule",
            ));
        }
        for column in self.columns() {
            if !schema_has_column(schema, column) {
                return Err(parse_error("VAL-3002", format!("unknown column {column}")));
            }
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
        if matches!(self.assert.cond, Cond::Unique) {
            let Some(col_idx) = column_header_index(view, &self.assert.column) else {
                return Ok(());
            };
            let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
            for &row_idx in &rows {
                ctx.check_cancel(row_idx)?;
                if self
                    .when
                    .as_ref()
                    .is_some_and(|when| !eval_condition(view, row_idx, when))
                {
                    continue;
                }
                let value = value_at(view, col_idx, row_idx);
                if value == Normalized::Missing {
                    continue;
                }
                let key = normalized_key(&value);
                groups.entry(key).or_default().push(row_idx);
            }
            for (_, group) in groups {
                if group.len() > 1 {
                    let cells = group
                        .iter()
                        .map(|row_idx| acc_model::CellRef {
                            column: view
                                .dataset
                                .columns
                                .get(col_idx)
                                .map(|c| c.id)
                                .unwrap_or_else(|| ColumnId::from_u128(0)),
                            row: row_of(view, *row_idx),
                        })
                        .collect();
                    let mut params = BTreeMap::new();
                    params.insert("count".into(), group.len().to_string());
                    out.emit(finding(meta, severity, cells, "u.unique", params));
                }
            }
            return Ok(());
        }
        let Some(col_idx) = column_header_index(view, &self.assert.column) else {
            return Ok(());
        };
        let col_id = view
            .dataset
            .columns
            .get(col_idx)
            .map(|c| c.id)
            .unwrap_or_else(|| ColumnId::from_u128(0));
        for &row_idx in &rows {
            ctx.check_cancel(row_idx)?;
            if self
                .when
                .as_ref()
                .is_some_and(|when| !eval_condition(view, row_idx, when))
            {
                continue;
            }
            if !eval_condition(view, row_idx, &self.assert) {
                let mut params = BTreeMap::new();
                params.insert("column".into(), self.assert.column.clone());
                out.emit(finding(
                    meta,
                    severity,
                    vec![acc_model::CellRef {
                        column: col_id,
                        row: row_of(view, row_idx),
                    }],
                    "u.assert",
                    params,
                ));
            }
        }
        Ok(())
    }
}

pub fn parse_user_rules(json: &str) -> Result<Vec<Box<dyn Rule>>, RuleError> {
    let doc: RuleDoc = serde_json::from_str(json)
        .map_err(|_| parse_error("VAL-3002", "invalid user rule JSON"))?;
    let mut rules: Vec<Box<dyn Rule>> = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for def in doc.rules {
        if def.id.trim().is_empty() || !def.id.starts_with("U-") {
            return Err(parse_error("VAL-3002", "user rule id must start with U-"));
        }
        if def.version == 0 {
            return Err(parse_error("VAL-3002", "user rule version must be >= 1"));
        }
        if !seen.insert(def.id.clone()) {
            return Err(parse_error("VAL-3003", "duplicate user rule id"));
        }
        let rules_id = RuleId(def.id.into());
        if def.depends_on.iter().any(|d| d.trim().is_empty()) {
            return Err(parse_error("VAL-3002", "empty dependency"));
        }
        let when = def
            .when
            .as_ref()
            .map(|c| compile_condition(c, false))
            .transpose()?;
        let assert = compile_condition(&def.assert, true)?;
        let class = if matches!(def.severity, Severity::Error | Severity::Fatal) {
            RuleClass::HardValidation
        } else {
            RuleClass::SoftValidation
        };
        let meta = RuleMeta {
            id: rules_id,
            version: def.version,
            class,
            default_severity: def.severity,
            depends_on: def
                .depends_on
                .into_iter()
                .map(|d| RuleId(d.into()))
                .collect(),
            priority: def.priority.unwrap_or(200),
        };
        rules.push(Box::new(UserRule { meta, when, assert }));
    }
    Ok(rules)
}

pub fn parse_rule_set(json: &str) -> Result<crate::RuleSet, RuleError> {
    Ok(crate::RuleSet::new(parse_user_rules(json)?))
}
