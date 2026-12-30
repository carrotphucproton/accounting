use crate::error::IngestError;
use acc_model::Sha256;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Limits {
    pub max_file_bytes: u64,
    pub max_zip_entries: usize,
    pub max_entry_uncompressed: u64,
    pub max_total_uncompressed: u64,
    pub max_compression_ratio: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_file_bytes: 200 * 1024 * 1024,
            max_zip_entries: 10_000,
            max_entry_uncompressed: 400 * 1024 * 1024,
            max_total_uncompressed: 500 * 1024 * 1024,
            max_compression_ratio: 100,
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

fn detect_format(
    bytes: &[u8],
    archive: Option<&mut zip::ZipArchive<File>>,
) -> Result<SourceFormat, IngestError> {
    if bytes.starts_with(b"PK\x03\x04") {
        let Some(zip) = archive else {
            return Err(IngestError::Unsupported("expected zip archive".into()));
        };
        if zip.by_name("xl/workbook.xml").is_ok() {
            return Ok(SourceFormat::Xlsx);
        }
        if zip.by_name("xl/workbook.bin").is_ok() {
            return Err(IngestError::Unsupported(
                "xlsb is not supported (ADR-03 / X-03 blocked)".into(),
            ));
        }
        return Err(IngestError::Unsupported(
            "zip is not an Excel workbook".into(),
        ));
    }
    if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]) {
        return Ok(SourceFormat::Xls);
    }
    Err(IngestError::Unsupported("unrecognized magic bytes".into()))
}

/// Copy the source into the project sources directory first, hash the copy,
/// then return the stored copy. The original file is only ever opened read-only.
pub fn guard_and_store(
    path: &Path,
    proj: &ProjectDirs,
    limits: &Limits,
) -> Result<StoredSource, IngestError> {
    let meta = fs::metadata(path).map_err(|e| IngestError::Unreadable(format!("metadata: {e}")))?;
    if !meta.is_file() {
        return Err(IngestError::Unreadable("not a regular file".into()));
    }
    if meta.len() == 0 {
        return Err(IngestError::Unreadable("empty file".into()));
    }
    if meta.len() > limits.max_file_bytes {
        return Err(IngestError::Limit(format!(
            "file size {} exceeds limit",
            meta.len()
        )));
    }
    let mut input = File::open(path).map_err(|e| IngestError::Unreadable(format!("open: {e}")))?;
    let mut magic = [0u8; 8];
    let read = input
        .read(&mut magic)
        .map_err(|e| IngestError::Unreadable(format!("read: {e}")))?;
    let prefix = magic.get(..read).unwrap_or(&magic);
    let is_zip = prefix.starts_with(b"PK\x03\x04");
    let is_ole = prefix.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);

    if is_zip {
        let file = File::open(path).map_err(|e| IngestError::Unreadable(format!("open: {e}")))?;
        let mut archive = zip::ZipArchive::new(file)
            .map_err(|e| IngestError::TruncatedOrCorrupt(format!("zip: {e}")))?;
        guard_zip(&mut archive, limits)?;
        let format = detect_format(prefix, Some(&mut archive))?;
        drop(archive);
        store_copy(path, proj, limits, format)
    } else if is_ole {
        store_copy(path, proj, limits, SourceFormat::Xls)
    } else {
        Err(IngestError::Unsupported("unrecognized magic bytes".into()))
    }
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
        if compressed > 0 && size / compressed > limits.max_compression_ratio {
            return Err(IngestError::Limit(format!(
                "zip compression ratio too high: {size}/{compressed}"
            )));
        }
    }
    Ok(())
}

fn store_copy(
    path: &Path,
    proj: &ProjectDirs,
    limits: &Limits,
    format: SourceFormat,
) -> Result<StoredSource, IngestError> {
    proj.ensure()?;
    let pid = std::process::id();
    let tmp_path = proj.sources.join(format!(".incoming-{pid}.tmp"));
    if tmp_path.exists() {
        let _ = fs::remove_file(&tmp_path);
    }
    {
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
                let _ = fs::remove_file(&tmp_path);
                return Err(IngestError::Limit(
                    "file size exceeded while copying".into(),
                ));
            }
            dst.write_all(buf.get(..n).unwrap_or(&buf))
                .map_err(|e| IngestError::Unreadable(format!("write copy: {e}")))?;
        }
        dst.sync_all()
            .map_err(|e| IngestError::Unreadable(format!("sync copy: {e}")))?;
    }
    let copy_bytes =
        fs::read(&tmp_path).map_err(|e| IngestError::Unreadable(format!("read copy: {e}")))?;
    let sha = Sha256::digest(&copy_bytes);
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
        size: u64::try_from(copy_bytes.len()).unwrap_or(u64::MAX),
        format,
        original_name,
    })
}
