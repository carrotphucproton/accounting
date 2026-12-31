use acc_engine::{inspect, parse_rule_set, parse_user_rules, suggest};
use acc_model::{
    CancelToken, Column, ColumnData, ColumnId, ColumnValues, Dataset, DatasetId, DatasetView,
    Finding, LogicalType, NormSpec, Region, Revision, RowClass, RuleClass, RuleId, Severity,
    Sha256, SheetId,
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

fn view(columns: Vec<Column>, cells: Vec<ColumnData>, row_classes: Vec<RowClass>) -> DatasetView {
    let rows = u32::try_from(row_classes.len()).unwrap_or(0);
    let dataset = Dataset {
        id: DatasetId::from_u128(600),
        sheet: SheetId::from_u128(601),
        region: Region::new(0, 0, rows.saturating_sub(1), 1).unwrap_or_else(|e| panic!("{e}")),
        columns,
        source_rows: (0..rows).collect(),
        row_classes,
        cells,
        base_hash: Sha256([0; 32]),
    };
    DatasetView {
        dataset,
        revision: Revision(0),
        head_revision: Revision(0),
    }
}

fn two_columns(status: &[&str], voucher: &[&str]) -> DatasetView {
    let n = status.len();
    let cells = vec![
        ColumnData {
            values: ColumnValues::Text(status.iter().map(|s| Some(Box::from(*s))).collect()),
            sparse: BTreeMap::new(),
        },
        ColumnData {
            values: ColumnValues::Code(
                voucher
                    .iter()
                    .map(|s| (!s.is_empty()).then(|| Box::from(*s)))
                    .collect(),
            ),
            sparse: BTreeMap::new(),
        },
    ];
    view(
        vec![
            col(1, LogicalType::Text, "status"),
            col(2, LogicalType::Code, "voucherNo"),
        ],
        cells,
        vec![RowClass::Data; n],
    )
}

#[test]
fn declarative_rule_when_assert_evaluates() {
    let json = r#"{
      "rules": [
        {"id":"U-001","version":1,"severity":"error",
         "when":{"column":"status","op":"equals","value":"POSTED"},
         "assert":{"column":"voucherNo","op":"required"}}
      ]
    }"#;
    let set = parse_rule_set(json).unwrap_or_else(|e| panic!("{e:?}"));
    let view = two_columns(&["POSTED", "DRAFT"], &["", "A1"]);
    let report = inspect(&view, &set, &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(report.findings.len(), 1);
    assert_eq!(
        report.findings.first().map(|f| f.rule.0.as_ref()),
        Some("U-001")
    );
    assert_eq!(
        report.findings.first().map(|f| f.severity),
        Some(Severity::Error)
    );
}

#[test]
fn declarative_rules_support_closed_operators() {
    let json = r#"{
      "rules": [
        {"id":"U-010","version":1,"severity":"warning",
         "assert":{"column":"voucherNo","op":"in_set","values":["A1","A2"]}},
        {"id":"U-011","version":1,"severity":"warning",
         "assert":{"column":"voucherNo","op":"length","min":2,"max":3}},
        {"id":"U-012","version":1,"severity":"warning",
         "assert":{"column":"voucherNo","op":"regex","pattern":"^A[0-9]+$"}},
        {"id":"U-013","version":1,"severity":"warning",
         "assert":{"column":"status","op":"compare","cmp":"ne","value":"CLOSED"}},
        {"id":"U-014","version":1,"severity":"warning",
         "assert":{"column":"voucherNo","op":"unique"}}
      ]
    }"#;
    let set = parse_rule_set(json).unwrap_or_else(|e| panic!("{e:?}"));
    let view = two_columns(&["POSTED", "CLOSED"], &["A1", "A1"]);
    let report = inspect(&view, &set, &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    let ids: Vec<String> = report
        .findings
        .iter()
        .map(|f| f.rule.0.to_string())
        .collect();
    assert!(ids.iter().any(|i| i == "U-013"));
    assert!(ids.iter().any(|i| i == "U-014"));
    assert!(!ids.iter().any(|i| i == "U-010"));
    assert!(!ids.iter().any(|i| i == "U-011"));
    assert!(!ids.iter().any(|i| i == "U-012"));
}

#[test]
fn declarative_rule_rejects_unknown_fields_and_bad_json() {
    let bad = [
        r#"{"rules":[{"id":"U-001","version":1,"severity":"error","assert":{"column":"a","op":"required"},"script":"x"}]}"#,
        r#"{"rules":[{"id":"U-001","version":1,"severity":"error","assert":{"column":"a","op":"required","extra":1}}]}"#,
        r#"{"rules":[{"id":"U-001","version":1,"severity":"error","assert":{"column":"a","op":"nope"}}]}"#,
        r#"{"rules":[{"id":"X-001","version":1,"severity":"error","assert":{"column":"a","op":"required"}}]}"#,
        r#"{"rules":[{"id":"U-001","version":1,"severity":"error","assert":{"column":"a","op":"regex","pattern":"("}}]}"#,
        r#"{"rules":[]} trailing"#,
        r#"{}"#,
        r#"[]"#,
        r#"null"#,
        r#"not json"#,
    ];
    for input in bad {
        assert!(
            parse_user_rules(input).is_err(),
            "input should be rejected: {input}"
        );
    }
}

#[test]
fn custom_rule_config_error_is_reported_and_dependants_stay_skipped() {
    let json = r#"{"rules":[{"id":"U-001","version":1,"severity":"error",
        "assert":{"column":"missing","op":"required"}}]}"#;
    let set = parse_rule_set(json).unwrap_or_else(|e| panic!("{e:?}"));
    let view = two_columns(&["POSTED"], &["A1"]);
    let report = inspect(&view, &set, &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(report.incomplete);
    assert!(matches!(
        report.rules.first().map(|r| &r.status),
        Some(acc_model::RuleStatus::Errored(_))
    ));
}

