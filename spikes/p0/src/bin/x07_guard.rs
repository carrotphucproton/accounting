use anyhow::Result;
use calamine::Reader;
use std::io::Read;

fn rss_mb() -> f64 {
    std::fs::read_to_string("/proc/self/status").ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("VmHWM:")).map(|l| l.to_string()))
        .and_then(|l| l.split_whitespace().nth(1).and_then(|v| v.parse::<f64>().ok()))
        .map(|kb| kb / 1024.0).unwrap_or(0.0)
}

const MAX_FILE: u64 = 200 * 1024 * 1024;
const MAX_ENTRIES: usize = 10_000;
const MAX_TOTAL_UNCOMPRESSED: u64 = 500 * 1024 * 1024;
const MAX_RATIO: u64 = 100;
const MAX_ENTRY: u64 = 400 * 1024 * 1024;

fn guard(path: &str) -> Result<(), (&'static str, String)> {
    let md = std::fs::metadata(path).map_err(|e| ("ING-2001", format!("metadata: {e}")))?;
    if !md.is_file() { return Err(("ING-2001", "not a regular file".into())); }
    if md.len() == 0 { return Err(("ING-2001", "empty file".into())); }
    if md.len() > MAX_FILE { return Err(("ING-2004", "file too large".into())); }
    let mut f = std::fs::File::open(path).map_err(|e| ("ING-2001", format!("open: {e}")))?;
    let mut magic = [0u8; 8];
    let n = f.read(&mut magic).map_err(|e| ("ING-2001", format!("read: {e}")))?;
    if n < 4 || &magic[..2] != b"PK" {
        return Err(("ING-2002", format!("bad magic {:?}", &magic[..n])));
    }
    let zf = std::fs::File::open(path).map_err(|e| ("ING-2001", format!("open: {e}")))?;
    let mut zip = match zip::ZipArchive::new(zf) { Ok(z) => z, Err(e) => return Err(("ING-2005", format!("zip: {e}"))) };
    if zip.len() > MAX_ENTRIES { return Err(("ING-2004", format!("too many entries {}", zip.len()))); }
    let mut total = 0u64;
    for i in 0..zip.len() {
        let e = zip.by_index_raw(i).map_err(|e| ("ING-2005", format!("entry: {e}")))?;
        if e.encrypted() { return Err(("ING-2003", "encrypted zip entry".into())); }
        let sz = e.size(); let csz = e.compressed_size();
        total = total.saturating_add(sz);
        if sz > MAX_ENTRY { return Err(("ING-2004", format!("entry too large {sz}"))); }
        if total > MAX_TOTAL_UNCOMPRESSED { return Err(("ING-2004", format!("total uncompressed too large {total}"))); }
        if csz > 0 && sz / csz.max(1) > MAX_RATIO { return Err(("ING-2004", format!("ratio too high {sz}/{csz}"))); }
    }
    Ok(())
}

fn main() -> Result<()> {
    let path = std::env::args().nth(1).expect("path");
    match guard(&path) {
        Err((code, msg)) => {
            println!("guard=REJECT code={code} msg={msg} rss_mb={:.1}", rss_mb());
            return Ok(());
        }
        Ok(()) => println!("guard=ACCEPT"),
    }
    let p = path.clone();
    let res = std::panic::catch_unwind(move || {
        let mut wb = calamine::open_workbook_auto(&p).map_err(|e| format!("open: {e}"))?;
        let names = wb.sheet_names();
        let mut cells = 0usize;
        for n in names {
            match wb.worksheet_range(&n) {
                Ok(r) => cells += r.height() * r.width(),
                Err(e) => return Err(format!("sheet {n}: {e}")),
            }
        }
        Ok::<usize, String>(cells)
    });
    match res {
        Ok(Ok(c)) => println!("parse=OK cells={c} rss_mb={:.1}", rss_mb()),
        Ok(Err(e)) => println!("parse=REJECT msg={e} rss_mb={:.1}", rss_mb()),
        Err(_) => println!("parse=PANIC rss_mb={:.1}", rss_mb()),
    }
    Ok(())
}
