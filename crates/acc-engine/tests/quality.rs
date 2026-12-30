use acc_engine::{RuleSet, builtin_rules, inspect, profile};
use acc_model::{
    CachedState, CancelToken, CellMetadata, Column, ColumnData, ColumnId, ColumnValues, Dataset,
    DatasetId, Formula, InvalidReason, LogicalType, NormSpec, RawValue, Region, Revision, RowClass,
    RuleConfig, RuleId, RuleStatus, Sha256, SheetId,
};
use std::collections::BTreeMap;

fn col(id: u128, logical: LogicalType, header: &str) -> Column {
    Column {
        id: ColumnId::from_u128(id),
        source_col: u16::try_from(id).unwrap_or(0),
        header: header.into(),
        logical,
        norm: NormSpec::default(),
    }
}

fn view(
    columns: Vec<Column>,
    cells: Vec<ColumnData>,
    row_classes: Vec<RowClass>,
) -> acc_model::DatasetView {
    let rows = u32::try_from(row_classes.len()).unwrap_or(0);
    let id = DatasetId::from_u128(500);
    let dataset = Dataset {
        id,
        sheet: SheetId::from_u128(501),
        region: Region::new(0, 0, rows.saturating_sub(1), 1).unwrap_or_else(|e| panic!("{e}")),
        columns,
        source_rows: (0..rows).collect(),
        row_classes,
        cells,
        base_hash: Sha256([0; 32]),
    };
    acc_model::DatasetView {
        dataset,
        revision: Revision(0),
        head_revision: Revision(0),
    }
}

fn cfg(rule: &str, columns: Vec<u128>) -> RuleConfig {
    RuleConfig {
        rule: RuleId(rule.into()),
        severity: None,
        columns: columns.into_iter().map(ColumnId::from_u128).collect(),
        params: BTreeMap::new(),
    }
}

fn finding_rule_ids(report: &acc_model::QualityReport) -> Vec<String> {
    report
        .findings
        .iter()
        .map(|f| f.rule.0.to_string())
        .collect()
}

#[test]
fn profile_counts_data_rows() {
    let columns = vec![
        col(1, LogicalType::Text, "txt"),
        col(2, LogicalType::Date, "date"),
    ];
    let cells = vec![
        ColumnData {
            values: ColumnValues::Text(vec![Some("a".into()), None, Some("a".into())]),
            sparse: BTreeMap::new(),
        },
        ColumnData {
            values: ColumnValues::Date(vec![
                Some(chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap_or_default()),
                None,
                None,
            ]),
            sparse: BTreeMap::new(),
        },
    ];
    let view = view(
        columns,
        cells,
        vec![RowClass::Header, RowClass::Data, RowClass::Data],
    );
    let profiles = profile(&view);
    assert_eq!(profiles.len(), 2);
    let first = profiles.first();
    assert_eq!(first.map(|p| p.total), Some(2));
    assert_eq!(first.map(|p| p.missing), Some(1));
    assert_eq!(first.map(|p| p.distinct), Some(1));
    assert!(profiles.get(1).is_some_and(|p| p.invalid >= 1));
}

