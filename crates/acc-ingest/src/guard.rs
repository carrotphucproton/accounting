use crate::error::IngestError;
use acc_model::{Sha256, Sha256Hasher};
use quick_xml::Reader as XmlReader;
use quick_xml::events::Event;
use std::fs::{self, File};
use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug)]
pub struct Limits {
    pub max_file_bytes: u64,
    pub max_zip_entries: usize,
    pub max_entry_uncompressed: u64,
    pub max_total_uncompressed: u64,
    pub max_compression_ratio: u64,
    pub max_sheets: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_file_bytes: 200 * 1024 * 1024,
            max_zip_entries: 10_000,
            max_entry_uncompressed: 400 * 1024 * 1024,
            max_total_uncompressed: 500 * 1024 * 1024,
            max_compression_ratio: 100,
            max_sheets: 1_000,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectDirs {
    pub root: PathBuf,
    pub sources: PathBuf,
    pub tmp: PathBuf,
    pub exports: PathBuf,
}

impl ProjectDirs {
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        Self {
            sources: root.join("sources"),
            tmp: root.join("tmp"),
            exports: root.join("exports"),
            root,
        }
    }

    pub fn ensure(&self) -> Result<(), IngestError> {
        for dir in [&self.root, &self.sources, &self.tmp, &self.exports] {
            fs::create_dir_all(dir)
                .map_err(|e| IngestError::Unreadable(format!("create project dir: {e}")))?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceFormat {
    Xlsx,
    Xls,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredSource {
    pub sha256: Sha256,
    pub stored_path: PathBuf,
    pub size: u64,
    pub format: SourceFormat,
    pub original_name: String,
}

pub fn hash_file_streaming(path: &Path) -> Result<Sha256, IngestError> {
    let mut file = File::open(path).map_err(|e| IngestError::Unreadable(format!("open: {e}")))?;
    let mut hasher = Sha256Hasher::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| IngestError::Unreadable(format!("read: {e}")))?;
        if n == 0 {
            break;
        }
        hasher.update(buf.get(..n).unwrap_or(&buf));
    }
    Ok(hasher.finish())
}

/// Copy the source into the project sources directory first, then run every
/// guard check and hash the copy. The original is only opened read-only.
pub fn guard_and_store(
    path: &Path,
    proj: &ProjectDirs,
    limits: &Limits,
) -> Result<StoredSource, IngestError> {
    let meta = fs::metadata(path).map_err(|e| IngestError::Unreadable(format!("metadata: {e}")))?;
    if !meta.is_file() {
        return Err(IngestError::Unreadable("not a regular file".into()));
    }
    proj.ensure()?;
    let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_path = proj
        .sources
        .join(format!(".incoming-{}-{n}.tmp", std::process::id()));

    // Copy first, with bounded memory and a running size cap on the copy.
    let copy_result = (|| -> Result<(), IngestError> {
        let mut src =
            File::open(path).map_err(|e| IngestError::Unreadable(format!("open: {e}")))?;
        let mut dst = File::create(&tmp_path)
            .map_err(|e| IngestError::Unreadable(format!("create copy: {e}")))?;
        let mut buf = [0u8; 64 * 1024];
        let mut total: u64 = 0;
        loop {
            let n = src
                .read(&mut buf)
                .map_err(|e| IngestError::Unreadable(format!("read: {e}")))?;
            if n == 0 {
                break;
            }
            total = total.saturating_add(u64::try_from(n).unwrap_or(u64::MAX));
            if total > limits.max_file_bytes {
                return Err(IngestError::Limit(
                    "file size exceeded while copying".into(),
                ));
            }
            dst.write_all(buf.get(..n).unwrap_or(&buf))
                .map_err(|e| IngestError::Unreadable(format!("write copy: {e}")))?;
        }
        dst.sync_all()
            .map_err(|e| IngestError::Unreadable(format!("sync copy: {e}")))?;
        Ok(())
    })();
    if let Err(err) = copy_result {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    let result = (|| -> Result<StoredSource, IngestError> {
        let size = fs::metadata(&tmp_path)
            .map_err(|e| IngestError::Unreadable(format!("copy metadata: {e}")))?
            .len();
        if size == 0 {
            return Err(IngestError::Unreadable("empty file".into()));
        }
        if size > limits.max_file_bytes {
            return Err(IngestError::Limit(format!(
                "file size {size} exceeds limit"
            )));
        }
        let format = validate_copy(&tmp_path, limits)?;
        let sha = hash_file_streaming(&tmp_path)?;
        let final_path = proj.sources.join(sha.to_string());
        if final_path.exists() {
            let _ = fs::remove_file(&tmp_path);
        } else {
            fs::rename(&tmp_path, &final_path)
                .map_err(|e| IngestError::Unreadable(format!("store copy: {e}")))?;
        }
        let original_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("unknown")
            .to_string();
        Ok(StoredSource {
            sha256: sha,
            stored_path: final_path,
            size,
            format,
            original_name,
        })
    })();

    if result.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }
    result
}

fn validate_copy(path: &Path, limits: &Limits) -> Result<SourceFormat, IngestError> {
    let mut file = File::open(path).map_err(|e| IngestError::Unreadable(format!("open: {e}")))?;
    let mut magic = [0u8; 8];
    let read = file
        .read(&mut magic)
        .map_err(|e| IngestError::Unreadable(format!("read: {e}")))?;
    let prefix = magic.get(..read).unwrap_or(&magic);
    if prefix.starts_with(b"PK\x03\x04") {
        let len = file
            .metadata()
            .map_err(|e| IngestError::Unreadable(format!("metadata: {e}")))?
            .len();
        preflight_zip(&mut file, len, limits)?;
        let file = File::open(path).map_err(|e| IngestError::Unreadable(format!("open: {e}")))?;
        let mut archive = zip::ZipArchive::new(file)
            .map_err(|e| IngestError::TruncatedOrCorrupt(format!("zip: {e}")))?;
        guard_zip(&mut archive, limits)?;
        let format = detect_format(&mut archive)?;
        if format == SourceFormat::Xlsx {
            let sheet_count = count_sheets(&mut archive, limits)?;
            if sheet_count > limits.max_sheets {
                return Err(IngestError::Limit(format!(
                    "too many sheets: {sheet_count} (limit {})",
                    limits.max_sheets
                )));
            }
        }
        verify_actual_uncompressed(&mut archive, limits)?;
        Ok(format)
    } else if prefix.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]) {
        Ok(SourceFormat::Xls)
    } else {
        Err(IngestError::Unsupported("unrecognized magic bytes".into()))
    }
}

