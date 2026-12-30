use crate::nfc_table::{CCC_MAP, NFC_PAIRS, NFD_MAP};
use acc_model::{InvalidReason, NormSpec, Normalized, RawValue, StepId, Trace};
use chrono::{NaiveDate, NaiveDateTime};
use rust_decimal::Decimal;
use std::str::FromStr;

fn step(steps: &mut Vec<StepId>, id: &str) {
    steps.push(StepId(id.into()));
}

fn combining_class(ch: char) -> u8 {
    CCC_MAP
        .iter()
        .find_map(|(c, class)| (*c == ch).then_some(*class))
        .unwrap_or(0)
}

fn permutations(chars: &[char]) -> Vec<Vec<char>> {
    if chars.is_empty() {
        return vec![Vec::new()];
    }
    let mut out = Vec::new();
    for (idx, ch) in chars.iter().enumerate() {
        let mut rest = chars.to_vec();
        rest.remove(idx);
        for mut perm in permutations(&rest) {
            let mut item = vec![*ch];
            item.append(&mut perm);
            out.push(item);
        }
    }
    out
}

fn composition_for(base: char, marks: &[char]) -> Option<(char, usize)> {
    if marks.is_empty() {
        return None;
    }
    let perms = permutations(marks);
    let mut best: Option<(char, usize)> = None;
    for perm in perms {
        let mut seq = vec![base];
        seq.extend(perm.iter().copied());
        for (composed, decomposition) in NFC_PAIRS {
            let decomp: Vec<char> = decomposition.chars().collect();
            if decomp == seq {
                let n = seq.len() - 1;
                if best.is_none_or(|(_, best_n)| n > best_n) {
                    best = Some((*composed, n));
                }
            }
        }
    }
    best
}

fn nfc(input: &str) -> String {
    let mut decomposed = String::with_capacity(input.len());
    for ch in input.chars() {
        if let Some((_, replacement)) = NFD_MAP.iter().find(|(c, _)| *c == ch) {
            decomposed.push_str(replacement);
        } else {
            decomposed.push(ch);
        }
    }
    let chars: Vec<char> = decomposed.chars().collect();
    let mut out = String::with_capacity(decomposed.len());
    let mut i = 0usize;
    while i < chars.len() {
        let base = *chars.get(i).unwrap_or(&' ');
        let mut marks = Vec::new();
        let mut j = i + 1;
        while j < chars.len() && marks.len() < 4 {
            let Some(next) = chars.get(j) else {
                break;
            };
            if combining_class(*next) == 0 {
                break;
            }
            marks.push(*next);
            j += 1;
        }
        if let Some((composed, consumed)) = composition_for(base, &marks) {
            out.push(composed);
            i += 1 + consumed;
        } else {
            out.push(base);
            i += 1;
        }
    }
    out
}

fn looks_like_date(text: &str) -> bool {
    let parts: Vec<&str> = text.split(['/', '-', '.']).collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
}

fn looks_numeric_with_separators(text: &str) -> bool {
    text.contains(['.', ','])
        && text
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == ',' || c == '-' || c == '+')
}

fn chrono_pattern(pattern: &str) -> String {
    let mut out = String::new();
    let mut rest = pattern;
    while !rest.is_empty() {
        if let Some(prefix) = ["yyyy", "yy", "dd", "MM", "HH", "mm", "ss", "d", "M"]
            .iter()
            .find(|token| rest.starts_with(**token))
        {
            let mapped = match *prefix {
                "yyyy" => "%Y",
                "yy" => "%y",
                "dd" => "%d",
                "MM" => "%m",
                "d" => "%-d",
                "M" => "%-m",
                "HH" => "%H",
                "mm" => "%M",
                "ss" => "%S",
                _ => "",
            };
            out.push_str(mapped);
            rest = rest.get(prefix.len()..).unwrap_or("");
        } else if let Some(ch) = rest.chars().next() {
            out.push(ch);
            rest = rest.get(ch.len_utf8()..).unwrap_or("");
        } else {
            break;
        }
    }
    out
}

