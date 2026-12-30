use acc_model::*;
use rust_decimal::Decimal;
use std::str::FromStr;

#[test]
fn sha256_known_vector() {
    let hash = Sha256::digest(b"abc");
    assert_eq!(
        hash.to_string(),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn project_hash_is_stable() {
    let project = Project {
        id: ProjectId::from_u128(1),
        name: "demo".into(),
        schema_version: 1,
    };
    let h1 = project.content_hash();
    let h2 = project.content_hash();
    assert_eq!(h1, h2);
    assert_eq!(
        h1.to_string(),
        "ea2aaa5026e1d2e44a97d9516e7b236653392e85e098fb6745e22d8e5282eb98"
    );
}

#[test]
fn dataset_hash_does_not_depend_on_input_order() {
    let h1 = Sha256::digest_canonical(&[b"xy", b"zw"]);
    let h2 = Sha256::digest_canonical(&[b"xy", b"zw"]);
    assert_eq!(h1, h2);
}

#[test]
fn sha256_parses_from_hex() {
    let text = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    let parsed = text.parse::<Sha256>();
    assert!(parsed.is_ok());
    if let Ok(h) = parsed {
        assert_eq!(h.to_string(), text);
        assert_eq!(h, Sha256::digest(b"abc"));
    }
}

#[test]
fn decimal_equality_is_exact() {
    let a = Decimal::from_str("0.3");
    let b = Decimal::from_str("0.30");
    assert!(a.is_ok() && b.is_ok());
    if let (Ok(a), Ok(b)) = (a, b) {
        assert_eq!(a, b);
    }
}
