use acc_model::*;
use chrono::{NaiveDate, NaiveDateTime};
use rust_decimal::Decimal;
use serde::{Serialize, de::DeserializeOwned};
use std::fmt::Debug;
use uuid::Uuid;

fn check<T: Serialize + DeserializeOwned + PartialEq + Debug>(value: T) {
    let json = serde_json::to_string(&value);
    assert!(json.is_ok(), "serialize failed: {value:?}");
    if let Ok(json) = json {
        let back: Result<T, _> = serde_json::from_str(&json);
        assert!(back.is_ok(), "deserialize failed for {json}");
        if let Ok(back) = back {
            assert_eq!(back, value);
        }
    }
}

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

#[test]
fn raw_values_round_trip() {
    for v in [
        RawValue::Empty,
        RawValue::Text("007".into()),
        RawValue::Number(1.5),
        RawValue::Bool(true),
        RawValue::DateSerial(46063.0),
        RawValue::IsoDateTime("2026-03-04T00:00:00".into()),
        RawValue::Error(ExcelError::Div0),
        RawValue::Unknown("custom".into()),
    ] {
        check(v);
    }
}

#[test]
fn normalized_values_round_trip() {
    let date = NaiveDate::from_ymd_opt(2026, 3, 4);
    let dt = NaiveDateTime::new(date.unwrap_or_default(), chrono::NaiveTime::MIN);
    assert!(date.is_some());
    if let Ok(amount) = Decimal::from_str_exact("123.45") {
        for v in [
            Normalized::Missing,
            Normalized::Text("a".into()),
            Normalized::Code("007".into()),
            Normalized::Integer(7),
            Normalized::Decimal(amount),
            Normalized::Money {
                amount,
                currency: Some(CurrencyCode::new("VND")),
            },
            Normalized::Date(date.unwrap_or_default()),
            Normalized::DateTime(dt),
            Normalized::Bool(false),
            Normalized::Invalid(InvalidReason::AmbiguousDate),
        ] {
            check(v);
        }
    }
}

#[test]
fn dataset_and_project_round_trip() {
    let file = FileId(id(1));
    let sheet = SheetId(id(2));
    let src = SourceRef {
        file,
        file_hash: Sha256::digest(b"abc"),
        sheet,
        row: 1,
        col: 0,
    };
    let cell = Cell {
        value: RawValue::Text("x".into()),
        formula: Some(Formula {
            text: "A1".into(),
            cached: CachedState::Present,
        }),
        number_format: Some(FormatId(1)),
        source: src.clone(),
    };
    check(src);
    check(cell);
    check(RowClass::TotalRow);
    check(LogicalType::Money);

    let dataset = Dataset {
        id: DatasetId(id(3)),
        sheet,
        region: Region {
            start_row: 0,
            start_col: 0,
            end_row: 1,
            end_col: 1,
        },
        columns: vec![Column {
            id: ColumnId(id(4)),
            source_col: 0,
            header: "Số hóa đơn".into(),
            logical: LogicalType::Code,
            norm: NormSpec::default(),
        }],
        source_rows: vec![1],
        cells: vec![ColumnData {
            values: ColumnValues::Code(vec![Some("007".into())]),
            sparse: Default::default(),
        }],
        base_hash: Sha256::digest(b"dataset"),
    };
    check(dataset);

    check(Project {
        id: ProjectId(id(5)),
        name: "demo".into(),
        schema_version: 1,
    });
}

#[test]
fn task_and_error_round_trip() {
    check(TaskState::Cancelling);
    check(TaskKind::ImportBuild);
    check(Progress {
        stage: "parse".into(),
        processed: 10,
        total: Some(100),
    });
    let err = AppError::new(
        "ING-2004",
        "error.file.limit",
        Default::default(),
        vec![Location {
            file: Some(FileId(id(1))),
            sheet: None,
            row: None,
            col: None,
        }],
        false,
        None,
        id(9),
    );
    assert!(err.is_ok());
    if let Ok(err) = err {
        check(err);
    }
}

#[test]
fn review_types_round_trip() {
    let proof = Proof {
        pass: PassId("p1".into()),
        key: vec![(
            ColumnPair {
                a: ColumnId(id(1)),
                b: ColumnId(id(2)),
            },
            "1".into(),
        )],
        steps: vec![StepId("nfc".into())],
        uniqueness: (1, 1),
        aggregate: None,
        origin: Origin::System,
    };
    if let Ok(group) = MatchGroup::new(
        GroupId(id(10)),
        MatchKind::Exact,
        ReviewState::AutoConfirmed,
        vec![RowId(1)],
        vec![RowId(1)],
        proof.clone(),
        vec![],
    ) {
        check(group);
    } else {
        panic!("valid group rejected");
    }
    let candidate = Candidate {
        a: RowId(1),
        b: RowId(2),
        score: 0.9,
        signals: vec![Signal::AmountEqual],
    };
    check(candidate);
    let decision = Decision::new(
        DecisionAction::Confirm,
        vec![RowId(1)],
        vec![RowId(1)],
        vec![Sha256::digest(b"row")],
        None,
    );
    assert!(decision.is_ok());
    if let Ok(decision) = decision {
        check(decision);
    }
    for outcome in [
        Outcome::Matched,
        Outcome::GroupMatched,
        Outcome::PendingReview,
        Outcome::Conflict,
        Outcome::Ambiguous,
        Outcome::Potential,
        Outcome::Unmatched,
        Outcome::Invalid,
        Outcome::Excluded,
    ] {
        check(outcome);
    }
}