fn parse_decimal_locale(text: &str, spec: &NormSpec) -> Result<Decimal, InvalidReason> {
    let Some(decimal_sep) = spec.decimal_separator else {
        return Err(InvalidReason::AmbiguousSeparator);
    };
    let mut cleaned = String::new();
    for ch in text.chars() {
        if Some(ch) == spec.grouping_separator {
            continue;
        }
        if ch == decimal_sep {
            if cleaned.contains('.') {
                return Err(InvalidReason::NotParseable);
            }
            cleaned.push('.');
        } else if ch.is_ascii_digit() {
            cleaned.push(ch);
        } else if ch == '-' || ch == '+' {
            if !cleaned.is_empty() {
                return Err(InvalidReason::NotParseable);
            }
            cleaned.push(ch);
        } else {
            return Err(InvalidReason::NotParseable);
        }
    }
    Decimal::from_str(&cleaned).map_err(|_| InvalidReason::NotParseable)
}

fn code_value(text: &str, strip_zeros: bool) -> Normalized {
    let value = if strip_zeros {
        let trimmed = text.trim_start_matches('0');
        if trimmed.is_empty() {
            "0".to_string()
        } else {
            trimmed.to_string()
        }
    } else {
        text.to_string()
    };
    Normalized::Code(value.into_boxed_str())
}

fn civil_from_days(z: i64) -> Option<NaiveDate> {
    let z = z.checked_add(719_468)?;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = u32::try_from(z - era * 146_097).ok()?;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = i64::from(yoe) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    NaiveDate::from_ymd_opt(i32::try_from(year).ok()?, m, d)
}

fn serial_to_date(serial: f64, is_1904: bool) -> Result<NaiveDate, InvalidReason> {
    if !serial.is_finite() || serial < 0.0 {
        return Err(InvalidReason::OutOfRange);
    }
    let whole = serial.floor();
    let text = format!("{whole}");
    let whole: i64 = text.parse().map_err(|_| InvalidReason::OutOfRange)?;
    if is_1904 {
        return civil_from_days(whole - 24_107).ok_or(InvalidReason::OutOfRange);
    }
    if whole == 60 {
        return Err(InvalidReason::Series60);
    }
    if whole == 0 {
        return Err(InvalidReason::OutOfRange);
    }
    let days = if whole < 60 {
        whole - 25_569 + 1
    } else {
        whole - 25_569
    };
    civil_from_days(days).ok_or(InvalidReason::OutOfRange)
}

fn number_to_decimal(value: f64) -> Result<Decimal, InvalidReason> {
    if !value.is_finite() {
        return Err(InvalidReason::OutOfRange);
    }
    if value.abs() >= 1.0e15 {
        return Err(InvalidReason::PrecisionLost);
    }
    let scientific = format!("{value:.14e}");
    let amount = Decimal::from_scientific(&scientific).map_err(|_| InvalidReason::PrecisionLost)?;
    if amount.abs() >= Decimal::from(1_000_000_000_000_000u64) {
        return Err(InvalidReason::PrecisionLost);
    }
    Ok(amount)
}

