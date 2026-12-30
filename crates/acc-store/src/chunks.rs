use crate::StoreError;
use acc_model::{ColumnId, Sha256};
use rusqlite::{Connection, Transaction, params};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct ChunkPayload {
    data: Vec<u8>,
}

fn encode(raw: &[u8]) -> Result<(Vec<u8>, Sha256), StoreError> {
    let postcard_bytes = postcard::to_allocvec(&ChunkPayload { data: raw.to_vec() })
        .map_err(|e| StoreError::Encoding(e.to_string()))?;
    let compressed = zstd::stream::encode_all(std::io::Cursor::new(postcard_bytes), 3)?;
    Ok((compressed, Sha256::digest(raw)))
}

fn decode(blob: &[u8], checksum: &[u8]) -> Result<Vec<u8>, StoreError> {
    let expected: [u8; 32] = checksum
        .try_into()
        .map_err(|_| StoreError::Encoding("bad checksum length".into()))?;
    let decompressed = zstd::stream::decode_all(std::io::Cursor::new(blob))?;
    let payload: ChunkPayload =
        postcard::from_bytes(&decompressed).map_err(|e| StoreError::Encoding(e.to_string()))?;
    if Sha256::digest(&payload.data).0 != expected {
        return Err(StoreError::Encoding("chunk checksum mismatch".into()));
    }
    Ok(payload.data)
}

pub fn put(
    tx: &Transaction<'_>,
    column: ColumnId,
    chunk_no: u32,
    raw: &[u8],
) -> Result<(), StoreError> {
    let (data, checksum) = encode(raw)?;
    tx.execute(
        "INSERT INTO column_chunk(column_id, chunk_no, data, checksum) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(column_id, chunk_no) DO UPDATE SET data=excluded.data, checksum=excluded.checksum",
        params![column.0.to_string(), i64::from(chunk_no), data, checksum.0.as_slice()],
    )?;
    Ok(())
}

pub fn read(conn: &Connection, column: ColumnId, chunk_no: u32) -> Result<Vec<u8>, StoreError> {
    let row: (Vec<u8>, Vec<u8>) = conn.query_row(
        "SELECT data, checksum FROM column_chunk WHERE column_id = ?1 AND chunk_no = ?2",
        params![column.0.to_string(), i64::from(chunk_no)],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    decode(&row.0, &row.1).map_err(|_| StoreError::ChunkCorrupt {
        column: column.0.to_string(),
        chunk_no,
    })
}

/// Verify every stored chunk; returns the number checked.
pub fn verify_all(conn: &Connection) -> Result<usize, StoreError> {
    let mut stmt = conn.prepare("SELECT column_id, chunk_no, data, checksum FROM column_chunk")?;
    let mut rows = stmt.query([])?;
    let mut count = 0usize;
    while let Some(row) = rows.next()? {
        let column: String = row.get(0)?;
        let chunk_i64: i64 = row.get(1)?;
        let chunk_no =
            u32::try_from(chunk_i64).map_err(|_| StoreError::Encoding("bad chunk_no".into()))?;
        let data: Vec<u8> = row.get(2)?;
        let checksum: Vec<u8> = row.get(3)?;
        if decode(&data, &checksum).is_err() {
            return Err(StoreError::ChunkCorrupt { column, chunk_no });
        }
        count += 1;
    }
    Ok(count)
}
