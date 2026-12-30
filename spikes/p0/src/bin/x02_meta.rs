use anyhow::{anyhow, Result};
use calamine::{open_workbook_auto, Reader, SheetVisible};
use quick_xml::events::Event;
use quick_xml::Reader as XmlReader;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::Read;

fn parse_sheet_meta(xml: &str) -> (Vec<u32>, Vec<u32>) {
    let mut hidden_rows = Vec::new();
    let mut hidden_cols = Vec::new();
    let mut r = XmlReader::from_str(xml);
    let mut buf = Vec::new();
    loop {
        match r.read_event_into(&mut buf) {
            Ok(Event::Empty(e)) | Ok(Event::Start(e)) => {
                if e.name().as_ref() == "row" {
                    let mut row = None; let mut hidden = false;
                    for a in e.attributes().flatten() {
                        match a.key.as_ref() {
                            "r" => row = a.value.parse::<u32>().ok(),
                            "hidden" => hidden = &*a.value == "1" || &*a.value == "true",
                            _ => {}
                        }
                    }
                    if hidden { if let Some(n) = row { hidden_rows.push(n); } }
                } else if e.name().as_ref() == "col" {
                    let mut min=None; let mut max=None; let mut hidden=false;
                    for a in e.attributes().flatten() {
                        match a.key.as_ref() {
                            "min" => min = a.value.parse::<u32>().ok(),
                            "max" => max = a.value.parse::<u32>().ok(),
                            "hidden" => hidden = &*a.value == "1" || &*a.value == "true",
                            _ => {}
                        }
                    }
                    if hidden { if let (Some(a), Some(b)) = (min,max) { for c in a..=b { hidden_cols.push(c); } } }
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    (hidden_rows, hidden_cols)
}

fn main() -> Result<()> {
    let path = std::env::args().nth(1).ok_or_else(|| anyhow!("usage"))?;
    let mut wb = open_workbook_auto(&path)?;
    let sheets: Vec<Value> = wb.sheets_metadata().iter().map(|s| json!({
        "name": s.name,
        "visible": match s.visible { SheetVisible::Visible => "Visible", SheetVisible::Hidden => "Hidden", SheetVisible::VeryHidden => "VeryHidden" },
    })).collect();
    let mut xml_meta = BTreeMap::new();
    if let Ok(file) = std::fs::File::open(&path) {
        if let Ok(mut zip) = zip::ZipArchive::new(file) {
            let mut wbxml = String::new();
            if let Ok(mut f) = zip.by_name("xl/workbook.xml") {
                f.read_to_string(&mut wbxml)?;
            }
            for (name, sheet) in wb.sheets_metadata().iter().enumerate() {
                let p = format!("xl/worksheets/sheet{}.xml", name + 1);
                if let Ok(mut f) = zip.by_name(&p) {
                    let mut s = String::new();
                    let _ = f.read_to_string(&mut s);
                    let (hr, hc) = parse_sheet_meta(&s);
                    xml_meta.insert(sheet.name.clone(), json!({"hidden_rows":hr,"hidden_cols":hc}));
                }
            }
            let _ = wbxml;
        }
    }
    let mut merges = Vec::new();
    let mut sheets_with_merges = serde_json::Map::new();
    if let Ok(mut x) = calamine::open_workbook::<calamine::Xlsx<_>, _>(&path) {
        for n in x.sheet_names() {
            if let Ok(m) = x.merge_cells_by_sheet_name(&n) {
                let arr: Vec<Value> = m.iter().map(|d| json!([d.start.0,d.start.1,d.end.0,d.end.1])).collect();
                if !arr.is_empty() {
                    merges.push((n.clone(), arr.clone()));
                }
                sheets_with_merges.insert(n, json!(arr));
            }
        }
    }
    // read values to ensure hidden rows still read
    let mut hidden_row_values = Vec::new();
    for name in wb.sheet_names() {
        let range = wb.worksheet_range(&name)?;
        if let Some(m) = xml_meta.get(&name) {
            let hr = m["hidden_rows"].as_array().cloned().unwrap_or_default();
            for h in hr {
                if let Some(rn) = h.as_u64() {
                    if rn >= 1 {
                        let idx = (rn - 1) as usize;
                        let row = range.rows().nth(idx);
                        if let Some(row) = row {
                            let vals: Vec<Value> = row.iter().map(|d| json!(format!("{:?}", d))).collect();
                            hidden_row_values.push(json!({"sheet":name,"row":rn,"values":vals}));
                        }
                    }
                }
            }
        }
    }
    println!("{}", serde_json::to_string_pretty(&json!({
        "file": path,
        "sheets": sheets,
        "xml_hidden": xml_meta,
        "merges": sheets_with_merges,
        "hidden_row_values_read": hidden_row_values,
    }))?);
    Ok(())
}
