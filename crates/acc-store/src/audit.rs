use crate::StoreError;
use acc_model::Sha256;
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::Serialize;
use serde_json::Value;

const GENESIS: [u8; 32] = [0u8; 32];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditRecord {
    pub seq: u64,
    pub hash: Sha256,
}

#[derive(Serialize)]
struct AuditBody<'a> {
    #[serde(rename = "type")]
    kind: &'a str,
    at: &'a str,
    actor: &'a str,
    #[serde(rename = "engineVersion")]
    engine_version: &'a str,
    payload: &'a Value,
}

fn event_hash(prev: &[u8; 32], body: &str) -> Sha256 {
    let mut input = Vec::with_capacity(32 + body.len());
    input.extend_from_slice(prev);
    input.extend_from_slice(body.as_bytes());
    Sha256::digest(&input)
}

/// Append one audit event inside the caller's transaction.
pub fn append(
    tx: &Transaction<'_>,
    kind: &str,
    at: &str,
    actor: &str,
    engine_version: &str,
    payload: &Value,
) -> Result<AuditRecord, StoreError> {
    let last: Option<(i64, Vec<u8>)> = tx
        .query_row(
            "SELECT seq, hash FROM audit_event ORDER BY seq DESC LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let (seq, prev) = match last {
        Some((last_seq, last_hash)) => {
            let prev: [u8; 32] = last_hash
                .try_into()
                .map_err(|_| StoreError::TamperDetected("bad previous hash length".into()))?;
            let next = u64::try_from(last_seq)
                .map_err(|_| StoreError::Encoding("negative audit seq".into()))?
                + 1;
            (next, prev)
        }
        None => (1u64, GENESIS),
    };
    let body = serde_json::to_string(&AuditBody {
        kind,
        at,
        actor,
        engine_version,
        payload,
    })
    .map_err(|e| StoreError::Encoding(e.to_string()))?;
    let hash = event_hash(&prev, &body);
    let seq_i64 = i64::try_from(seq).map_err(|_| StoreError::Encoding("seq overflow".into()))?;
    tx.execute(
        "INSERT INTO audit_event(seq, at, type, body, prev_hash, hash) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![seq_i64, at, kind, body, prev.as_slice(), hash.0.as_slice()],
    )?;
    tx.execute(
        "INSERT INTO audit_head(singleton, seq, hash) VALUES (1, ?1, ?2)
         ON CONFLICT(singleton) DO UPDATE SET seq=excluded.seq, hash=excluded.hash",
        params![seq_i64, hash.0.as_slice()],
    )?;
    Ok(AuditRecord { seq, hash })
}

/// Verify the full audit chain from genesis. Returns the number of events.
pub fn verify(conn: &Connection) -> Result<u64, StoreError> {
    let mut stmt =
        conn.prepare("SELECT seq, prev_hash, body, hash FROM audit_event ORDER BY seq ASC")?;
    let mut rows = stmt.query([])?;
    let mut running: [u8; 32] = GENESIS;
    let mut expected: u64 = 1;
    let mut count: u64 = 0;
    while let Some(row) = rows.next()? {
        let seq: i64 = row.get(0)?;
        let seq =
            u64::try_from(seq).map_err(|_| StoreError::TamperDetected("negative seq".into()))?;
        if seq != expected {
            return Err(StoreError::TamperDetected(format!(
                "expected seq {expected}, found {seq}"
            )));
        }
        let prev_blob: Vec<u8> = row.get(1)?;
        let prev: [u8; 32] = prev_blob
            .try_into()
            .map_err(|_| StoreError::TamperDetected(format!("bad prev_hash at seq {seq}")))?;
        if prev != running {
            return Err(StoreError::TamperDetected(format!(
                "prev_hash mismatch at seq {seq}"
            )));
        }
        let body: String = row.get(2)?;
        let hash_blob: Vec<u8> = row.get(3)?;
        let stored: [u8; 32] = hash_blob
            .try_into()
            .map_err(|_| StoreError::TamperDetected(format!("bad hash at seq {seq}")))?;
        let computed = event_hash(&prev, &body);
        if computed.0 != stored {
            return Err(StoreError::TamperDetected(format!(
                "hash mismatch at seq {seq}"
            )));
        }
        running = stored;
        expected += 1;
        count += 1;
    }
    let head: Option<(i64, Vec<u8>)> = conn
        .query_row(
            "SELECT seq, hash FROM audit_head WHERE singleton = 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    if count == 0 {
        if head.is_some() {
            return Err(StoreError::TamperDetected(
                "audit head exists with no events".into(),
            ));
        }
        return Ok(0);
    }
    let Some((head_seq, head_hash)) = head else {
        return Err(StoreError::TamperDetected("audit head missing".into()));
    };
    let expected_seq = i64::try_from(count)
        .map_err(|_| StoreError::TamperDetected("audit count overflow".into()))?;
    if head_seq != expected_seq || head_hash.as_slice() != running.as_slice() {
        return Err(StoreError::TamperDetected(format!(
            "audit head mismatch: head seq {head_seq}, events {count}"
        )));
    }
    Ok(count)
}
