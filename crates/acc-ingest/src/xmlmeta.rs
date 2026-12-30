use crate::error::IngestError;
use quick_xml::Reader as XmlReader;
use quick_xml::events::Event;
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Read};

pub const MAX_META_XML_BYTES: u64 = 16 * 1024 * 1024;
pub const MAX_SHEET_XML_SCAN_BYTES: u64 = 500 * 1024 * 1024;
pub const MAX_HIDDEN_ROWS: usize = 1_048_576;
pub const MAX_HIDDEN_COLS: usize = 16_384;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HiddenMeta {
    pub hidden_rows: Vec<u32>,
    pub hidden_cols: Vec<u16>,
}

#[derive(Clone, Debug)]
pub struct WorkbookMeta {
    paths: BTreeMap<String, String>,
}

impl WorkbookMeta {
    /// Build sheet-name -> sheet XML path map from an already-open archive.
    pub fn from_zip(zip: &mut zip::ZipArchive<File>) -> Result<Self, IngestError> {
        let workbook = read_zip_text_limited(zip, "xl/workbook.xml", MAX_META_XML_BYTES)?;
        let rels = read_zip_text_limited(zip, "xl/_rels/workbook.xml.rels", MAX_META_XML_BYTES)
            .unwrap_or_default();
        let rel_map = parse_rels(&rels)?;
        let mut paths = BTreeMap::new();
        let mut reader = XmlReader::from_str(&workbook);
        let mut buf = Vec::new();
        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(e)) | Ok(Event::Empty(e)) if e.name().as_ref() == "sheet" => {
                    let mut name = None;
                    let mut rid = None;
                    for attr in e.attributes().flatten() {
                        let value = attr
                            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                            .map_err(|err| {
                                IngestError::TruncatedOrCorrupt(format!("workbook attr: {err}"))
                            })?
                            .into_owned();
                        let key = attr.key.as_ref();
                        if key == "name" {
                            name = Some(value);
                        } else if key == "id" || key.ends_with(":id") {
                            rid = Some(value);
                        }
                    }
                    if let (Some(name), Some(rid)) = (name, rid)
                        && let Some(target) = rel_map.get(&rid)
                    {
                        let normalized = if let Some(stripped) = target.strip_prefix('/') {
                            stripped.to_string()
                        } else if target.starts_with("xl/") {
                            target.clone()
                        } else {
                            format!("xl/{target}")
                        };
                        paths.insert(name, normalized);
                    }
                }
                Ok(Event::Eof) => break,
                Err(e) => {
                    return Err(IngestError::TruncatedOrCorrupt(format!(
                        "workbook xml: {e}"
                    )));
                }
                _ => {}
            }
            buf.clear();
        }
        Ok(Self { paths })
    }

    /// Scan one sheet XML for hidden rows/columns using the same open archive.
    /// A missing relationship is an error; there is no index-based fallback.
    pub fn hidden_meta(
        &self,
        zip: &mut zip::ZipArchive<File>,
        sheet: &str,
    ) -> Result<HiddenMeta, IngestError> {
        let Some(sheet_path) = self.paths.get(sheet) else {
            return Err(IngestError::TruncatedOrCorrupt(format!(
                "sheet relationship missing for {sheet}"
            )));
        };
        let entry = zip.by_name(sheet_path).map_err(|e| {
            IngestError::TruncatedOrCorrupt(format!("sheet entry {sheet_path}: {e}"))
        })?;
        parse_hidden_xml(BufReader::new(entry.take(MAX_SHEET_XML_SCAN_BYTES + 1)))
    }
}

fn read_zip_text_limited(
    zip: &mut zip::ZipArchive<File>,
    name: &str,
    cap: u64,
) -> Result<String, IngestError> {
    let entry = zip
        .by_name(name)
        .map_err(|e| IngestError::TruncatedOrCorrupt(format!("entry {name}: {e}")))?;
    let mut limited = entry.take(cap.saturating_add(1));
    let mut bytes = Vec::new();
    limited
        .read_to_end(&mut bytes)
        .map_err(|e| IngestError::TruncatedOrCorrupt(format!("read {name}: {e}")))?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > cap {
        return Err(IngestError::Limit(format!("{name} exceeds size limit")));
    }
    String::from_utf8(bytes)
        .map_err(|e| IngestError::TruncatedOrCorrupt(format!("decode {name}: {e}")))
}

