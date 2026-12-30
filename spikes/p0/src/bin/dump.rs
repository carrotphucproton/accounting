use anyhow::{anyhow, Context, Result};
use calamine::{open_workbook_auto, Data, Reader, SheetVisible};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::Path;

fn data_json(d: &Data) -> Value {
    match d {
        Data::Empty => json!({"kind":"Empty"}),
        Data::Int(v) => json!({"kind":"Int","value":v}),
        Data::Float(v) => json!({"kind":"Float","value": v}),
        Data::String(s) => json!({"kind":"String","value":s}),
        Data::Bool(b) => json!({"kind":"Bool","value":b}),
        Data::DateTime(dt) => {
            let (y, mo, da, h, mi, s, ms) = dt.to_ymd_hms_milli();
            json!({"kind":"DateTime","serial":dt.as_f64(),"ymdhm":[y,mo,da,h,mi,s,ms],"is_datetime": dt.is_datetime(), "is_duration": dt.is_duration()})
        }
        Data::DateTimeIso(s) => json!({"kind":"DateTimeIso","value":s}),
        Data::DurationIso(s) => json!({"kind":"DurationIso","value":s}),
        Data::Error(e) => json!({"kind":"Error","value":format!("{:?}",e)}),
    }
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let path = args.get(1).ok_or_else(|| anyhow!("usage: dump <file>"))?;
    let p = Path::new(path);
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let mut wb = open_workbook_auto(p).with_context(|| format!("open {path}"))?;
    let sheets: Vec<Value> = wb.sheets_metadata().iter().map(|s| json!({
        "name": s.name,
        "visible": match s.visible { SheetVisible::Visible => "Visible", SheetVisible::Hidden => "Hidden", SheetVisible::VeryHidden => "VeryHidden" },
        "typ": format!("{:?}", s.typ),
    })).collect();

    let mut out = Map::new();
    out.insert("file".into(), json!(path));
    out.insert("sheets".into(), json!(sheets));

    let mut cells = Map::new();
    let mut formulas = Map::new();
    let mut merges = Map::new();
    let mut styles = Map::new();
    let mut ranges = Map::new();
    let mut has1904 = Value::Null;

    match ext.as_str() {
        "xlsx" | "xlsm" => {
            let mut x: calamine::Xlsx<_> = calamine::open_workbook(p)?;
            has1904 = json!(x.has_1904_epoch());
            for name in x.sheet_names() {
                if let Ok(m) = x.merge_cells_by_sheet_name(&name) {
                    merges.insert(name.clone(), json!(m.iter().map(|d| json!([d.start.0,d.start.1,d.end.0,d.end.1])).collect::<Vec<_>>()));
                }
                if let Ok(sr) = x.worksheet_style(&name) {
                    let mut sm = Map::new();
                    for (r,c,st) in sr.cells() {
                        if let Some(nf) = &st.number_format {
                            sm.insert(format!("{r}:{c}"), json!({"code":nf.format_code,"id":nf.format_id}));
                        }
                    }
                    styles.insert(name.clone(), Value::Object(sm));
                }
            }
        }
        "xls" => {
            let x: calamine::Xls<_> = calamine::open_workbook(p)?;
            has1904 = json!(x.has_1904_epoch());
        }
        _ => {}
    }
    out.insert("has1904".into(), has1904);

    for name in wb.sheet_names() {
        let range = wb.worksheet_range(&name)?;
        ranges.insert(name.clone(), json!({
            "start":[range.start().map(|p| p.0), range.start().map(|p| p.1)],
            "end":[range.end().map(|p| p.0), range.end().map(|p| p.1)],
            "height": range.height(), "width": range.width(),
        }));
        let (sr0, sc0) = range.start().map(|p| (p.0, p.1)).unwrap_or((0, 0));
        for (r, c, d) in range.used_cells() {
            cells.insert(format!("{name}!{}:{}", r + sr0 as usize, c + sc0 as usize), data_json(d));
        }
        if let Ok(fr) = wb.worksheet_formula(&name) {
            let (fr0, fc0) = fr.start().map(|p| (p.0, p.1)).unwrap_or((0, 0));
            for (r, c, f) in fr.used_cells() {
                if !f.is_empty() {
                    formulas.insert(format!("{name}!{}:{}", r + fr0 as usize, c + fc0 as usize), json!(f));
                }
            }
        }
    }
    out.insert("ranges".into(), Value::Object(ranges));
    out.insert("cells".into(), Value::Object(cells));
    out.insert("formulas".into(), Value::Object(formulas));
    out.insert("merges".into(), Value::Object(merges));
    out.insert("styles".into(), Value::Object(styles));

    println!("{}", serde_json::to_string(&Value::Object(out))?);
    Ok(())
}
