use acc_model::*;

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

#[test]
fn match_group_rejects_empty_sides() {
    assert!(
        MatchGroup::new(
            GroupId::from_u128(1),
            MatchKind::Exact,
            ReviewState::AutoConfirmed,
            vec![],
            vec![RowId(1)],
            proof(),
            vec![],
        )
        .is_err()
    );
}

#[test]
fn match_group_rejects_autoconfirmed_with_diffs() {
    let diff = FieldDiff {
        field: "amount".into(),
        a: None,
        b: None,
    };
    assert!(
        MatchGroup::new(
            GroupId::from_u128(1),
            MatchKind::Exact,
            ReviewState::AutoConfirmed,
            vec![RowId(1)],
            vec![RowId(1)],
            proof(),
            vec![diff],
        )
        .is_err()
    );
}

#[test]
fn match_group_rejects_multi_row_autoconfirmed_pair() {
    assert!(
        MatchGroup::new(
            GroupId::from_u128(1),
            MatchKind::Exact,
            ReviewState::AutoConfirmed,
            vec![RowId(1), RowId(2)],
            vec![RowId(1)],
            proof(),
            vec![],
        )
        .is_err()
    );
}

#[test]
fn group_kind_requires_one_to_many_shape() {
    assert!(
        MatchGroup::new(
            GroupId::from_u128(1),
            MatchKind::Group,
            ReviewState::NeedsReview,
            vec![RowId(1), RowId(2)],
            vec![RowId(1), RowId(2)],
            proof(),
            vec![],
        )
        .is_err()
    );
    assert!(
        MatchGroup::new(
            GroupId::from_u128(1),
            MatchKind::Group,
            ReviewState::AutoConfirmed,
            vec![RowId(1)],
            vec![RowId(1), RowId(2)],
            proof(),
            vec![],
        )
        .is_ok()
    );
}

#[test]
fn decision_rejects_missing_rows_or_hashes() {
    assert!(
        Decision::new(
            DecisionAction::Confirm,
            vec![],
            vec![RowId(1)],
            vec![Sha256::digest(b"h")],
            None
        )
        .is_err()
    );
    assert!(
        Decision::new(
            DecisionAction::Confirm,
            vec![RowId(1)],
            vec![RowId(1)],
            vec![],
            None
        )
        .is_err()
    );
    assert!(
        Decision::new(
            DecisionAction::Note,
            vec![],
            vec![],
            vec![],
            Some("note".into())
        )
        .is_ok()
    );
}

#[test]
fn error_code_validates_prefix_and_category() {
    let e = AppError::new(
        "REC-5004",
        "error.rec.exclusivity",
        Default::default(),
        vec![],
        false,
        None,
        uuid::Uuid::nil(),
    );
    assert!(e.is_ok());
    assert!(
        AppError::new(
            "ZZZ-1",
            "error.unknown",
            Default::default(),
            vec![],
            false,
            None,
            uuid::Uuid::nil(),
        )
        .is_err()
    );
}

#[test]
fn progress_rejects_processed_above_total() {
    assert!(Progress::new("parse", 10, Some(9)).is_err());
    assert!(Progress::new("parse", 10, Some(10)).is_ok());
}

#[test]
fn region_rejects_inverted_bounds() {
    assert!(Region::new(2, 0, 1, 0).is_err());
    assert!(Region::new(0, 0, 1, 0).is_ok());
}
