use crate::{StoreError, audit, chunks, migrate};
use acc_model::{AuditEvent, ColumnId, Sha256, TaskId};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde_json::Value;
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug)]
pub struct AuditEntry<'a> {
    kind: &'a str,
    at: &'a str,
    actor: &'a str,
    engine_version: &'a str,
    payload: &'a Value,
}

impl<'a> AuditEntry<'a> {
    #[must_use]
    pub fn new(
        kind: &'a str,
        at: &'a str,
        actor: &'a str,
        engine_version: &'a str,
        payload: &'a Value,
    ) -> Self {
        Self {
            kind,
            at,
            actor,
            engine_version,
            payload,
        }
    }
}

#[derive(Clone, Debug)]
pub struct AuditEntryView {
    pub seq: u64,
    pub at: String,
    pub kind: String,
    pub body: String,
}

#[derive(Debug)]
pub struct ProjectStore {
    pub(crate) conn: Connection,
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

    pub(crate) fn connection(&self) -> &Connection {
        &self.conn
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

    /// Run one audited write transaction; the whole closure and its audit event
    /// commit or roll back atomically.
    ///
    /// The audit event is a required argument, not a convention:
    /// ```compile_fail
    /// use acc_store::{ProjectStore, StoreError};
    /// fn unaudited(store: &mut ProjectStore) -> Result<(), StoreError> {
    ///     store.write(|tx| {
    ///         tx.put_setting("k", "v")?;
    ///         Ok(())
    ///     })
    /// }
    /// ```
    pub fn write<T>(
        &mut self,
        audit: AuditEntry<'_>,
        f: impl FnOnce(&mut Tx<'_>) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        if self.read_only {
            return Err(StoreError::ReadOnly);
        }
        let tx = self.conn.transaction()?;
        let mut ctx = Tx { tx };
        audit::append(
            &ctx.tx,
            audit.kind,
            audit.at,
            audit.actor,
            audit.engine_version,
            audit.payload,
        )?;
        let result = f(&mut ctx)?;
        ctx.tx.commit()?;
        Ok(result)
    }

    /// Run one write transaction with a typed [`AuditEvent`].
    pub fn write_event<T>(
        &mut self,
        event: &AuditEvent,
        at: &str,
        actor: &str,
        engine_version: &str,
        f: impl FnOnce(&mut Tx<'_>) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        let payload =
            serde_json::to_value(event).map_err(|e| StoreError::Encoding(e.to_string()))?;
        let entry = AuditEntry::new(event.kind(), at, actor, engine_version, &payload);
        self.write(entry, f)
    }

    fn write_task_state<T>(
        &mut self,
        f: impl FnOnce(&Transaction<'_>) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        if self.read_only {
            return Err(StoreError::ReadOnly);
        }
        let tx = self.conn.transaction()?;
        let result = f(&tx)?;
        tx.commit()?;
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

    pub fn list_audit(&self, limit: u32) -> Result<Vec<AuditEntryView>, StoreError> {
        let limit = i64::from(limit);
        let mut stmt = self
            .conn
            .prepare("SELECT seq, at, type, body FROM audit_event ORDER BY seq DESC LIMIT ?1")?;
        let rows = stmt.query_map(params![limit], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (seq, at, kind, body) = row?;
            out.push(AuditEntryView {
                seq: u64::try_from(seq).map_err(|_| StoreError::Encoding("seq".into()))?,
                at,
                kind,
                body,
            });
        }
        Ok(out)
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
    pub(crate) tx: Transaction<'a>,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskRow {
    pub id: TaskId,
    pub kind: String,
    pub state: String,
    pub error: Option<String>,
    pub metrics: Option<String>,
}

fn upsert_task_sql(tx: &Transaction<'_>, row: &TaskRow) -> Result<(), StoreError> {
    tx.execute(
        "INSERT INTO task(id, kind, state, error, metrics) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(id) DO UPDATE SET kind=excluded.kind, state=excluded.state,
           error=excluded.error, metrics=excluded.metrics",
        params![
            row.id.0.to_string(),
            row.kind,
            row.state,
            row.error,
            row.metrics
        ],
    )?;
    Ok(())
}

impl ProjectStore {
    /// Operational task-state write, explicitly exempt from audit: the task row
    /// records execution progress/errors only, not project or accounting data.
    pub fn upsert_task(&mut self, row: &TaskRow) -> Result<(), StoreError> {
        self.write_task_state(|tx| upsert_task_sql(tx, row))
    }

    pub fn task(&self, id: TaskId) -> Result<Option<TaskRow>, StoreError> {
        let row = self
            .conn
            .query_row(
                "SELECT id, kind, state, error, metrics FROM task WHERE id = ?1",
                params![id.0.to_string()],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, Option<String>>(3)?,
                        r.get::<_, Option<String>>(4)?,
                    ))
                },
            )
            .optional()?;
        let Some((_, kind, state, error, metrics)) = row else {
            return Ok(None);
        };
        Ok(Some(TaskRow {
            id,
            kind,
            state,
            error,
            metrics,
        }))
    }

    pub fn list_tasks(&self) -> Result<Vec<TaskRow>, StoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, kind, state, error, metrics FROM task ORDER BY rowid")?;
        let mut rows = stmt.query([])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            let id_text: String = row.get(0)?;
            let id = TaskId(
                id_text
                    .parse()
                    .map_err(|_| StoreError::Encoding("bad task id".into()))?,
            );
            out.push(TaskRow {
                id,
                kind: row.get(1)?,
                state: row.get(2)?,
                error: row.get(3)?,
                metrics: row.get(4)?,
            });
        }
        Ok(out)
    }

    /// Mark any Running/Cancelling tasks as Failed(Interrupted) after a restart.
    /// Exempt from audit for the same reason as [`Self::upsert_task`].
    pub fn interrupt_running_tasks(&mut self) -> Result<u64, StoreError> {
        self.write_task_state(|tx| {
            let n = tx.execute(
                "UPDATE task SET state = 'failed', error = 'Interrupted'
                 WHERE state IN ('running', 'cancelling')",
                [],
            )?;
            u64::try_from(n).map_err(|_| StoreError::Encoding("negative count".into()))
        })
    }
}

impl Tx<'_> {
    pub fn upsert_task(&mut self, row: &TaskRow) -> Result<(), StoreError> {
        upsert_task_sql(&self.tx, row)
    }
}