fn preflight_zip(file: &mut File, len: u64, limits: &Limits) -> Result<(), IngestError> {
    let tail_len = usize::try_from(len.min(65_557)).unwrap_or(65_557);
    let start = len.saturating_sub(u64::try_from(tail_len).unwrap_or(u64::MAX));
    file.seek(SeekFrom::Start(start))
        .map_err(|e| IngestError::Unreadable(format!("seek: {e}")))?;
    let mut tail = vec![0u8; tail_len];
    file.read_exact(&mut tail)
        .map_err(|e| IngestError::TruncatedOrCorrupt(format!("read tail: {e}")))?;
    let eocd_sig = [0x50u8, 0x4b, 0x05, 0x06];
    let Some(pos) = tail.windows(4).rposition(|w| w == eocd_sig) else {
        return Err(IngestError::TruncatedOrCorrupt("zip EOCD not found".into()));
    };
    let get_slice = |start: usize, n: usize| -> Option<&[u8]> { tail.get(start..start + n) };
    let Some(entries_raw) = get_slice(pos + 10, 2) else {
        return Err(IngestError::TruncatedOrCorrupt("zip EOCD truncated".into()));
    };
    let entries =
        usize::from(u16::from_le_bytes(entries_raw.try_into().map_err(
            |_| IngestError::TruncatedOrCorrupt("zip EOCD truncated".into()),
        )?));
    if entries == 0xFFFF {
        return Err(IngestError::Limit(
            "zip central directory has 65535 or more entries".into(),
        ));
    }
    if entries > limits.max_zip_entries {
        return Err(IngestError::Limit(format!(
            "too many zip entries in central directory: {entries}"
        )));
    }
    let Some(cd_raw) = get_slice(pos + 12, 8) else {
        return Err(IngestError::TruncatedOrCorrupt("zip EOCD truncated".into()));
    };
    let cd_raw: [u8; 8] = cd_raw
        .try_into()
        .map_err(|_| IngestError::TruncatedOrCorrupt("zip EOCD truncated".into()))?;
    let cd_size = u64::from(u32::from_le_bytes(
        cd_raw
            .get(0..4)
            .and_then(|s| s.try_into().ok())
            .ok_or_else(|| IngestError::TruncatedOrCorrupt("zip EOCD truncated".into()))?,
    ));
    let cd_offset = u64::from(u32::from_le_bytes(
        cd_raw
            .get(4..8)
            .and_then(|s| s.try_into().ok())
            .ok_or_else(|| IngestError::TruncatedOrCorrupt("zip EOCD truncated".into()))?,
    ));
    if cd_size > 64 * 1024 * 1024 || cd_offset.saturating_add(cd_size) > len {
        return Err(IngestError::TruncatedOrCorrupt(
            "zip central directory out of bounds".into(),
        ));
    }
    Ok(())
}

