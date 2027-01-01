use crate::{ProjectStore, StoreError};
use acc_model::{AuditEvent, Sha256, Sha256Hasher};
use rusqlite::Connection;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::atomic::{AtomicU64, Ordering};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupManifest {
    pub path: PathBuf,
    pub sha256: Sha256,
    pub sources: u64,
}

impl ProjectStore {
    /// Run a backup and record its `BackupCreated` audit entry.
    pub fn backup_to(
        &mut self,
        dest: &Path,
        at: &str,
        actor: &str,
        engine_version: &str,
    ) -> Result<BackupManifest, StoreError> {
        let manifest = backup_project(self, dest)?;
        let file_name = dest
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| StoreError::Encoding("backup path has no file name".into()))?;
        let event = AuditEvent::BackupCreated {
            file_name: file_name.into(),
        };
        self.write_event(&event, at, actor, engine_version, |_| Ok(()))?;
        Ok(manifest)
    }
}

/// Online backup: SQLite backup API for `project.db` plus zipped `sources/`.
pub fn backup_project(store: &ProjectStore, dest: &Path) -> Result<BackupManifest, StoreError> {
    validate_backup_destination(store, dest)?;
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temp_db = temp_file(dest, "db")?;
    let temp_zip = temp_file(dest, "zip")?;
    let result = write_backup(store, dest, &temp_db, &temp_zip);
    if result.is_err() {
        let _ = std::fs::remove_file(&temp_db);
        let _ = std::fs::remove_file(&temp_zip);
    }
    let _ = std::fs::remove_file(&temp_db);
    result
}

fn write_backup(
    store: &ProjectStore,
    dest: &Path,
    temp_db: &Path,
    temp_zip: &Path,
) -> Result<BackupManifest, StoreError> {
    store
        .connection()
        .backup("main", temp_db, None)
        .map_err(StoreError::Sqlite)?;

    let zip_file = File::create(temp_zip)?;
    let mut zip = ZipWriter::new(zip_file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    zip.start_file("project.db", options)
        .map_err(|e| StoreError::Encoding(e.to_string()))?;
    copy_file_to(&mut zip, temp_db)?;

    let mut sources = 0u64;
    if let Some(project_dir) = store.path().parent() {
        let sources_dir = project_dir.join("sources");
        if sources_dir.is_dir() {
            let mut entries = std::fs::read_dir(&sources_dir)?.collect::<Result<Vec<_>, _>>()?;
            entries.sort_by_key(std::fs::DirEntry::file_name);
            for entry in entries {
                let file_type = entry.file_type()?;
                if !file_type.is_file() {
                    continue;
                }
                let name = entry.file_name();
                let Some(name_str) = name.to_str() else {
                    return Err(StoreError::Encoding("source file name is not UTF-8".into()));
                };
                let expected = Sha256::from_str(name_str).map_err(|_| {
                    StoreError::Encoding("source file name is not a SHA-256".into())
                })?;
                let actual = file_sha256(&entry.path())?;
                if actual != expected {
                    return Err(StoreError::TamperDetected(
                        "source file hash mismatch before backup".into(),
                    ));
                }
                zip.start_file(format!("sources/{name_str}"), options)
                    .map_err(|e| StoreError::Encoding(e.to_string()))?;
                copy_file_to(&mut zip, &entry.path())?;
                sources += 1;
            }
        }
    }
    zip.finish()
        .map_err(|e| StoreError::Encoding(e.to_string()))?;
    verify_archive_sources(temp_zip)?;
    let sha256 = file_sha256(temp_zip)?;
    std::fs::rename(temp_zip, dest)?;
    Ok(BackupManifest {
        path: dest.to_path_buf(),
        sha256,
        sources,
    })
}

fn validate_backup_destination(store: &ProjectStore, dest: &Path) -> Result<(), StoreError> {
    let project_dir = store.path().parent().ok_or_else(|| {
        StoreError::Encoding("project database path has no parent directory".into())
    })?;
    let project_abs = normalize_path(project_dir);
    let db_abs = normalize_path(store.path());
    let dest_abs = normalize_path(dest);
    if dest_abs == db_abs {
        return Err(StoreError::Encoding(
            "backup destination cannot be the project database".into(),
        ));
    }
    let sources_abs = project_abs.join("sources");
    if dest_abs.starts_with(&sources_abs) {
        return Err(StoreError::Encoding(
            "backup destination cannot be inside sources/".into(),
        ));
    }
    if dest_abs.starts_with(&project_abs) && !dest_abs.starts_with(project_abs.join("backups")) {
        return Err(StoreError::Encoding(
            "backup destination inside the project must be under backups/".into(),
        ));
    }
    Ok(())
}

fn strip_verbatim(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        let text = path.to_string_lossy();
        if let Some(rest) = text.strip_prefix(r"\\?\") {
            return PathBuf::from(rest);
        }
    }
    path
}

fn normalize_path(path: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|dir| dir.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    };
    let mut current = absolute.as_path();
    let mut suffix: Vec<std::ffi::OsString> = Vec::new();
    loop {
        if let Ok(canonical) = std::fs::canonicalize(current) {
            let mut out = strip_verbatim(canonical);
            for part in suffix.iter().rev() {
                out.push(part);
            }
            return out;
        }
        let Some(name) = current.file_name() else {
            return absolute;
        };
        suffix.push(name.to_os_string());
        let Some(parent) = current.parent() else {
            return absolute;
        };
        current = parent;
    }
}

