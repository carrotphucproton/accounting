//! Table confirmation, header proposals, dataset views and paging types.

use crate::{
    Column, ColumnData, ColumnValues, CurrencyCode, Dataset, DatasetId, InvalidReason, LogicalType,
    NormSpec, Normalized, Region, Revision, RowClass, RowId, SheetId,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ColumnSpec {
    pub source_col: u16,
    pub header: Box<str>,
    pub logical: LogicalType,
    pub norm: NormSpec,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableSpec {
    pub dataset: DatasetId,
    pub sheet: SheetId,
    pub region: Region,
    pub header_row: u32,
    pub data_start_row: u32,
    pub total_rows: Vec<u32>,
    pub date_1904: bool,
    pub columns: Vec<ColumnSpec>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProposedColumn {
    pub source_col: u16,
    pub header: Box<str>,
    pub logical: LogicalType,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableProposal {
    pub region: Option<Region>,
    pub header_row: Option<u32>,
    pub columns: Vec<ProposedColumn>,
    pub total_rows: Vec<u32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RowAccounting {
    pub used_range_rows: u32,
    pub title: u32,
    pub header: u32,
    pub data: u32,
    pub blank: u32,
    pub total_row: u32,
}

impl RowAccounting {
    #[must_use]
    pub fn sum(&self) -> u64 {
        u64::from(self.title)
            + u64::from(self.header)
            + u64::from(self.data)
            + u64::from(self.blank)
            + u64::from(self.total_row)
    }

    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.sum() == u64::from(self.used_range_rows)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DatasetView {
    pub dataset: Dataset,
    pub revision: Revision,
    pub head_revision: Revision,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DatasetRow {
    pub row_id: RowId,
    pub source_row: u32,
    pub class: RowClass,
    pub values: Vec<Normalized>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageReq {
    pub offset: u32,
    pub limit: u32,
}

impl PageReq {
    #[must_use]
    pub const fn new(offset: u32, limit: u32) -> Self {
        Self { offset, limit }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub total: u64,
    pub offset: u32,
    pub limit: u32,
}

impl ColumnValues {
    #[must_use]
    pub fn slice(&self, start: usize, end: usize) -> Self {
        match self {
            Self::Text(v) => Self::Text(v.get(start..end).unwrap_or(&[]).to_vec()),
            Self::Code(v) => Self::Code(v.get(start..end).unwrap_or(&[]).to_vec()),
            Self::Integer(v) => Self::Integer(v.get(start..end).unwrap_or(&[]).to_vec()),
            Self::Decimal(v) => Self::Decimal(v.get(start..end).unwrap_or(&[]).to_vec()),
            Self::Money(v) => Self::Money(v.get(start..end).unwrap_or(&[]).to_vec()),
            Self::Date(v) => Self::Date(v.get(start..end).unwrap_or(&[]).to_vec()),
            Self::DateTime(v) => Self::DateTime(v.get(start..end).unwrap_or(&[]).to_vec()),
            Self::Bool(v) => Self::Bool(v.get(start..end).unwrap_or(&[]).to_vec()),
        }
    }

    /// Append a same-kind chunk in place.
    pub fn append(&mut self, mut other: Self) -> Result<(), crate::ModelError> {
        match (self, &mut other) {
            (Self::Text(a), Self::Text(b)) => a.append(b),
            (Self::Code(a), Self::Code(b)) => a.append(b),
            (Self::Integer(a), Self::Integer(b)) => a.append(b),
            (Self::Decimal(a), Self::Decimal(b)) => a.append(b),
            (Self::Money(a), Self::Money(b)) => a.append(b),
            (Self::Date(a), Self::Date(b)) => a.append(b),
            (Self::DateTime(a), Self::DateTime(b)) => a.append(b),
            (Self::Bool(a), Self::Bool(b)) => a.append(b),
            _ => return Err(crate::ModelError::InvalidDataset),
        }
        Ok(())
    }

    #[must_use]
    pub fn normalized_at(&self, index: usize, currency: Option<&CurrencyCode>) -> Normalized {
        match self {
            Self::Text(v) => match v.get(index).and_then(Option::as_ref) {
                Some(s) => Normalized::Text(s.clone()),
                None => Normalized::Missing,
            },
            Self::Code(v) => match v.get(index).and_then(Option::as_ref) {
                Some(s) => Normalized::Code(s.clone()),
                None => Normalized::Missing,
            },
            Self::Integer(v) => match v.get(index).and_then(Option::as_ref) {
                Some(n) => Normalized::Integer(*n),
                None => Normalized::Missing,
            },
            Self::Decimal(v) => match v.get(index).and_then(Option::as_ref) {
                Some(n) => Normalized::Decimal(*n),
                None => Normalized::Missing,
            },
            Self::Money(v) => match v.get(index).and_then(Option::as_ref) {
                Some(n) => Normalized::Money {
                    amount: *n,
                    currency: currency.cloned(),
                },
                None => Normalized::Missing,
            },
            Self::Date(v) => match v.get(index).and_then(Option::as_ref) {
                Some(d) => Normalized::Date(*d),
                None => Normalized::Invalid(InvalidReason::MissingValue),
            },
            Self::DateTime(v) => match v.get(index).and_then(Option::as_ref) {
                Some(d) => Normalized::DateTime(*d),
                None => Normalized::Invalid(InvalidReason::MissingValue),
            },
            Self::Bool(v) => match v.get(index).and_then(Option::as_ref) {
                Some(b) => Normalized::Bool(*b),
                None => Normalized::Missing,
            },
        }
    }

    #[must_use]
    pub fn normalized_column(column: &Column, data: &ColumnData) -> Vec<Normalized> {
        (0..data.values.len())
            .map(|i| data.values.normalized_at(i, column.norm.currency.as_ref()))
            .collect()
    }
}

impl Dataset {
    /// Deterministic hash of the persisted base dataset content.
    #[must_use]
    pub fn content_hash(&self) -> crate::Sha256 {
        use crate::{LogicalType, RawValue, Sha256Hasher};
        fn put(h: &mut Sha256Hasher, bytes: &[u8]) {
            h.update(bytes.len().to_string().as_bytes());
            h.update(b":");
            h.update(bytes);
            h.update(b";");
        }
        fn put_u64(h: &mut Sha256Hasher, value: u64) {
            put(h, value.to_string().as_bytes());
        }
        fn put_raw(h: &mut Sha256Hasher, value: &RawValue) {
            match value {
                RawValue::Empty => put(h, b"empty"),
                RawValue::Text(s) => {
                    put(h, b"text");
                    put(h, s.as_bytes());
                }
                RawValue::Number(n) => {
                    put(h, b"number");
                    put(h, n.to_bits().to_le_bytes().as_slice());
                }
                RawValue::Bool(b) => {
                    put(h, b"bool");
                    put(h, if *b { b"1" } else { b"0" });
                }
                RawValue::DateSerial(n) => {
                    put(h, b"date_serial");
                    put(h, n.to_bits().to_le_bytes().as_slice());
                }
                RawValue::IsoDateTime(s) => {
                    put(h, b"iso_datetime");
                    put(h, s.as_bytes());
                }
                RawValue::Error(e) => {
                    put(h, b"error");
                    put(h, format!("{e:?}").as_bytes());
                }
                RawValue::Unknown(s) => {
                    put(h, b"unknown");
                    put(h, s.as_bytes());
                }
            }
        }
        fn put_values(h: &mut Sha256Hasher, values: &ColumnValues) {
            match values {
                ColumnValues::Text(v) | ColumnValues::Code(v) => {
                    put(h, b"text_values");
                    put_u64(h, u64::try_from(v.len()).unwrap_or(u64::MAX));
                    for item in v {
                        match item {
                            Some(s) => {
                                put(h, b"1");
                                put(h, s.as_bytes());
                            }
                            None => put(h, b"0"),
                        }
                    }
                }
                ColumnValues::Integer(v) => {
                    put(h, b"integer_values");
                    put_u64(h, u64::try_from(v.len()).unwrap_or(u64::MAX));
                    for item in v {
                        match item {
                            Some(n) => {
                                put(h, b"1");
                                put(h, n.to_string().as_bytes());
                            }
                            None => put(h, b"0"),
                        }
                    }
                }
                ColumnValues::Decimal(v) | ColumnValues::Money(v) => {
                    put(h, b"decimal_values");
                    put_u64(h, u64::try_from(v.len()).unwrap_or(u64::MAX));
                    for item in v {
                        match item {
                            Some(n) => {
                                put(h, b"1");
                                put(h, n.to_string().as_bytes());
                            }
                            None => put(h, b"0"),
                        }
                    }
                }
                ColumnValues::Date(v) => {
                    put(h, b"date_values");
                    put_u64(h, u64::try_from(v.len()).unwrap_or(u64::MAX));
                    for item in v {
                        match item {
                            Some(d) => {
                                put(h, b"1");
                                put(h, d.to_string().as_bytes());
                            }
                            None => put(h, b"0"),
                        }
                    }
                }
                ColumnValues::DateTime(v) => {
                    put(h, b"datetime_values");
                    put_u64(h, u64::try_from(v.len()).unwrap_or(u64::MAX));
                    for item in v {
                        match item {
                            Some(d) => {
                                put(h, b"1");
                                put(h, d.to_string().as_bytes());
                            }
                            None => put(h, b"0"),
                        }
                    }
                }
                ColumnValues::Bool(v) => {
                    put(h, b"bool_values");
                    put_u64(h, u64::try_from(v.len()).unwrap_or(u64::MAX));
                    for item in v {
                        match item {
                            Some(b) => {
                                put(h, b"1");
                                put(h, if *b { b"1" } else { b"0" });
                            }
                            None => put(h, b"0"),
                        }
                    }
                }
            }
        }
        let mut h = Sha256Hasher::new();
        put(&mut h, b"acc-model:dataset:v1");
        put(&mut h, self.id.0.as_bytes());
        put(&mut h, self.sheet.0.as_bytes());
        for part in [self.region.start_row(), self.region.end_row()] {
            put_u64(&mut h, u64::from(part));
        }
        put_u64(&mut h, u64::from(self.region.start_col()));
        put_u64(&mut h, u64::from(self.region.end_col()));
        put_u64(
            &mut h,
            u64::try_from(self.columns.len()).unwrap_or(u64::MAX),
        );
        for column in &self.columns {
            put(&mut h, column.id.0.as_bytes());
            put_u64(&mut h, u64::from(column.source_col));
            put(&mut h, column.header.as_bytes());
            let logical = match column.logical {
                LogicalType::Text => b"text".as_slice(),
                LogicalType::Code => b"code",
                LogicalType::Integer => b"integer",
                LogicalType::Decimal => b"decimal",
                LogicalType::Money => b"money",
                LogicalType::Date => b"date",
                LogicalType::DateTime => b"datetime",
                LogicalType::Bool => b"bool",
            };
            put(&mut h, logical);
            put(&mut h, column.norm.profile.0.as_bytes());
            put_u64(&mut h, u64::from(column.norm.profile_version));
            put(
                &mut h,
                if column.norm.strip_leading_zeros {
                    b"1"
                } else {
                    b"0"
                },
            );
        }
        put_u64(
            &mut h,
            u64::try_from(self.source_rows.len()).unwrap_or(u64::MAX),
        );
        for row in &self.source_rows {
            put_u64(&mut h, u64::from(*row));
        }
        put_u64(
            &mut h,
            u64::try_from(self.row_classes.len()).unwrap_or(u64::MAX),
        );
        for class in &self.row_classes {
            put(&mut h, class.tag().as_bytes());
        }
        put_u64(&mut h, u64::try_from(self.cells.len()).unwrap_or(u64::MAX));
        for cell in &self.cells {
            put_values(&mut h, &cell.values);
            put_u64(&mut h, u64::try_from(cell.sparse.len()).unwrap_or(u64::MAX));
            for (idx, meta) in &cell.sparse {
                put_u64(&mut h, u64::from(*idx));
                if let Some(raw) = &meta.raw {
                    put_raw(&mut h, raw);
                }
                if let Some(formula) = &meta.formula {
                    put(&mut h, formula.text.as_bytes());
                }
                if let Some(fmt) = &meta.number_format {
                    put_u64(&mut h, u64::from(fmt.0));
                }
                if let Some(reason) = &meta.invalid {
                    put(&mut h, format!("{reason:?}").as_bytes());
                }
            }
        }
        h.finish()
    }

    #[must_use]
    pub fn with_base_hash(mut self) -> Self {
        self.base_hash = self.content_hash();
        self
    }
}