fn guard_zip(archive: &mut zip::ZipArchive<File>, limits: &Limits) -> Result<(), IngestError> {
    if archive.len() > limits.max_zip_entries {
        return Err(IngestError::Limit(format!(
            "too many zip entries: {}",
            archive.len()
        )));
    }
    let mut total: u64 = 0;
    for i in 0..archive.len() {
        let entry = archive
            .by_index_raw(i)
            .map_err(|e| IngestError::TruncatedOrCorrupt(format!("zip entry: {e}")))?;
        if entry.encrypted() {
            return Err(IngestError::Encrypted);
        }
        let name = entry
            .name()
            .map_err(|e| IngestError::TruncatedOrCorrupt(format!("zip name: {e}")))?
            .to_string();
        let normalized = name.replace('\\', "/");
        if normalized.starts_with('/') || normalized.split('/').any(|part| part == "..") {
            return Err(IngestError::Unsupported("unsafe zip entry path".into()));
        }
        let size = entry.size();
        let compressed = entry.compressed_size();
        if size > limits.max_entry_uncompressed {
            return Err(IngestError::Limit(format!(
                "zip entry too large: {size} bytes"
            )));
        }
        total = total.saturating_add(size);
        if total > limits.max_total_uncompressed {
            return Err(IngestError::Limit(format!(
                "zip total uncompressed too large: {total} bytes"
            )));
        }
        if compressed == 0 {
            if size > 0 {
                return Err(IngestError::Limit(
                    "zip entry has zero compressed size".into(),
                ));
            }
        } else if size > compressed.saturating_mul(limits.max_compression_ratio) {
            return Err(IngestError::Limit(format!(
                "zip compression ratio too high: {size}/{compressed}"
            )));
        }
    }
    Ok(())
}

fn detect_format(archive: &mut zip::ZipArchive<File>) -> Result<SourceFormat, IngestError> {
    if archive.by_name("xl/workbook.xml").is_ok() {
        return Ok(SourceFormat::Xlsx);
    }
    if archive.by_name("xl/workbook.bin").is_ok() {
        return Err(IngestError::Unsupported(
            "xlsb is not supported (ADR-03 / X-03 blocked)".into(),
        ));
    }
    Err(IngestError::Unsupported(
        "zip is not an Excel workbook".into(),
    ))
}

fn count_sheets(
    archive: &mut zip::ZipArchive<File>,
    limits: &Limits,
) -> Result<usize, IngestError> {
    let entry = archive
        .by_name("xl/workbook.xml")
        .map_err(|e| IngestError::TruncatedOrCorrupt(format!("workbook entry: {e}")))?;
    let limited = entry.take(limits.max_entry_uncompressed.saturating_add(1));
    let mut reader = XmlReader::from_reader(BufReader::new(limited));
    let mut buf = Vec::new();
    let mut count = 0usize;
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) if e.name().as_ref() == "sheet" => {
                count += 1;
                if count > limits.max_sheets {
                    return Err(IngestError::Limit(format!(
                        "too many sheets: at least {count} (limit {})",
                        limits.max_sheets
                    )));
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
    Ok(count)
}

fn verify_actual_uncompressed(
    archive: &mut zip::ZipArchive<File>,
    limits: &Limits,
) -> Result<(), IngestError> {
    let mut total: u64 = 0;
    let mut buf = [0u8; 64 * 1024];
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| IngestError::TruncatedOrCorrupt(format!("zip entry: {e}")))?;
        let mut entry_total: u64 = 0;
        loop {
            let n = entry
                .read(&mut buf)
                .map_err(|e| IngestError::TruncatedOrCorrupt(format!("inflate: {e}")))?;
            if n == 0 {
                break;
            }
            let n64 = u64::try_from(n).unwrap_or(u64::MAX);
            entry_total = entry_total.saturating_add(n64);
            if entry_total > limits.max_entry_uncompressed {
                return Err(IngestError::Limit(format!(
                    "actual zip entry size too large: {entry_total}"
                )));
            }
            total = total.saturating_add(n64);
            if total > limits.max_total_uncompressed {
                return Err(IngestError::Limit(format!(
                    "actual decompressed total too large: {total}"
                )));
            }
        }
    }
    Ok(())
}