#[test]
fn builtin_rules_produce_fixtures_and_status() {
    let columns = vec![
        col(1, LogicalType::Code, "code"),
        col(2, LogicalType::Text, "name"),
        col(3, LogicalType::Text, "tax"),
        col(4, LogicalType::Date, "date"),
    ];
    let cells = vec![
        ColumnData {
            values: ColumnValues::Code(vec![
                Some("007".into()),
                Some("7".into()),
                Some("001".into()),
                Some("001".into()),
            ]),
            sparse: BTreeMap::new(),
        },
        ColumnData {
            values: ColumnValues::Text(vec![
                Some(" abc".into()),
                Some("def".into()),
                Some("ghi".into()),
                Some("jkl".into()),
            ]),
            sparse: BTreeMap::new(),
        },
        ColumnData {
            values: ColumnValues::Text(vec![
                Some("0123456789".into()),
                Some("123".into()),
                Some("0123456789-001".into()),
                Some("bad".into()),
            ]),
            sparse: BTreeMap::new(),
        },
        ColumnData {
            values: ColumnValues::Date(vec![
                Some(chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap_or_default()),
                None,
                Some(chrono::NaiveDate::from_ymd_opt(2026, 1, 2).unwrap_or_default()),
                Some(chrono::NaiveDate::from_ymd_opt(2026, 1, 3).unwrap_or_default()),
            ]),
            sparse: BTreeMap::new(),
        },
    ];
    let view = view(
        columns,
        cells,
        vec![
            RowClass::Data,
            RowClass::Data,
            RowClass::Data,
            RowClass::Data,
        ],
    );
    let set = RuleSet::builtin()
        .with_config(cfg("Q-DUP-KEY", vec![1]))
        .with_config(cfg("Q-TAXID-SHAPE", vec![3]));
    let report = inspect(&view, &set, &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    let rules = finding_rule_ids(&report);
    assert!(rules.iter().any(|r| r == "Q-SPACE"));
    assert!(rules.iter().any(|r| r == "Q-CODE-ZERO"));
    assert!(rules.iter().any(|r| r == "Q-TAXID-SHAPE"));
    assert!(rules.iter().any(|r| r == "Q-DATE"));
    assert!(rules.iter().any(|r| r == "Q-DUP-KEY"));
    assert!(report.rules.iter().any(
        |r| r.rule.0.as_ref() == "Q-SCHEMA-DIFF" && matches!(r.status, RuleStatus::Skipped(_))
    ));
}

#[test]
fn formula_no_cache_and_outlier_and_total_mismatch() {
    let mut sparse = BTreeMap::new();
    sparse.insert(
        1,
        CellMetadata {
            raw: Some(RawValue::Empty),
            formula: Some(Formula {
                text: "1+1".into(),
                cached: CachedState::Absent,
            }),
            number_format: None,
            invalid: None,
        },
    );
    let mut values: Vec<Option<rust_decimal::Decimal>> = (9..39)
        .map(|n| Some(n.to_string().parse().unwrap_or_default()))
        .collect();
    values.push(Some("1000".parse().unwrap_or_default()));
    let mut row_classes = vec![RowClass::Data; 31];
    row_classes.push(RowClass::TotalRow);
    let mut amount_values = values;
    amount_values.push(Some("5".parse().unwrap_or_default()));
    let columns = vec![
        col(10, LogicalType::Decimal, "amount"),
        col(11, LogicalType::Text, "note"),
    ];
    let cells = vec![
        ColumnData {
            values: ColumnValues::Decimal(amount_values),
            sparse: BTreeMap::new(),
        },
        ColumnData {
            values: ColumnValues::Text(vec![Some("x".into()); 32]),
            sparse,
        },
    ];
    let view = view(columns, cells, row_classes);
    let set = RuleSet::builtin()
        .with_config(cfg("Q-OUTLIER-MAD", vec![10]))
        .with_config(cfg("Q-TOTAL-MISMATCH", vec![10]))
        .with_config(cfg("Q-FORMULA-NOCACHE", vec![]));
    let report = inspect(&view, &set, &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    let rules = finding_rule_ids(&report);
    assert!(rules.iter().any(|r| r == "Q-OUTLIER-MAD"));
    assert!(rules.iter().any(|r| r == "Q-TOTAL-MISMATCH"));
    assert!(rules.iter().any(|r| r == "Q-FORMULA-NOCACHE"));
}

#[test]
fn default_builtin_set_is_deterministic_and_complete() {
    let columns = vec![col(1, LogicalType::Text, "txt")];
    let cells = vec![ColumnData {
        values: ColumnValues::Text(vec![Some("a".into())]),
        sparse: BTreeMap::new(),
    }];
    let view = view(columns, cells, vec![RowClass::Data]);
    let set = RuleSet::builtin();
    let r1 = inspect(&view, &set, &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    let r2 = inspect(&view, &set, &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(r1, r2);
    assert!(!r1.incomplete);
    assert_eq!(r1.rules.len(), builtin_rules().len());
    assert_eq!(r1.findings.len(), 0);
    let _ = InvalidReason::PrecisionLost;
}