fn attr_value(attr: &quick_xml::events::attributes::Attribute<'_>) -> Result<String, IngestError> {
    attr.normalized_value(quick_xml::XmlVersion::Implicit1_0)
        .map(|v| v.into_owned())
        .map_err(|e| IngestError::TruncatedOrCorrupt(format!("xml attr: {e}")))
}

fn parse_rels(xml: &str) -> Result<BTreeMap<String, String>, IngestError> {
    let mut map = BTreeMap::new();
    let mut reader = XmlReader::from_str(xml);
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) if e.name().as_ref() == "Relationship" => {
                let mut id = None;
                let mut target = None;
                for attr in e.attributes().flatten() {
                    match attr.key.as_ref() {
                        "Id" => id = Some(attr_value(&attr)?),
                        "Target" => target = Some(attr_value(&attr)?),
                        _ => {}
                    }
                }
                if let (Some(id), Some(target)) = (id, target) {
                    map.insert(id, target);
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(IngestError::TruncatedOrCorrupt(format!("rels xml: {e}"))),
            _ => {}
        }
        buf.clear();
    }
    Ok(map)
}

fn parse_hidden_xml<R: BufRead>(reader: R) -> Result<HiddenMeta, IngestError> {
    let mut out = HiddenMeta::default();
    let mut xml = XmlReader::from_reader(reader);
    let mut buf = Vec::new();
    loop {
        match xml.read_event_into(&mut buf) {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => match e.name().as_ref() {
                "row" => {
                    let mut row = None;
                    let mut hidden = false;
                    for attr in e.attributes().flatten() {
                        match attr.key.as_ref() {
                            "r" => row = attr_value(&attr)?.parse::<u32>().ok(),
                            "hidden" => {
                                let v = attr_value(&attr)?;
                                hidden = v == "1" || v == "true";
                            }
                            _ => {}
                        }
                    }
                    if hidden && let Some(r) = row {
                        if out.hidden_rows.len() >= MAX_HIDDEN_ROWS {
                            return Err(IngestError::Limit("too many hidden rows".into()));
                        }
                        out.hidden_rows.push(r);
                    }
                }
                "col" => {
                    let mut min = None;
                    let mut max = None;
                    let mut hidden = false;
                    for attr in e.attributes().flatten() {
                        match attr.key.as_ref() {
                            "min" => min = attr_value(&attr)?.parse::<u32>().ok(),
                            "max" => max = attr_value(&attr)?.parse::<u32>().ok(),
                            "hidden" => {
                                let v = attr_value(&attr)?;
                                hidden = v == "1" || v == "true";
                            }
                            _ => {}
                        }
                    }
                    if hidden && let (Some(a), Some(b)) = (min, max) {
                        let max_col = u32::try_from(MAX_HIDDEN_COLS).unwrap_or(u32::MAX);
                        if b > max_col {
                            return Err(IngestError::Limit(
                                "hidden column range out of bounds".into(),
                            ));
                        }
                        if a <= b {
                            let count = usize::try_from(b - a + 1).unwrap_or(usize::MAX);
                            if out.hidden_cols.len().saturating_add(count) > MAX_HIDDEN_COLS {
                                return Err(IngestError::Limit("too many hidden columns".into()));
                            }
                            for col in a..=b {
                                out.hidden_cols.push(u16::try_from(col).unwrap_or(u16::MAX));
                            }
                        }
                    }
                }
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(IngestError::TruncatedOrCorrupt(format!("sheet xml: {e}")));
            }
            _ => {}
        }
        buf.clear();
    }
    out.hidden_rows.sort_unstable();
    out.hidden_rows.dedup();
    out.hidden_cols.sort_unstable();
    out.hidden_cols.dedup();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_column_range_is_capped() {
        let xml = r#"<worksheet><cols><col min="1" max="16385" hidden="1"/></cols></worksheet>"#;
        assert!(matches!(
            parse_hidden_xml(xml.as_bytes()),
            Err(IngestError::Limit(_))
        ));
    }

    #[test]
    fn hidden_row_flag_accepts_true_and_one() {
        let xml = r#"<worksheet><sheetData><row r="1" hidden="1"/><row r="2" hidden="true"/><row r="3" hidden="0"/></sheetData></worksheet>"#;
        let meta = match parse_hidden_xml(xml.as_bytes()) {
            Ok(m) => m,
            Err(e) => panic!("parse: {e}"),
        };
        assert_eq!(meta.hidden_rows, vec![1, 2]);
    }
}
