//! Normalized values, traces and column metadata.

use chrono::{NaiveDate, NaiveDateTime};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CurrencyCode(pub Box<str>);

impl CurrencyCode {
    #[must_use]
    pub fn new(code: &str) -> Self {
        Self(code.into())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ProfileId(pub Box<str>);

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct StepId(pub Box<str>);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InvalidReason {
    MissingValue,
    NotParseable,
    OutOfRange,
    AmbiguousDate,
    AmbiguousSeparator,
    Series60,
    NoCachedValue,
    FormulaError,
    PrecisionLost,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Normalized {
    Missing,
    Text(Box<str>),
    Code(Box<str>),
    Integer(i64),
    Decimal(Decimal),
    Money {
        amount: Decimal,
        currency: Option<CurrencyCode>,
    },
    Date(NaiveDate),
    DateTime(NaiveDateTime),
    Bool(bool),
    Invalid(InvalidReason),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trace {
    pub profile: ProfileId,
    pub profile_version: u32,
    pub steps: Vec<StepId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NormSpec {
    pub profile: ProfileId,
    pub profile_version: u32,
    pub date_pattern: Option<Box<str>>,
    pub decimal_separator: Option<char>,
    pub grouping_separator: Option<char>,
    pub strip_leading_zeros: bool,
    pub currency: Option<CurrencyCode>,
}

impl Default for NormSpec {
    fn default() -> Self {
        Self {
            profile: ProfileId("strict".into()),
            profile_version: 1,
            date_pattern: None,
            decimal_separator: None,
            grouping_separator: None,
            strip_leading_zeros: false,
            currency: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogicalType {
    Text,
    Code,
    Integer,
    Decimal,
    Money,
    Date,
    DateTime,
    Bool,
}
