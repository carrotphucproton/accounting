use acc_engine::{propose_mapping, validate_config};
use acc_model::{
    ColumnSpec, ComparePair, DatasetId, KeyPair, LogicalType, NormSpec, PassId, PassKind,
    ReconConfig, ReconPass, Revision, SheetId, SideRef, TableSpec,
};

fn spec(dataset: u128, cols: &[(&str, LogicalType)]) -> TableSpec {
    TableSpec {
        dataset: DatasetId::from_u128(dataset),
        sheet: SheetId::from_u128(dataset + 1),
        region: acc_model::Region::new(0, 0, 10, 2).unwrap_or_else(|e| panic!("{e}")),
        header_row: 0,
        data_start_row: 1,
        total_rows: Vec::new(),
        date_1904: false,
        columns: cols
            .iter()
            .enumerate()
            .map(|(i, (header, logical))| ColumnSpec {
                source_col: u16::try_from(i).unwrap_or(0),
                header: (*header).into(),
                logical: *logical,
                norm: NormSpec::default(),
            })
            .collect(),
    }
}

fn key(a: &str, b: &str) -> KeyPair {
    KeyPair {
        a: a.into(),
        b: b.into(),
    }
}

fn pass(id: &str, kind: PassKind, keys: Vec<KeyPair>) -> ReconPass {
    ReconPass {
        id: PassId(id.into()),
        kind,
        identity: true,
        keys,
        profile: None,
        auto_confirm: None,
    }
}

fn cfg(a: u128, b: u128, passes: Vec<ReconPass>, compare: Vec<ComparePair>) -> ReconConfig {
    ReconConfig {
        side_a: SideRef {
            dataset: DatasetId::from_u128(a),
            revision: Revision(0),
        },
        side_b: SideRef {
            dataset: DatasetId::from_u128(b),
            revision: Revision(0),
        },
        required: Vec::new(),
        passes,
        compare,
        group: None,
        fuzzy: None,
    }
}

#[test]
fn propose_mapping_handles_accented_and_renamed_headers() {
    let a = spec(
        1,
        &[
            ("Số Hóa Đơn", LogicalType::Code),
            ("Ngày", LogicalType::Date),
            ("Ghi chú", LogicalType::Text),
        ],
    );
    let b = spec(
        2,
        &[
            ("so_hoa_don", LogicalType::Code),
            ("ngay", LogicalType::Date),
            ("note", LogicalType::Text),
        ],
    );
    let proposals = propose_mapping(&a, &b);
    assert!(proposals.iter().any(|p| p.a_source == 0 && p.b_source == 0));
    assert!(proposals.iter().any(|p| p.a_source == 1 && p.b_source == 1));
    assert!(!proposals.iter().any(|p| p.a_source == 2 && p.b_source == 2));
}

#[test]
fn propose_mapping_refuses_type_mismatch() {
    let a = spec(1, &[("ngay", LogicalType::Date)]);
    let b = spec(2, &[("ngay", LogicalType::Decimal)]);
    let proposals = propose_mapping(&a, &b);
    assert!(proposals.is_empty());
}

#[test]
fn t16_missing_mapped_column_is_rejected() {
    let a = spec(1, &[("no", LogicalType::Code)]);
    let b = spec(2, &[("no", LogicalType::Code)]);
    let config = cfg(
        1,
        2,
        vec![pass("p1", PassKind::Exact, vec![key("no", "missing")])],
        Vec::new(),
    );
    let err = validate_config(&config, &a, &b).err();
    assert_eq!(err.map(|e| e.code), Some("VAL-3101"));
}

#[test]
fn t16_type_mismatch_is_rejected() {
    let a = spec(1, &[("no", LogicalType::Code), ("ngay", LogicalType::Date)]);
    let b = spec(
        2,
        &[("no", LogicalType::Code), ("ngay", LogicalType::Decimal)],
    );
    let config = cfg(
        1,
        2,
        vec![pass("p1", PassKind::Exact, vec![key("no", "no")])],
        vec![ComparePair {
            a: "ngay".into(),
            b: "ngay".into(),
            tolerance: Default::default(),
            tolerance_days: 0,
        }],
    );
    let err = validate_config(&config, &a, &b).err();
    assert_eq!(err.map(|e| e.code), Some("VAL-3102"));
}

#[test]
fn valid_config_resolves_columns() {
    let a = spec(
        1,
        &[("no", LogicalType::Code), ("amount", LogicalType::Decimal)],
    );
    let b = spec(
        2,
        &[("no", LogicalType::Code), ("amount", LogicalType::Decimal)],
    );
    let mut config = cfg(
        1,
        2,
        vec![pass("p1", PassKind::Exact, vec![key("no", "no")])],
        vec![ComparePair {
            a: "amount".into(),
            b: "amount".into(),
            tolerance: Default::default(),
            tolerance_days: 0,
        }],
    );
    config.required = vec!["no".into()];
    let valid = validate_config(&config, &a, &b).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(valid.config(), &config);
    assert_eq!(valid.a(), &a);
    assert_eq!(valid.b(), &b);
}