fn verify_archive_sources(archive: &Path) -> Result<(), StoreError> {
    let file = File::open(archive)?;
    let mut zip = ZipArchive::new(file).map_err(|e| StoreError::Encoding(e.to_string()))?;
    for index in 0..zip.len() {
        let mut entry = zip
            .by_index(index)
            .map_err(|e| StoreError::Encoding(e.to_string()))?;
        let name = entry
            .name()
            .map_err(|e| StoreError::Encoding(e.to_string()))?
            .to_string();
        let Some(hash_name) = name.strip_prefix("sources/") else {
            continue;
        };
        let expected = Sha256::from_str(hash_name)
            .map_err(|_| StoreError::Encoding("archived source name is not a SHA-256".into()))?;
        let mut hasher = Sha256Hasher::new();
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let read = entry.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            let chunk = buffer
                .get(..read)
                .ok_or_else(|| StoreError::Encoding("short read buffer".into()))?;
            hasher.update(chunk);
        }
        if hasher.finish() != expected {
            return Err(StoreError::TamperDetected(
                "source file hash mismatch after compression".into(),
            ));
        }
    }
    Ok(())
}

fn copy_file_to<W: Write>(writer: &mut W, path: &Path) -> Result<(), StoreError> {
    let mut file = File::open(path)?;
    std::io::copy(&mut file, writer)?;
    Ok(())
}

/// Restore a backup archive into a new project directory and verify it opens.
pub fn restore_project(archive: &Path, dest_dir: &Path) -> Result<(), StoreError> {
    if dest_dir.exists() {
        return Err(StoreError::Encoding(
            "restore destination already exists".into(),
        ));
    }
    if let Some(parent) = dest_dir.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temp_dir = temp_file(dest_dir, "restore")?;
    std::fs::create_dir_all(&temp_dir)?;
    let result = extract_and_verify(archive, &temp_dir);
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&temp_dir);
        return result;
    }
    if let Err(err) = std::fs::rename(&temp_dir, dest_dir) {
        let _ = std::fs::remove_dir_all(&temp_dir);
        return Err(StoreError::Io(err));
    }
    Ok(())
}

fn extract_and_verify(archive: &Path, temp_dir: &Path) -> Result<(), StoreError> {
    let file = File::open(archive)?;
    let mut zip = ZipArchive::new(file).map_err(|e| StoreError::Encoding(e.to_string()))?;
    for index in 0..zip.len() {
        let mut entry = zip
            .by_index(index)
            .map_err(|e| StoreError::Encoding(e.to_string()))?;
        let Some(relative) = entry.enclosed_name() else {
            return Err(StoreError::Encoding(
                "backup contains an unsafe path".into(),
            ));
        };
        let allowed_db = relative == Path::new("project.db");
        let allowed_source =
            relative.parent() == Some(Path::new("sources")) && relative.components().count() == 2;
        if !allowed_db && !allowed_source {
            return Err(StoreError::Encoding(
                "backup contains an unexpected entry".into(),
            ));
        }
        let out_path = temp_dir.join(&relative);
        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut out = File::create(&out_path)?;
        std::io::copy(&mut entry, &mut out)?;
        drop(out);
        if allowed_source && let Some(name) = relative.file_name().and_then(|name| name.to_str()) {
            let expected = Sha256::from_str(name)
                .map_err(|_| StoreError::Encoding("source name is not a SHA-256".into()))?;
            if file_sha256(&out_path)? != expected {
                return Err(StoreError::TamperDetected(
                    "restored source hash mismatch".into(),
                ));
            }
        }
    }
    let db_path = temp_dir.join("project.db");
    if !db_path.is_file() {
        return Err(StoreError::Encoding("backup has no project.db".into()));
    }
    let conn = Connection::open(&db_path)?;
    let integrity: String = conn.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
    if integrity != "ok" {
        return Err(StoreError::TamperDetected(format!(
            "restored database integrity_check: {integrity}"
        )));
    }
    drop(conn);
    let store = ProjectStore::open(&db_path)?;
    let read_only = store.is_read_only();
    let reason = store.read_only_reason().map(str::to_owned);
    drop(store);
    let _ = std::fs::remove_file(temp_dir.join("project.db.lock"));
    let _ = std::fs::remove_file(temp_dir.join("project.db-wal"));
    let _ = std::fs::remove_file(temp_dir.join("project.db-shm"));
    if read_only {
        return Err(StoreError::TamperDetected(
            reason.unwrap_or_else(|| "restored project failed verification".into()),
        ));
    }
    Ok(())
}

fn temp_file(dest: &Path, kind: &str) -> Result<PathBuf, StoreError> {
    let name = dest
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or_else(|| StoreError::Encoding("destination has no file name".into()))?;
    let count = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    Ok(dest.with_file_name(format!(".{name}.{}.{count}.{kind}.tmp", std::process::id())))
}

fn file_sha256(path: &Path) -> Result<Sha256, StoreError> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256Hasher::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        let chunk = buffer
            .get(..read)
            .ok_or_else(|| StoreError::Encoding("short read buffer".into()))?;
        hasher.update(chunk);
    }
    Ok(hasher.finish())
}
