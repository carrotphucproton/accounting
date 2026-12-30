use crate::{StoreError, audit, chunks, migrate};
use acc_model::{ColumnId, Sha256};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde_json::Value;
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct ProjectStore {
    conn: Connection,
    path: PathBuf,
    read_only: bool,
    read_only_reason: Option<String>,
    _lock: Option<File>,
}

fn lock_path(path: &Path) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(".lock");
    PathBuf::from(os)
}

fn acquire_lock(path: &Path) -> Result<File, StoreError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(lock_path(path))?;
    file.try_lock().map_err(|_| StoreError::Locked)?;
    Ok(file)
}

fn verify_open_state(conn: &Connection) -> Option<String> {
    let integrity: Result<String, _> =
        conn.query_row("PRAGMA integrity_check", [], |row| row.get(0));
    match integrity {
        Ok(v) if v == "ok" => {}
        Ok(v) => return Some(format!("integrity_check: {v}")),
        Err(e) => return Some(format!("integrity_check: {e}")),
    }
    if let Err(e) = chunks::verify_all(conn) {
        return Some(format!("chunk verification: {e}"));
    }
    if let Err(e) = audit::verify(conn) {
        return Some(format!("audit verification: {e}"));
    }
    None
}

impl ProjectStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StoreError> {
        let path = path.as_ref().to_path_buf();
        let lock = acquire_lock(&path)?;
        let opened = migrate::open_and_migrate(&path);
        let (conn, read_only, mut read_only_reason) = match opened {
            Ok(conn) => {
                if let Some(reason) = verify_open_state(&conn) {
                    (conn, true, Some(reason))
                } else {
                    (conn, false, None)
                }
            }
            Err(StoreError::NewerSchema { found, supported }) => {
                return Err(StoreError::NewerSchema { found, supported });
            }
            Err(err) => {
                let opened = Connection::open_with_flags(
                    &path,
                    rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
                        | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
                );
                match opened {
                    Ok(conn) => (conn, true, Some(err.to_string())),
                    Err(_) => return Err(err),
                }
            }
        };
        if read_only {
            conn.execute_batch("PRAGMA query_only=ON;")?;
            if read_only_reason.is_none() {
                read_only_reason = Some("verification failure".into());
            }
        } else {
            conn.execute_batch("PRAGMA foreign_keys=ON;")?;
        }
        Ok(Self {
            conn,
            path,
            read_only,
            read_only_reason,
            _lock: Some(lock),
        })
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    #[must_use]
    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    #[must_use]
    pub fn read_only_reason(&self) -> Option<&str> {
        self.read_only_reason.as_deref()
    }

    pub fn schema_version(&self) -> Result<u32, StoreError> {
        migrate::current_version(&self.conn)
    }

    /// Run a write transaction; the whole closure commits or rolls back atomically.
    pub fn write<T>(
        &mut self,
        f: impl FnOnce(&mut Tx<'_>) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        if self.read_only {
            return Err(StoreError::ReadOnly);
        }
        let tx = self.conn.transaction()?;
        let mut ctx = Tx { tx };
        let result = f(&mut ctx)?;
        ctx.tx.commit()?;
        Ok(result)
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>, StoreError> {
        let value = self
            .conn
            .query_row(
                "SELECT value FROM setting WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()?;
        Ok(value)
    }

    pub fn setting_count(&self) -> Result<u64, StoreError> {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM setting", [], |row| row.get(0))?;
        u64::try_from(count).map_err(|_| StoreError::Encoding("negative count".into()))
    }

    pub fn verify_audit_chain(&self) -> Result<u64, StoreError> {
        audit::verify(&self.conn)
    }

    pub fn read_chunk(&self, column: ColumnId, chunk_no: u32) -> Result<Vec<u8>, StoreError> {
        chunks::read(&self.conn, column, chunk_no)
    }

    pub fn verify_chunks(&self) -> Result<usize, StoreError> {
        chunks::verify_all(&self.conn)
    }

    pub fn integrity_check(&self) -> Result<(), StoreError> {
        let result: String = self
            .conn
            .query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
        if result == "ok" {
            Ok(())
        } else {
            Err(StoreError::Encoding(result))
        }
    }
}

pub struct Tx<'a> {
    tx: Transaction<'a>,
}

impl Tx<'_> {
    pub fn put_setting(&mut self, key: &str, value: &str) -> Result<(), StoreError> {
        self.tx.execute(
            "INSERT INTO setting(key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn audit(
        &mut self,
        kind: &str,
        at: &str,
        actor: &str,
        engine_version: &str,
        payload: &Value,
    ) -> Result<audit::AuditRecord, StoreError> {
        audit::append(&self.tx, kind, at, actor, engine_version, payload)
    }

    pub fn put_chunk(
        &mut self,
        column: ColumnId,
        chunk_no: u32,
        raw: &[u8],
    ) -> Result<(), StoreError> {
        chunks::put(&self.tx, column, chunk_no, raw)
    }

    pub fn audit_count(&self) -> Result<u64, StoreError> {
        let count: i64 = self
            .tx
            .query_row("SELECT COUNT(*) FROM audit_event", [], |row| row.get(0))?;
        u64::try_from(count).map_err(|_| StoreError::Encoding("negative count".into()))
    }

    pub fn last_audit_hash(&self) -> Result<Option<Sha256>, StoreError> {
        let blob: Option<Vec<u8>> = self
            .tx
            .query_row(
                "SELECT hash FROM audit_event ORDER BY seq DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        match blob {
            None => Ok(None),
            Some(bytes) => {
                let arr: [u8; 32] = bytes
                    .try_into()
                    .map_err(|_| StoreError::TamperDetected("bad hash length".into()))?;
                Ok(Some(Sha256(arr)))
            }
        }
    }
}