#[test]
fn config_rejects_wrong_side_dataset_and_bad_pass() {
    let a = spec(1, &[("no", LogicalType::Code)]);
    let b = spec(2, &[("no", LogicalType::Code)]);
    let wrong = cfg(
        99,
        2,
        vec![pass("p1", PassKind::Exact, vec![key("no", "no")])],
        Vec::new(),
    );
    assert_eq!(
        validate_config(&wrong, &a, &b).err().map(|e| e.code),
        Some("VAL-3104")
    );
    let composite = cfg(
        1,
        2,
        vec![pass("p1", PassKind::Composite, vec![key("no", "no")])],
        Vec::new(),
    );
    assert_eq!(
        validate_config(&composite, &a, &b).err().map(|e| e.code),
        Some("VAL-3103")
    );
    let dup = cfg(
        1,
        2,
        vec![
            pass("p1", PassKind::Exact, vec![key("no", "no")]),
            pass("p1", PassKind::Exact, vec![key("no", "no")]),
        ],
        Vec::new(),
    );
    assert_eq!(
        validate_config(&dup, &a, &b).err().map(|e| e.code),
        Some("VAL-3103")
    );
}

#[test]
fn auto_confirm_default_depends_on_kind_and_profile() {
    let normalized = ReconPass {
        id: PassId("p1".into()),
        kind: PassKind::Normalized,
        identity: true,
        keys: vec![key("no", "no")],
        profile: None,
        auto_confirm: None,
    };
    assert!(!normalized.auto_confirming());
    let normalized_explicit = ReconPass {
        auto_confirm: Some(true),
        ..normalized
    };
    assert!(normalized_explicit.auto_confirming());
    let composite = ReconPass {
        id: PassId("p2".into()),
        kind: PassKind::Composite,
        identity: true,
        keys: vec![key("no", "no")],
        profile: Some(acc_model::ProfileId("strict".into())),
        auto_confirm: None,
    };
    assert!(composite.auto_confirming());
}

#[test]
fn normalized_pass_requires_valid_profile() {
    let a = spec(1, &[("no", LogicalType::Code)]);
    let b = spec(2, &[("no", LogicalType::Code)]);
    let missing = cfg(
        1,
        2,
        vec![ReconPass {
            id: PassId("p1".into()),
            kind: PassKind::Normalized,
            identity: true,
            keys: vec![key("no", "no")],
            profile: None,
            auto_confirm: None,
        }],
        Vec::new(),
    );
    assert_eq!(
        validate_config(&missing, &a, &b).err().map(|e| e.code),
        Some("VAL-3103")
    );
    let unknown = cfg(
        1,
        2,
        vec![ReconPass {
            id: PassId("p1".into()),
            kind: PassKind::Normalized,
            identity: true,
            keys: vec![key("no", "no")],
            profile: Some(acc_model::ProfileId("nope".into())),
            auto_confirm: None,
        }],
        Vec::new(),
    );
    assert_eq!(
        validate_config(&unknown, &a, &b).err().map(|e| e.code),
        Some("VAL-3103")
    );
    let ok = cfg(
        1,
        2,
        vec![ReconPass {
            id: PassId("p1".into()),
            kind: PassKind::Normalized,
            identity: true,
            keys: vec![key("no", "no")],
            profile: Some(acc_model::ProfileId("trim_case_nfc".into())),
            auto_confirm: None,
        }],
        Vec::new(),
    );
    assert!(validate_config(&ok, &a, &b).is_ok());
}

#[test]
fn compare_tolerance_must_match_column_type() {
    let a = spec(
        1,
        &[
            ("no", LogicalType::Code),
            ("amount", LogicalType::Decimal),
            ("ngay", LogicalType::Date),
        ],
    );
    let b = spec(
        2,
        &[
            ("no", LogicalType::Code),
            ("amount", LogicalType::Decimal),
            ("ngay", LogicalType::Date),
        ],
    );
    let base_pass = || pass("p1", PassKind::Exact, vec![key("no", "no")]);
    let amount_bad = cfg(
        1,
        2,
        vec![base_pass()],
        vec![ComparePair {
            a: "amount".into(),
            b: "amount".into(),
            tolerance: Default::default(),
            tolerance_days: 1,
        }],
    );
    assert_eq!(
        validate_config(&amount_bad, &a, &b).err().map(|e| e.code),
        Some("VAL-3103")
    );
    let date_bad = cfg(
        1,
        2,
        vec![base_pass()],
        vec![ComparePair {
            a: "ngay".into(),
            b: "ngay".into(),
            tolerance: "1".parse().unwrap_or_default(),
            tolerance_days: 0,
        }],
    );
    assert_eq!(
        validate_config(&date_bad, &a, &b).err().map(|e| e.code),
        Some("VAL-3103")
    );
    let amount_ok = cfg(
        1,
        2,
        vec![base_pass()],
        vec![ComparePair {
            a: "amount".into(),
            b: "amount".into(),
            tolerance: "0".parse().unwrap_or_default(),
            tolerance_days: 0,
        }],
    );
    assert!(validate_config(&amount_ok, &a, &b).is_ok());
}
