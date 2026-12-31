use acc_engine::{
    apply_decision_to_run, apply_patch, cell_hash, decision_rejection, reconcile, row_hash,
    validate_config,
};
use acc_model::{
    CancelToken, Column, ColumnData, ColumnId, ColumnSpec, ColumnValues, ComparePair, Dataset,
    DatasetId, DatasetView, Decision, DecisionAction, KeyPair, LogicalType, NormSpec, Outcome,
    PassId, PassKind, PatchKind, PatchOp, PatchSet, PatchSetId, RawValue, ReconConfig, ReconPass,
    Region, ReviewState, Revision, RowClass, RowId, SheetId, SideRef, TableSpec,
};
use std::collections::BTreeMap;

fn spec(dataset: u128) -> TableSpec {
    TableSpec {
        dataset: DatasetId::from_u128(dataset),
        sheet: SheetId::from_u128(dataset + 1),
        region: Region::new(0, 0, 2, 2).unwrap_or_else(|e| panic!("{e}")),
        header_row: 0,
        data_start_row: 1,
        total_rows: Vec::new(),
        date_1904: false,
        columns: vec![
            ColumnSpec {
                source_col: 0,
                header: "no".into(),
                logical: LogicalType::Code,
                norm: NormSpec::default(),
            },
            ColumnSpec {
                source_col: 1,
                header: "amount".into(),
                logical: LogicalType::Decimal,
                norm: NormSpec::default(),
            },
            ColumnSpec {
                source_col: 2,
                header: "note".into(),
                logical: LogicalType::Text,
                norm: NormSpec::default(),
            },
        ],
    }
}

fn col(id: u128, header: &str, logical: LogicalType, source_col: u16) -> Column {
    Column {
        id: ColumnId::from_u128(id),
        source_col,
        header: header.into(),
        logical,
        norm: NormSpec::default(),
    }
}

fn view(dataset: u128, rows: &[(&str, &str, &str)]) -> DatasetView {
    let n = rows.len();
    let cells = vec![
        ColumnData {
            values: ColumnValues::Code(
                rows.iter().map(|(no, _, _)| Some(Box::from(*no))).collect(),
            ),
            sparse: BTreeMap::new(),
        },
        ColumnData {
            values: ColumnValues::Decimal(
                rows.iter()
                    .map(|(_, amount, _)| Some(amount.parse().unwrap_or_default()))
                    .collect(),
            ),
            sparse: BTreeMap::new(),
        },
        ColumnData {
            values: ColumnValues::Text(
                rows.iter()
                    .map(|(_, _, note)| Some(Box::from(*note)))
                    .collect(),
            ),
            sparse: BTreeMap::new(),
        },
    ];
    DatasetView {
        dataset: Dataset {
            id: DatasetId::from_u128(dataset),
            sheet: SheetId::from_u128(dataset + 1),
            region: Region::new(0, 0, u32::try_from(n).unwrap_or(0), 2)
                .unwrap_or_else(|e| panic!("{e}")),
            columns: vec![
                col(1, "no", LogicalType::Code, 0),
                col(2, "amount", LogicalType::Decimal, 1),
                col(3, "note", LogicalType::Text, 2),
            ],
            source_rows: (0..n).map(|i| u32::try_from(i + 1).unwrap_or(0)).collect(),
            row_classes: vec![RowClass::Data; n],
            cells,
            base_hash: acc_model::Sha256([0; 32]),
        },
        revision: Revision(0),
        head_revision: Revision(0),
    }
}

fn config(auto_confirm: Option<bool>) -> ReconConfig {
    ReconConfig {
        side_a: SideRef {
            dataset: DatasetId::from_u128(10),
            revision: Revision(0),
        },
        side_b: SideRef {
            dataset: DatasetId::from_u128(20),
            revision: Revision(0),
        },
        required: Vec::new(),
        passes: vec![ReconPass {
            id: PassId("p1".into()),
            kind: PassKind::Exact,
            identity: true,
            keys: vec![KeyPair {
                a: "no".into(),
                b: "no".into(),
            }],
            profile: None,
            auto_confirm,
        }],
        compare: vec![ComparePair {
            a: "amount".into(),
            b: "amount".into(),
            tolerance: Default::default(),
            tolerance_days: 0,
        }],
        group: None,
        fuzzy: None,
    }
}

fn hashes(a: &DatasetView, b: &DatasetView, ra: &[RowId], rb: &[RowId]) -> Vec<acc_model::Sha256> {
    let mut out = Vec::new();
    for row in ra {
        out.push(row_hash(a, *row).unwrap_or_else(|| panic!("row hash")));
    }
    for row in rb {
        out.push(row_hash(b, *row).unwrap_or_else(|| panic!("row hash")));
    }
    out
}

