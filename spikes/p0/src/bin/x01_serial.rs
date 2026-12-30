use anyhow::{anyhow, Result};

#[derive(Debug, PartialEq, Eq)]
struct DateParts { year: i32, month: u32, day: u32 }

fn civil_from_days(z: i64) -> DateParts {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    DateParts { year: (y + if m <= 2 { 1 } else { 0 }) as i32, month: m, day: d }
}

/// Convert a raw Excel serial number (taken from the cell's numeric value,
/// not calamine's DateTime wrapper) to a calendar date.
/// Serial 60 in the 1900 system is Excel's non-existent 29/02/1900 and is Invalid.
fn serial_to_date(serial: f64, is_1904: bool) -> Result<DateParts> {
    if !serial.is_finite() || serial < 0.0 {
        return Err(anyhow!("invalid serial"));
    }
    let whole = serial.floor() as i64;
    if is_1904 {
        return Ok(civil_from_days(whole - 24107));
    }
    if whole == 60 {
        return Err(anyhow!("serial 60 does not exist in the 1900 date system"));
    }
    if whole == 0 {
        return Err(anyhow!("serial 0 has no unambiguous date in 1900 system"));
    }
    let days = if whole < 60 { whole - 25569 + 1 } else { whole - 25569 };
    Ok(civil_from_days(days))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serial_59_is_feb_28_1900() {
        assert_eq!(serial_to_date(59.0, false).unwrap(), DateParts { year: 1900, month: 2, day: 28 });
    }

    #[test]
    fn serial_60_is_invalid_1900_system() {
        assert!(serial_to_date(60.0, false).is_err());
    }

    #[test]
    fn serial_61_is_mar_1_1900() {
        assert_eq!(serial_to_date(61.0, false).unwrap(), DateParts { year: 1900, month: 3, day: 1 });
    }

    #[test]
    fn serial_1_is_jan_1_1900() {
        assert_eq!(serial_to_date(1.0, false).unwrap(), DateParts { year: 1900, month: 1, day: 1 });
    }

    #[test]
    fn serial_1904_epoch_and_sample() {
        assert_eq!(serial_to_date(0.0, true).unwrap(), DateParts { year: 1904, month: 1, day: 1 });
        assert_eq!(serial_to_date(44623.0, true).unwrap(), DateParts { year: 2026, month: 3, day: 4 });
    }

    #[test]
    fn serial_1900_2026_roundtrip() {
        assert_eq!(serial_to_date(46063.0, false).unwrap(), DateParts { year: 2026, month: 2, day: 10 });
    }

    #[test]
    fn fractional_serial_uses_date_part() {
        assert_eq!(serial_to_date(46063.75, false).unwrap(), DateParts { year: 2026, month: 2, day: 10 });
    }
}

fn main() -> Result<()> {
    for (serial, is_1904) in [(59.0, false), (60.0, false), (61.0, false), (44623.0, true)] {
        match serial_to_date(serial, is_1904) {
            Ok(d) => println!("serial={serial} is_1904={is_1904} -> {:04}-{:02}-{:02}", d.year, d.month, d.day),
            Err(e) => println!("serial={serial} is_1904={is_1904} -> Invalid ({e})"),
        }
    }
    Ok(())
}
