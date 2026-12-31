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