#[test]
fn confirm_pending_review_transitions_to_matched() {
    let cfg = config(Some(false));
    let a = view(10, &[("X", "10", "n")]);
    let b = view(20, &[("X", "10", "n")]);
    let valid = validate_config(&cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let run =
        reconcile(&valid, &a, &b, &[], &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(
        run.outcomes_a.first().map(|o| o.outcome),
        Some(Outcome::PendingReview)
    );
    let expected = hashes(&a, &b, &[RowId(0)], &[RowId(0)]);
    let decision = Decision::new(
        DecisionAction::Confirm,
        vec![RowId(0)],
        vec![RowId(0)],
        expected,
        None,
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
    let (next, delta) =
        apply_decision_to_run(&valid, &a, &b, &run, &decision).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(delta.from, Outcome::PendingReview);
    assert_eq!(delta.to, Outcome::Matched);
    assert_eq!(
        next.outcomes_a.first().map(|o| o.outcome),
        Some(Outcome::Matched)
    );
    assert!(
        next.groups
            .iter()
            .any(|g| g.state() == ReviewState::UserConfirmed)
    );
}

#[test]
fn confirm_conflict_stays_conflict() {
    let cfg = config(Some(false));
    let a = view(10, &[("X", "10", "n")]);
    let b = view(20, &[("X", "11", "n")]);
    let valid = validate_config(&cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let run =
        reconcile(&valid, &a, &b, &[], &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(
        run.outcomes_a.first().map(|o| o.outcome),
        Some(Outcome::Conflict)
    );
    let expected = hashes(&a, &b, &[RowId(0)], &[RowId(0)]);
    let decision = Decision::new(
        DecisionAction::Confirm,
        vec![RowId(0)],
        vec![RowId(0)],
        expected,
        None,
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
    let (next, delta) =
        apply_decision_to_run(&valid, &a, &b, &run, &decision).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(delta.to, Outcome::Conflict);
    assert_eq!(
        next.groups.first().map(|g| g.outcome()),
        Some(Outcome::Conflict)
    );
}

#[test]
fn reject_unmatches_and_note_keeps_outcome() {
    let cfg = config(Some(false));
    let a = view(10, &[("X", "10", "n")]);
    let b = view(20, &[("X", "10", "n")]);
    let valid = validate_config(&cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let run =
        reconcile(&valid, &a, &b, &[], &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    let expected = hashes(&a, &b, &[RowId(0)], &[RowId(0)]);
    let note = Decision::new(
        DecisionAction::Note,
        vec![RowId(0)],
        vec![RowId(0)],
        expected.clone(),
        Some("check".into()),
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
    let (next, _) =
        apply_decision_to_run(&valid, &a, &b, &run, &note).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(
        next.outcomes_a.first().map(|o| o.outcome),
        Some(Outcome::PendingReview)
    );

    let reject = Decision::new(
        DecisionAction::Reject,
        vec![RowId(0)],
        vec![RowId(0)],
        expected,
        Some("not same".into()),
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
    let (next, delta) =
        apply_decision_to_run(&valid, &a, &b, &run, &reject).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(delta.to, Outcome::Unmatched);
    assert_eq!(
        next.outcomes_a.first().map(|o| o.outcome),
        Some(Outcome::Unmatched)
    );
    assert!(
        next.groups
            .iter()
            .any(|g| g.state() == ReviewState::UserRejected)
    );
    assert!(decision_rejection(&valid, &a, &b, &reject).is_some());
}

#[test]
fn exclusivity_rejects_confirmation_of_other_partner() {
    let cfg = config(None);
    let a = view(10, &[("X", "10", "n")]);
    let b = view(20, &[("X", "10", "n"), ("Y", "20", "n")]);
    let valid = validate_config(&cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let run =
        reconcile(&valid, &a, &b, &[], &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    let expected = hashes(&a, &b, &[RowId(0)], &[RowId(1)]);
    let decision = Decision::new(
        DecisionAction::Confirm,
        vec![RowId(0)],
        vec![RowId(1)],
        expected,
        None,
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
    let error = apply_decision_to_run(&valid, &a, &b, &run, &decision).err();
    assert_eq!(error.map(|e| e.code), Some("REC-5004"));
}

#[test]
fn stale_decision_hashes_are_rejected() {
    let cfg = config(Some(false));
    let a = view(10, &[("X", "10", "n")]);
    let b = view(20, &[("X", "10", "n")]);
    let valid = validate_config(&cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let run =
        reconcile(&valid, &a, &b, &[], &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    let decision = Decision::new(
        DecisionAction::Confirm,
        vec![RowId(0)],
        vec![RowId(0)],
        vec![acc_model::Sha256([42; 32])],
        None,
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
    let error = apply_decision_to_run(&valid, &a, &b, &run, &decision).err();
    assert_eq!(error.map(|e| e.code), Some("PAT-4001"));
}

#[test]
fn t26_rejection_survives_unrelated_patch_on_rerun() {
    let cfg = config(None);
    let a = view(10, &[("X", "10", "note-1")]);
    let b = view(20, &[("X", "10", "note-1")]);
    let valid = validate_config(&cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let run =
        reconcile(&valid, &a, &b, &[], &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(
        run.outcomes_a.first().map(|o| o.outcome),
        Some(Outcome::Matched)
    );
    let expected = hashes(&a, &b, &[RowId(0)], &[RowId(0)]);
    let reject = Decision::new(
        DecisionAction::Reject,
        vec![RowId(0)],
        vec![RowId(0)],
        expected,
        Some("rejected".into()),
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
    let rejection =
        decision_rejection(&valid, &a, &b, &reject).unwrap_or_else(|| panic!("rejection missing"));

    // Patch only the unrelated note cell.
    let expected_note =
        cell_hash(&a, &ColumnId::from_u128(3), RowId(0)).unwrap_or_else(|| panic!("hash"));
    let patch = PatchSet {
        id: PatchSetId::from_u128(900),
        dataset: DatasetId::from_u128(10),
        kind: PatchKind::Forward,
        ops: vec![PatchOp::SetCell {
            row: RowId(0),
            column: ColumnId::from_u128(3),
            expected: expected_note,
            new: RawValue::Text("note-2".into()),
        }],
        origin: acc_model::Origin::System,
        applied_revision: None,
        reverts: None,
    };
    let applied = apply_patch(&a, &patch).unwrap_or_else(|e| panic!("{e:?}"));
    let rerun = reconcile(&valid, &applied.view, &b, &[rejection], &CancelToken::new())
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(
        rerun.outcomes_a.first().map(|o| o.outcome),
        Some(Outcome::PendingReview)
    );
}

#[test]
fn reject_auto_confirmed_pair_unmatches_and_records_rejection() {
    let cfg = config(None);
    let a = view(10, &[("X", "10", "n")]);
    let b = view(20, &[("X", "10", "n")]);
    let valid = validate_config(&cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let run =
        reconcile(&valid, &a, &b, &[], &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(
        run.outcomes_a.first().map(|o| o.outcome),
        Some(Outcome::Matched)
    );
    let expected = hashes(&a, &b, &[RowId(0)], &[RowId(0)]);
    let reject = Decision::new(
        DecisionAction::Reject,
        vec![RowId(0)],
        vec![RowId(0)],
        expected,
        Some("wrong".into()),
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
    let (next, delta) =
        apply_decision_to_run(&valid, &a, &b, &run, &reject).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(delta.to, Outcome::Unmatched);
    assert_eq!(
        next.outcomes_a.first().map(|o| o.outcome),
        Some(Outcome::Unmatched)
    );
    assert!(
        next.groups
            .iter()
            .any(|g| g.state() == ReviewState::UserRejected)
    );
    assert!(decision_rejection(&valid, &a, &b, &reject).is_some());
}

#[test]
fn rejection_blocks_pair_matched_only_by_second_pass() {
    let mut cfg = config(None);
    cfg.passes = vec![
        ReconPass {
            id: PassId("p1".into()),
            kind: PassKind::Exact,
            identity: false,
            keys: vec![KeyPair {
                a: "no".into(),
                b: "no".into(),
            }],
            profile: None,
            auto_confirm: Some(false),
        },
        ReconPass {
            id: PassId("p2".into()),
            kind: PassKind::Exact,
            identity: true,
            keys: vec![KeyPair {
                a: "amount".into(),
                b: "amount".into(),
            }],
            profile: None,
            auto_confirm: None,
        },
    ];
    let a = view(10, &[("X", "10", "n")]);
    let b = view(20, &[("Y", "10", "n")]);
    let valid = validate_config(&cfg, &spec(10), &spec(20)).unwrap_or_else(|e| panic!("{e:?}"));
    let run =
        reconcile(&valid, &a, &b, &[], &CancelToken::new()).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(
        run.outcomes_a.first().map(|o| o.outcome),
        Some(Outcome::Matched)
    );
    let expected = hashes(&a, &b, &[RowId(0)], &[RowId(0)]);
    let reject = Decision::new(
        DecisionAction::Reject,
        vec![RowId(0)],
        vec![RowId(0)],
        expected,
        Some("wrong".into()),
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
    let rejection =
        decision_rejection(&valid, &a, &b, &reject).unwrap_or_else(|| panic!("rejection missing"));
    let rerun = reconcile(&valid, &a, &b, &[rejection], &CancelToken::new())
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(
        rerun.outcomes_a.first().map(|o| o.outcome),
        Some(Outcome::PendingReview)
    );
}