/// Normalize one raw value according to a declared norm spec.
#[must_use]
pub fn normalize(v: &RawValue, spec: &NormSpec) -> (Normalized, Trace) {
    let mut steps = Vec::new();
    let is_code = spec.profile.0.as_ref() == "code" || spec.strip_leading_zeros;
    let result = match v {
        RawValue::Empty => {
            step(&mut steps, "empty-cell");
            Normalized::Missing
        }
        RawValue::Text(s) => {
            if s.is_empty() {
                step(&mut steps, "empty-text");
                Normalized::Missing
            } else if s.trim().is_empty() {
                step(&mut steps, "whitespace-only");
                Normalized::Missing
            } else {
                let trimmed = s.trim();
                let normalized_text = nfc(trimmed);
                step(&mut steps, "trim");
                step(&mut steps, "nfc");
                if is_code {
                    step(&mut steps, "code");
                    if spec.strip_leading_zeros {
                        step(&mut steps, "strip-leading-zeros");
                    }
                    code_value(&normalized_text, spec.strip_leading_zeros)
                } else if let Some(pattern) = spec.date_pattern.as_deref() {
                    let chrono_pattern = chrono_pattern(pattern);
                    match NaiveDate::parse_from_str(&normalized_text, &chrono_pattern) {
                        Ok(date) => {
                            step(&mut steps, "parse-date");
                            Normalized::Date(date)
                        }
                        Err(_) => {
                            step(&mut steps, "date-invalid");
                            Normalized::Invalid(InvalidReason::NotParseable)
                        }
                    }
                } else if looks_like_date(&normalized_text) {
                    step(&mut steps, "date-ambiguous");
                    Normalized::Invalid(InvalidReason::AmbiguousDate)
                } else if spec.decimal_separator.is_some()
                    && normalized_text
                        .chars()
                        .all(|c| c.is_ascii_digit() || c == '.' || c == ',' || c == '-' || c == '+')
                {
                    match parse_decimal_locale(&normalized_text, spec) {
                        Ok(amount) => {
                            step(&mut steps, "parse-decimal");
                            if let Some(currency) = &spec.currency {
                                Normalized::Money {
                                    amount,
                                    currency: Some(currency.clone()),
                                }
                            } else {
                                Normalized::Decimal(amount)
                            }
                        }
                        Err(reason) => {
                            step(&mut steps, "decimal-invalid");
                            Normalized::Invalid(reason)
                        }
                    }
                } else if looks_numeric_with_separators(&normalized_text) {
                    step(&mut steps, "decimal-ambiguous");
                    Normalized::Invalid(InvalidReason::AmbiguousSeparator)
                } else {
                    Normalized::Text(normalized_text.into_boxed_str())
                }
            }
        }
        RawValue::Number(n) => {
            if is_code {
                step(&mut steps, "code");
                if spec.strip_leading_zeros {
                    step(&mut steps, "strip-leading-zeros");
                }
                code_value(&n.to_string(), spec.strip_leading_zeros)
            } else {
                match number_to_decimal(*n) {
                    Ok(amount) => {
                        step(&mut steps, "decimal-15sig");
                        if spec.profile.0.as_ref() == "integer" {
                            let text = format!("{n}");
                            match text.parse::<i64>() {
                                Ok(integer) => {
                                    step(&mut steps, "integer");
                                    Normalized::Integer(integer)
                                }
                                Err(_) => Normalized::Invalid(InvalidReason::NotParseable),
                            }
                        } else if let Some(currency) = &spec.currency {
                            Normalized::Money {
                                amount,
                                currency: Some(currency.clone()),
                            }
                        } else {
                            Normalized::Decimal(amount)
                        }
                    }
                    Err(reason) => {
                        step(&mut steps, "number-invalid");
                        Normalized::Invalid(reason)
                    }
                }
            }
        }
        RawValue::Bool(b) => {
            step(&mut steps, "bool");
            Normalized::Bool(*b)
        }
        RawValue::DateSerial(serial) => {
            let is_1904 = spec.profile.0.contains("1904");
            match serial_to_date(*serial, is_1904) {
                Ok(date) => {
                    step(&mut steps, "excel-serial");
                    Normalized::Date(date)
                }
                Err(reason) => {
                    step(&mut steps, "date-invalid");
                    Normalized::Invalid(reason)
                }
            }
        }
        RawValue::IsoDateTime(s) => {
            if let Ok(dt) = NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S") {
                step(&mut steps, "iso-datetime");
                Normalized::DateTime(dt)
            } else if let Ok(date) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
                step(&mut steps, "iso-date");
                Normalized::Date(date)
            } else {
                step(&mut steps, "iso-invalid");
                Normalized::Invalid(InvalidReason::NotParseable)
            }
        }
        RawValue::Error(_) => {
            step(&mut steps, "formula-error");
            Normalized::Invalid(InvalidReason::FormulaError)
        }
        RawValue::Unknown(_) => {
            step(&mut steps, "unknown");
            Normalized::Invalid(InvalidReason::NotParseable)
        }
    };
    (
        result,
        Trace {
            profile: spec.profile.clone(),
            profile_version: spec.profile_version,
            steps,
        },
    )
}