#[test]
fn suggestions_are_deterministic_and_never_mutate() {
    let cells = vec![ColumnData {
        values: ColumnValues::Text(vec![Some(Box::from(" abc ")), Some(Box::from("ok"))]),
        sparse: BTreeMap::new(),
    }];
    let view = view(
        vec![col(1, LogicalType::Text, "name")],
        cells,
        vec![RowClass::Data, RowClass::Data],
    );
    let finding = Finding {
        rule: RuleId("Q-SPACE".into()),
        rule_version: 1,
        severity: Severity::Warning,
        class: RuleClass::SoftValidation,
        cells: vec![acc_model::CellRef {
            column: ColumnId::from_u128(1),
            row: acc_model::RowId(0),
        }],
        message_key: "q.space".into(),
        params: BTreeMap::new(),
        fingerprint: Sha256::digest(b"space"),
    };
    let before = view.clone();
    let first = suggest(&view, std::slice::from_ref(&finding));
    let second = suggest(&view, std::slice::from_ref(&finding));
    assert_eq!(first, second);
    assert_eq!(view, before);
    let suggestion = first
        .first()
        .unwrap_or_else(|| panic!("missing suggestion"));
    assert_eq!(
        suggestion.proposed,
        acc_model::Normalized::Text(Box::from("abc"))
    );
    assert!(suggestion.bulk_acceptable);
}

#[test]
fn unique_normalizes_decimal_key() {
    let cells = vec![ColumnData {
        values: ColumnValues::Decimal(vec![
            Some("1.5".parse().unwrap_or_default()),
            Some("1.50".parse().unwrap_or_default()),
        ]),
        sparse: BTreeMap::new(),
    }];
    let view = view(
        vec![col(1, LogicalType::Decimal, "amount")],
        cells,
        vec![RowClass::Data, RowClass::Data],
    );
    let set = parse_rule_set(
        r#"{"rules":[{"id":"U-020","version":1,"severity":"error",
        "assert":{"column":"amount","op":"unique"}}]}"#,
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
    let report = inspect(&view, &set, &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(
        report
            .findings
            .iter()
            .filter(|f| f.rule.0.as_ref() == "U-020")
            .count(),
        1
    );
}

#[test]
fn condition_rejects_unused_fields_per_operator() {
    let bad = r#"{"rules":[{"id":"U-001","version":1,"severity":"error",
        "assert":{"column":"a","op":"required","value":"x"}}]}"#;
    assert!(parse_user_rules(bad).is_err());
}

#[test]
fn missing_dependency_is_reported() {
    let json = r#"{"rules":[{"id":"U-030","version":1,"severity":"error",
        "depends_on":["U-999"],
        "assert":{"column":"status","op":"required"}}]}"#;
    let set = parse_rule_set(json).unwrap_or_else(|e| panic!("{e:?}"));
    let view = two_columns(&["POSTED"], &["A1"]);
    let result = inspect(&view, &set, &CancelToken::new());
    assert_eq!(result.err().map(|e| e.code), Some("VAL-3004"));
}
