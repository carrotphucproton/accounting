use acc_engine::normalize;
use acc_model::{InvalidReason, NormSpec, Normalized, RawValue, StepId};
use rust_decimal::Decimal;
use std::str::FromStr;

fn spec() -> NormSpec {
    NormSpec::default()
}

fn steps_have(steps: &[StepId], id: &str) -> bool {
    steps.iter().any(|s| s.0.as_ref() == id)
}

#[test]
fn t01_leading_zero_text_distinct_until_zero_strip() {
    let (a, _) = normalize(&RawValue::Text("007".into()), &spec());
    let (b, _) = normalize(&RawValue::Text("7".into()), &spec());
    assert_ne!(a, b);
    let strip = NormSpec {
        strip_leading_zeros: true,
        ..spec()
    };
    let (a, _) = normalize(&RawValue::Text("007".into()), &strip);
    let (b, _) = normalize(&RawValue::Text("7".into()), &strip);
    assert_eq!(a, b);
    assert_eq!(a, Normalized::Code("7".into()));
}

#[test]
fn t03_float_noise_rounds_to_decimal_and_adds_exactly() {
    let (noise, trace) = normalize(&RawValue::Number(0.30000000000000004), &spec());
    let expected = Normalized::Decimal(Decimal::from_str("0.3").unwrap_or_default());
    assert_eq!(noise, expected);
    assert!(steps_have(&trace.steps, "decimal-15sig"));
    let (one, _) = normalize(&RawValue::Number(0.1), &spec());
    let (two, _) = normalize(&RawValue::Number(0.2), &spec());
    let (Normalized::Decimal(one), Normalized::Decimal(two)) = (one, two) else {
        panic!("expected decimals");
    };
    let sum = one.checked_add(two).unwrap_or_default();
    let (three, _) = normalize(&RawValue::Number(0.3), &spec());
    assert_eq!(Normalized::Decimal(sum), three);
}

#[test]
fn t04_large_integer_precision_is_invalid() {
    let (value, trace) = normalize(&RawValue::Number(1.2345678901234568e16), &spec());
    assert_eq!(value, Normalized::Invalid(InvalidReason::PrecisionLost));
    assert!(steps_have(&trace.steps, "number-invalid"));
}

#[test]
fn t05_serial_dates_and_1904() {
    let date = |serial: f64| normalize(&RawValue::DateSerial(serial), &spec()).0;
    assert_eq!(
        date(59.0),
        Normalized::Date(chrono::NaiveDate::from_ymd_opt(1900, 2, 28).unwrap_or_default())
    );
    assert_eq!(date(60.0), Normalized::Invalid(InvalidReason::Series60));
    assert_eq!(
        date(61.0),
        Normalized::Date(chrono::NaiveDate::from_ymd_opt(1900, 3, 1).unwrap_or_default())
    );
    let spec1904 = NormSpec {
        profile: acc_model::ProfileId("date1904".into()),
        ..spec()
    };
    assert_eq!(
        normalize(&RawValue::DateSerial(0.0), &spec1904).0,
        Normalized::Date(chrono::NaiveDate::from_ymd_opt(1904, 1, 1).unwrap_or_default())
    );
}

#[test]
fn t06_text_date_needs_declared_pattern() {
    let (value, _) = normalize(&RawValue::Text("03/04/2026".into()), &spec());
    assert_eq!(value, Normalized::Invalid(InvalidReason::AmbiguousDate));
    let dm = NormSpec {
        date_pattern: Some("dd/MM/yyyy".into()),
        ..spec()
    };
    let (value, _) = normalize(&RawValue::Text("03/04/2026".into()), &dm);
    assert_eq!(
        value,
        Normalized::Date(chrono::NaiveDate::from_ymd_opt(2026, 4, 3).unwrap_or_default())
    );
    let md = NormSpec {
        date_pattern: Some("MM/dd/yyyy".into()),
        ..spec()
    };
    let (value, _) = normalize(&RawValue::Text("03/04/2026".into()), &md);
    assert_eq!(
        value,
        Normalized::Date(chrono::NaiveDate::from_ymd_opt(2026, 3, 4).unwrap_or_default())
    );
    let (value, _) = normalize(&RawValue::Text("31/02/2026".into()), &dm);
    assert_eq!(value, Normalized::Invalid(InvalidReason::NotParseable));
}

#[test]
fn t07_empty_and_whitespace_are_missing_with_distinct_traces() {
    let (a, ta) = normalize(&RawValue::Empty, &spec());
    let (b, tb) = normalize(&RawValue::Text("".into()), &spec());
    let (c, tc) = normalize(&RawValue::Text("   ".into()), &spec());
    assert_eq!(a, Normalized::Missing);
    assert_eq!(b, Normalized::Missing);
    assert_eq!(c, Normalized::Missing);
    let sa: Vec<_> = ta.steps.iter().map(|s| s.0.to_string()).collect();
    let sb: Vec<_> = tb.steps.iter().map(|s| s.0.to_string()).collect();
    let sc: Vec<_> = tc.steps.iter().map(|s| s.0.to_string()).collect();
    assert_ne!(sa, sb);
    assert_ne!(sb, sc);
    assert_ne!(sa, sc);
}

