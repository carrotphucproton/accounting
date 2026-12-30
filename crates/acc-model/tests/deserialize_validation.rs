use acc_model::*;
use serde_json::{Value, json};

fn proof() -> Proof {
    Proof {
        pass: PassId("p1".into()),
        key: vec![(
            ColumnPair {
                a: ColumnId::from_u128(1),
                b: ColumnId::from_u128(2),
            },
            "k".into(),
        )],
        steps: vec![StepId("nfc".into())],
        uniqueness: (1, 1),
        aggregate: None,
        origin: Origin::System,
    }
}

fn valid_group() -> MatchGroup {
    match MatchGroup::new(
        GroupId::from_u128(1),
        MatchKind::Exact,
        ReviewState::AutoConfirmed,
        vec![RowId(1)],
        vec![RowId(1)],
        proof(),
        vec![],
    ) {
        Ok(g) => g,
        Err(e) => panic!("valid group: {e}"),
    }
}

#[test]
fn region_deserialize_rejects_inverted_bounds() {
    let bad = json!({ "start_row": 2u32, "start_col": 0u16, "end_row": 1u32, "end_col": 0u16 });
    assert!(serde_json::from_value::<Region>(bad).is_err());
    let ok = json!({ "start_row": 0u32, "start_col": 0u16, "end_row": 1u32, "end_col": 0u16 });
    assert!(serde_json::from_value::<Region>(ok).is_ok());
}

#[test]
fn progress_deserialize_rejects_processed_above_total() {
    let bad = json!({ "stage": "parse", "processed": 10u64, "total": 9u64 });
    assert!(serde_json::from_value::<Progress>(bad).is_err());
    let ok = json!({ "stage": "parse", "processed": 10u64, "total": 10u64 });
    assert!(serde_json::from_value::<Progress>(ok).is_ok());
}

#[test]
fn match_group_deserialize_rejects_empty_side() {
    let mut v = match serde_json::to_value(valid_group()) {
        Ok(v) => v,
        Err(e) => panic!("serialize: {e}"),
    };
    if let Some(slot) = v.get_mut("a") {
        *slot = json!([]);
    }
    assert!(serde_json::from_value::<MatchGroup>(v).is_err());
}

#[test]
fn match_group_deserialize_rejects_autoconfirmed_with_diffs() {
    let mut v = match serde_json::to_value(valid_group()) {
        Ok(v) => v,
        Err(e) => panic!("serialize: {e}"),
    };
    if let Some(slot) = v.get_mut("diffs") {
        *slot = json!([{ "field": "amount", "a": null, "b": null }]);
    }
    assert!(serde_json::from_value::<MatchGroup>(v).is_err());
}

#[test]
fn match_group_deserialize_rejects_two_rows_autoconfirmed() {
    let mut v = match serde_json::to_value(valid_group()) {
        Ok(v) => v,
        Err(e) => panic!("serialize: {e}"),
    };
    if let Some(slot) = v.get_mut("a") {
        // RowId serializes transparently as its u32 value.
        *slot = json!([1, 2]);
    }
    assert!(serde_json::from_value::<MatchGroup>(v).is_err());
}

#[test]
fn decision_deserialize_rejects_confirm_without_hashes() {
    let decision = match Decision::new(
        DecisionAction::Confirm,
        vec![RowId(1)],
        vec![RowId(1)],
        vec![Sha256::digest(b"row")],
        None,
    ) {
        Ok(d) => d,
        Err(e) => panic!("valid decision: {e}"),
    };
    let mut v = match serde_json::to_value(decision) {
        Ok(v) => v,
        Err(e) => panic!("serialize: {e}"),
    };
    if let Some(slot) = v.get_mut("expectedRowHashes") {
        *slot = json!([]);
    }
    assert!(serde_json::from_value::<Decision>(v).is_err());
}

#[test]
fn app_error_deserialize_rejects_unknown_code() {
    let err = match AppError::new(
        "ING-2004",
        "error.file.limit",
        Default::default(),
        vec![],
        false,
        None,
        uuid::Uuid::nil(),
    ) {
        Ok(e) => e,
        Err(e) => panic!("valid error: {e}"),
    };
    let mut v: Value = match serde_json::to_value(&err) {
        Ok(v) => v,
        Err(e) => panic!("serialize: {e}"),
    };
    if let Some(slot) = v.get_mut("code") {
        *slot = json!("ZZZ-1");
    }
    assert!(serde_json::from_value::<AppError>(v).is_err());
}

#[test]
fn app_error_deserialize_rejects_category_mismatch() {
    let err = match AppError::new(
        "ING-2004",
        "error.file.limit",
        Default::default(),
        vec![],
        false,
        None,
        uuid::Uuid::nil(),
    ) {
        Ok(e) => e,
        Err(e) => panic!("valid error: {e}"),
    };
    let mut v = match serde_json::to_value(&err) {
        Ok(v) => v,
        Err(e) => panic!("serialize: {e}"),
    };
    if let Some(slot) = v.get_mut("category") {
        *slot = json!("export");
    }
    assert!(serde_json::from_value::<AppError>(v).is_err());
}

#[test]
fn error_code_deserialize_rejects_invalid() {
    assert!(serde_json::from_value::<ErrorCode>(json!("BAD")).is_err());
    assert!(serde_json::from_value::<ErrorCode>(json!("ING-abc")).is_err());
    assert!(serde_json::from_value::<ErrorCode>(json!("ING-2004")).is_ok());
}
