use crate::error::IngestError;
use quick_xml::Reader as XmlReader;
use quick_xml::events::Event;
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;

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
    pub fn load(path: &Path) -> Result<Self, IngestError> {
        let file = File::open(path).map_err(|e| IngestError::Unreadable(format!("open: {e}")))?;
        let mut zip = zip::ZipArchive::new(file)
            .map_err(|e| IngestError::TruncatedOrCorrupt(format!("zip: {e}")))?;
        let workbook = read_zip_text(&mut zip, "xl/workbook.xml")?;
        let rels = read_zip_text(&mut zip, "xl/_rels/workbook.xml.rels").unwrap_or_default();
        let rel_map = parse_rels(&rels);
        let mut paths = BTreeMap::new();
        let mut reader = XmlReader::from_str(&workbook);
        let mut buf = Vec::new();
        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(e)) | Ok(Event::Empty(e)) if e.name().as_ref() == "sheet" => {
                    let mut name = None;
                    let mut rid = None;
                    for attr in e.attributes().flatten() {
                        let key = attr.key.as_ref();
                        if key == "name" {
                            name = Some(attr.value.to_string());
                        } else if key == "id" || key.ends_with(":id") {
                            rid = Some(attr.value.to_string());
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

    pub fn hidden_meta(
        &self,
        path: &Path,
        sheet: &str,
        index: usize,
    ) -> Result<HiddenMeta, IngestError> {
        let file = File::open(path).map_err(|e| IngestError::Unreadable(format!("open: {e}")))?;
        let mut zip = zip::ZipArchive::new(file)
            .map_err(|e| IngestError::TruncatedOrCorrupt(format!("zip: {e}")))?;
        let sheet_path = self
            .paths
            .get(sheet)
            .cloned()
            .unwrap_or_else(|| format!("xl/worksheets/sheet{}.xml", index + 1));
        let entry = zip
            .by_name(&sheet_path)
            .map_err(|e| IngestError::TruncatedOrCorrupt(format!("sheet entry: {e}")))?;
        parse_hidden_xml(BufReader::new(entry))
    }
}

fn read_zip_text(zip: &mut zip::ZipArchive<File>, name: &str) -> Result<String, IngestError> {
    let mut entry = zip
        .by_name(name)
        .map_err(|e| IngestError::TruncatedOrCorrupt(format!("entry {name}: {e}")))?;
    let mut text = String::new();
    entry
        .read_to_string(&mut text)
        .map_err(|e| IngestError::TruncatedOrCorrupt(format!("read {name}: {e}")))?;
    Ok(text)
}

fn parse_rels(xml: &str) -> BTreeMap<String, String> {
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
                        "Id" => id = Some(attr.value.to_string()),
                        "Target" => target = Some(attr.value.to_string()),
                        _ => {}
                    }
                }
                if let (Some(id), Some(target)) = (id, target) {
                    map.insert(id, target);
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    map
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
                            "r" => row = attr.value.parse::<u32>().ok(),
                            "hidden" => {
                                hidden = &*attr.value == "1" || &*attr.value == "true";
                            }
                            _ => {}
                        }
                    }
                    if hidden && let Some(r) = row {
                        out.hidden_rows.push(r);
                    }
                }
                "col" => {
                    let mut min = None;
                    let mut max = None;
                    let mut hidden = false;
                    for attr in e.attributes().flatten() {
                        match attr.key.as_ref() {
                            "min" => min = attr.value.parse::<u32>().ok(),
                            "max" => max = attr.value.parse::<u32>().ok(),
                            "hidden" => {
                                hidden = &*attr.value == "1" || &*attr.value == "true";
                            }
                            _ => {}
                        }
                    }
                    if hidden && let (Some(a), Some(b)) = (min, max) {
                        for col in a..=b.min(16_384) {
                            out.hidden_cols.push(u16::try_from(col).unwrap_or(u16::MAX));
                        }
                    }
                }
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(e) => return Err(IngestError::TruncatedOrCorrupt(format!("sheet xml: {e}"))),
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
