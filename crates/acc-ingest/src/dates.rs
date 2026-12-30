//! Excel serial date conversion from the raw serial number.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateParts {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

fn civil_from_days(z: i64) -> Result<DateParts, &'static str> {
    let z = z.checked_add(719_468).ok_or("invalid serial")?;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = u64::try_from(z - era * 146_097).map_err(|_| "invalid serial")?;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = i64::try_from(yoe).map_err(|_| "invalid serial")? + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = u32::try_from(doy - (153 * mp + 2) / 5 + 1).map_err(|_| "invalid serial")?;
    let m = u32::try_from(if mp < 10 { mp + 3 } else { mp - 9 }).map_err(|_| "invalid serial")?;
    let year = y + i64::from(m <= 2);
    Ok(DateParts {
        year: i32::try_from(year).map_err(|_| "invalid serial")?,
        month: m,
        day: d,
    })
}

/// Convert a raw Excel serial to a date. Serial 60 in the 1900 system is
/// Excel's non-existent 29/02/1900 and is Invalid.
pub fn serial_to_date(serial: f64, is_1904: bool) -> Result<DateParts, &'static str> {
    if !serial.is_finite() || serial < 0.0 {
        return Err("invalid serial");
    }
    let whole = serial
        .floor()
        .to_string()
        .parse::<i64>()
        .map_err(|_| "invalid serial")?;
    if is_1904 {
        return civil_from_days(whole - 24_107);
    }
    if whole == 60 {
        return Err("serial 60 does not exist in the 1900 date system");
    }
    if whole == 0 {
        return Err("serial 0 has no unambiguous date");
    }
    let days = if whole < 60 {
        whole - 25_569 + 1
    } else {
        whole - 25_569
    };
    civil_from_days(days)
}
