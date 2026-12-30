use rust_decimal::Decimal;
use serde_json::Value;
use std::str::FromStr;

fn round_sig15(v: f64) -> Result<Decimal, String> {
    if !v.is_finite() { return Err("non-finite".into()); }
    if v == 0.0 { return Ok(Decimal::ZERO); }
    let raw = format!("{:.14e}", v);
    let (mant, exp) = raw.split_once('e').ok_or("format")?;
    let mant = mant.trim_end_matches('0').trim_end_matches('.');
    let trimmed = format!("{mant}e{exp}");
    Decimal::from_scientific(&trimmed).map(|d| d.normalize()).map_err(|e| format!("{e}"))
}

fn sig_digits(s: &str) -> usize {
    let t = s.trim_start_matches('-');
    let t = if let Some((a,b)) = t.split_once('e') {
        let digits: String = a.chars().filter(|c| c.is_ascii_digit()).collect();
        let _ = b;
        digits.trim_start_matches('0').to_string()
    } else {
        t.trim_start_matches('0').replace('.', "").trim_start_matches('0').to_string()
    };
    if t.is_empty() { 1 } else { t.len() }
}

fn norm_dec(s: &str) -> String {
    let neg = s.starts_with('-');
    let t = s.trim_start_matches('-');
    let t = if let Some((a,b)) = t.split_once('.') {
        let a2 = format!("{}{}", a, b.trim_end_matches('0'));
        let trimmed = a2.trim_end_matches('0').to_string();
        if trimmed.is_empty() { "0".into() } else { trimmed }
    } else { t.trim_end_matches('0').to_string() };
    let t = if t.is_empty() { "0".to_string() } else { t };
    if neg && t != "0" { format!("-{t}") } else { t }
}

fn main() {
    let mut vals: Vec<f64> = vec![
        0.1, 0.2, 0.30000000000000004, 0.3, -0.0, 0.0,
        123456789012345.0, 1234567890123456.0, 1234567890123456.7,
        999999999999999.5, 9999999999999999.0, 671487000.0, 399382000.0,
        1e-10, 1e-15, 1e20, 1e28, 1e29, 1.7976931348623157e308,
        -123.45, 12345678901234567890.0,
    ];
    for path in std::env::args().skip(1) {
        let Ok(txt) = std::fs::read_to_string(&path) else { continue };
        let Ok(j) = Value::from_str(&txt) else { continue };
        if let Some(cells) = j.get("cells").and_then(|c| c.as_object()) {
            for c in cells.values() {
                if c.get("kind").and_then(|k| k.as_str()) == Some("Float") {
                    if let Some(v) = c.get("value").and_then(|v| v.as_f64()) { vals.push(v); }
                }
            }
        }
    }
    let (mut ok, mut flagged_precision, mut out_of_range, mut mismatch) = (0usize,0usize,0usize,0usize);
    let mut seen = std::collections::BTreeSet::new();
    for v in vals {
        if !seen.insert(v.to_bits()) { continue; }
        match round_sig15(v) {
            Ok(d) => {
                let got = d.to_string();
                let shortest = v.to_string();
                let sig = sig_digits(&shortest);
                let expected = if sig <= 15 { norm_dec(&shortest) } else { norm_dec(&got) };
                let back: Option<f64> = got.parse().ok();
                let rt = back.map(|b| b.to_bits() == v.to_bits() || (b == 0.0 && v == 0.0)).unwrap_or(false) || sig > 15;
                if norm_dec(&got) == expected && rt {
                    if sig <= 15 { ok += 1; } else { flagged_precision += 1; println!("PRECISION v={v} -> {got}"); }
                } else { mismatch += 1; println!("MISMATCH v={v} got={got} expected={expected} back={back:?}"); }
            }
            Err(e) => { out_of_range += 1; println!("RANGE v={v} err={e}"); }
        }
    }
    println!("summary: ok={ok} precision_flagged={flagged_precision} out_of_range={out_of_range} mismatch={mismatch}");
    println!("ties: 2.5->{:.0} 3.5->{:.0} 1.25->{:.1} 1.235->{:.2}", 2.5, 3.5, 1.25, 1.235);
}