#[test]
fn t12_nfc_composed_and_decomposed_are_equal() {
    let composed = RawValue::Text("Hoà".into());
    let decomposed = RawValue::Text("Hoa\u{0300}".into());
    let (a, _) = normalize(&composed, &spec());
    let (b, _) = normalize(&decomposed, &spec());
    assert_eq!(a, b);
    assert_eq!(a, Normalized::Text("Hoà".into()));
    assert_eq!(composed, RawValue::Text("Hoà".into()));
}

#[test]
fn locale_and_formula_cases() {
    let (value, _) = normalize(&RawValue::Text("1.234.567,89".into()), &spec());
    assert_eq!(
        value,
        Normalized::Invalid(InvalidReason::AmbiguousSeparator)
    );
    let locale = NormSpec {
        decimal_separator: Some(','),
        grouping_separator: Some('.'),
        ..spec()
    };
    let (value, _) = normalize(&RawValue::Text("1.234.567,89".into()), &locale);
    assert_eq!(
        value,
        Normalized::Decimal(Decimal::from_str("1234567.89").unwrap_or_default())
    );
    let (value, _) = normalize(&RawValue::Error(acc_model::ExcelError::Div0), &spec());
    assert_eq!(value, Normalized::Invalid(InvalidReason::FormulaError));
}

#[test]
fn normalization_is_deterministic_and_idempotent_on_raw() {
    let raw = RawValue::Text(" Hoa\u{0300} ".into());
    let (first, trace1) = normalize(&raw, &spec());
    let (second, trace2) = normalize(&raw, &spec());
    assert_eq!(first, second);
    assert_eq!(trace1.steps, trace2.steps);
}

#[test]
fn nfc_mark_order_and_decomposed_vietnamese() {
    let (a, _) = normalize(&RawValue::Text("e\u{0302}\u{0323}".into()), &spec());
    let (b, _) = normalize(&RawValue::Text("ệ".into()), &spec());
    assert_eq!(a, b);
    let (a, _) = normalize(&RawValue::Text("a\u{0301}\u{0306}".into()), &spec());
    let (b, _) = normalize(&RawValue::Text("ắ".into()), &spec());
    assert_eq!(a, b);
    let (a, _) = normalize(&RawValue::Text("a\u{0302}\u{0309}n".into()), &spec());
    let (b, _) = normalize(&RawValue::Text("ẩn".into()), &spec());
    assert_eq!(a, b);
}

#[test]
fn code_profile_skips_date_and_separator_detection() {
    let code = NormSpec {
        profile: acc_model::ProfileId("code".into()),
        ..spec()
    };
    for raw in ["2026/03-01", "1.234", "12-34-56"] {
        let (value, _) = normalize(&RawValue::Text(raw.into()), &code);
        assert_eq!(value, Normalized::Code(raw.into()));
    }
    let strip = NormSpec {
        strip_leading_zeros: true,
        ..spec()
    };
    let (value, _) = normalize(&RawValue::Text("1.234".into()), &strip);
    assert_eq!(value, Normalized::Code("1.234".into()));
}

#[test]
fn number_in_code_column_is_code() {
    let code = NormSpec {
        profile: acc_model::ProfileId("code".into()),
        ..spec()
    };
    let (value, _) = normalize(&RawValue::Number(7.0), &code);
    assert_eq!(value, Normalized::Code("7".into()));
}

#[test]
fn short_chrono_patterns_and_year_y() {
    let dm = NormSpec {
        date_pattern: Some("d/M/yyyy".into()),
        ..spec()
    };
    assert_eq!(
        normalize(&RawValue::Text("3/4/2026".into()), &dm).0,
        Normalized::Date(chrono::NaiveDate::from_ymd_opt(2026, 4, 3).unwrap_or_default())
    );
    let dmy = NormSpec {
        date_pattern: Some("dd/MM/yy".into()),
        ..spec()
    };
    assert_eq!(
        normalize(&RawValue::Text("03/04/26".into()), &dmy).0,
        Normalized::Date(chrono::NaiveDate::from_ymd_opt(2026, 4, 3).unwrap_or_default())
    );
}

#[test]
fn rounded_value_reaching_1e15_is_precision_lost() {
    let (value, _) = normalize(&RawValue::Number(999_999_999_999_999.9), &spec());
    assert_eq!(value, Normalized::Invalid(InvalidReason::PrecisionLost));
}
