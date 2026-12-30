use anyhow::Result;
use calamine::{open_workbook_auto, Data, Reader};
use rust_decimal::Decimal;
use std::time::Instant;

enum Col {
    Text(Vec<u32>, Vec<String>),
    Money(Vec<Option<Decimal>>),
    Int(Vec<i64>),
    Mixed(Vec<u8>),
}

fn rss_kb() -> u64 {
    std::fs::read_to_string("/proc/self/status").ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("VmHWM:")).map(|l| l.to_string()))
        .and_then(|l| l.split_whitespace().nth(1).and_then(|v| v.parse().ok()))
        .unwrap_or(0)
}

fn main() -> Result<()> {
    let path = std::env::args().nth(1).expect("path");
    let t0 = Instant::now();
    let mut wb = open_workbook_auto(&path)?;
    let names = wb.sheet_names();
    let range = wb.worksheet_range(&names[0])?;
    let parse_ms = t0.elapsed().as_millis();
    let rss_after_parse = rss_kb();
    let rows = range.height();
    let cols = range.width();
    let t1 = Instant::now();
    let mut built: Vec<Col> = Vec::with_capacity(cols);
    for c in 0..cols {
        let mut all_num = true;
        let mut all_int = true;
        for r in 0..rows {
            match range.get((r, c)) {
                Some(Data::Int(_)) => {}
                Some(Data::Float(_)) => all_int = false,
                _ => { all_num = false; all_int = false; }
            }
        }
        if all_int {
            let mut v = Vec::with_capacity(rows);
            for r in 0..rows {
                match range.get((r, c)) { Some(Data::Int(x)) => v.push(*x), _ => v.push(0) }
            }
            built.push(Col::Int(v));
        } else if all_num {
            let mut v = Vec::with_capacity(rows);
            for r in 0..rows {
                match range.get((r, c)) {
                    Some(Data::Int(x)) => v.push(Some(Decimal::from(*x))),
                    Some(Data::Float(x)) => {
                        let raw = format!("{:.14e}", x);
                        let (m, e) = raw.split_once('e').unwrap_or((&raw, "0"));
                        let m = m.trim_end_matches('0').trim_end_matches('.');
                        v.push(Decimal::from_scientific(&format!("{m}e{e}")).ok());
                    }
                    _ => v.push(None),
                }
            }
            built.push(Col::Money(v));
        } else {
            let mut strings: Vec<String> = Vec::new();
            let mut map: std::collections::HashMap<String, u32> = std::collections::HashMap::new();
            let mut idx: Vec<u32> = Vec::with_capacity(rows);
            for r in 0..rows {
                match range.get((r, c)) {
                    Some(Data::String(s)) => {
                        let i = match map.get(s) {
                            Some(&i) => i,
                            None => {
                                let i = strings.len() as u32;
                                strings.push(s.clone());
                                map.insert(s.clone(), i);
                                i
                            }
                        };
                        idx.push(i);
                    }
                    _ => idx.push(u32::MAX),
                }
            }
            built.push(Col::Text(idx, strings));
        }
    }
    let build_ms = t1.elapsed().as_millis();
    let rss_after_build = rss_kb();
    let mut checksum = 0usize;
    for col in &built {
        match col {
            Col::Text(v, s) => checksum += v.len() + s.len(),
            Col::Money(v) => checksum += v.len(),
            Col::Int(v) => checksum += v.len(),
            Col::Mixed(v) => checksum += v.len(),
        }
    }
    let total_cells = rows * cols;
    println!("file={path} rows={rows} cols={cols} cells={total_cells} parse_ms={parse_ms} build_ms={build_ms} total_ms={} rss_after_parse_mb={:.1} rss_after_build_mb={:.1} checksum={checksum}",
        t0.elapsed().as_millis(), rss_after_parse as f64/1024.0, rss_after_build as f64/1024.0);
    Ok(())
}
