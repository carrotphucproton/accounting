use crate::{StoreError, audit, chunks, migrate};
use acc_model::{ColumnId, Sha256};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct ProjectStore {
    conn: Connection,
    path: PathBuf,
}

impl ProjectStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StoreError> {
        let path = path.as_ref().to_path_buf();
        let conn = migrate::open_and_migrate(&path)?;
        conn.execute_batch("PRAGMA foreign_keys=ON;")?;
        Ok(Self { conn, path })
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn schema_version(&self) -> Result<u32, StoreError> {
        migrate::current_version(&self.conn)
    }

    /// Run a write transaction; the whole closure commits or rolls back atomically.
    pub fn write<T>(
        &mut self,
        f: impl FnOnce(&mut Tx<'_>) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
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
