use crate::{ProjectStore, StoreError, Tx, chunks};
use acc_model::{
    CellMetadata, Column, ColumnData, ColumnValues, Dataset, DatasetId, DatasetRow, DatasetView,
    Normalized, Page, PageReq, Region, Revision, RowClass, RowId, Sha256, SheetId,
};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, serde::Serialize)]
pub struct DatasetSummary {
    pub id: String,
    pub head_revision: u32,
    pub row_count: u64,
}

const CHUNK_ROWS: usize = 4096;

#[derive(Serialize, Deserialize)]
struct StoredChunk {
    values: ColumnValues,
    sparse: BTreeMap<u32, CellMetadata>,
}

#[derive(Serialize, Deserialize)]
struct DatasetSpec {
    column_order: Vec<String>,
}

fn encoding(message: impl Into<String>) -> StoreError {
    StoreError::Encoding(message.into())
}

fn u32_from_i64(value: i64) -> Result<u32, StoreError> {
    u32::try_from(value).map_err(|_| encoding("integer out of range"))
}

fn i64_from_usize(value: usize) -> Result<i64, StoreError> {
    i64::try_from(value).map_err(|_| encoding("count overflow"))
}

impl Tx<'_> {
    /// Persist one base dataset and its chunks inside the current transaction.
    pub fn save_dataset(&mut self, d: &Dataset) -> Result<(), StoreError> {
        if d.cells.len() != d.columns.len()
            || d.source_rows.len() != d.row_classes.len()
            || d.cells
                .iter()
                .any(|cell| cell.values.len() != d.source_rows.len())
        {
            return Err(encoding("dataset shape mismatch"));
        }
        let region = serde_json::to_string(&d.region).map_err(|e| encoding(e.to_string()))?;
        let spec = serde_json::to_string(&DatasetSpec {
            column_order: d.columns.iter().map(|c| c.id.0.to_string()).collect(),
        })
        .map_err(|e| encoding(e.to_string()))?;
        self.tx.execute(
            "INSERT OR IGNORE INTO worksheet(id, file_id, name, idx, hidden)
             VALUES (?1, NULL, NULL, 0, 0)",
            params![d.sheet.0.to_string()],
        )?;
        self.tx.execute(
            "INSERT INTO dataset(id, sheet_id, region, spec, base_hash, row_count, head_revision)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0)",
            params![
                d.id.0.to_string(),
                d.sheet.0.to_string(),
                region,
                spec,
                d.base_hash.0.as_slice(),
                i64_from_usize(d.source_rows.len())?
            ],
        )?;
        for column in &d.columns {
            let spec = serde_json::to_string(column).map_err(|e| encoding(e.to_string()))?;
            self.tx.execute(
                "INSERT INTO data_column(id, dataset_id, source_col, header, spec)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    column.id.0.to_string(),
                    d.id.0.to_string(),
                    i64::from(column.source_col),
                    column.header.as_ref(),
                    spec
                ],
            )?;
        }
        for (idx, (source_row, class)) in d.source_rows.iter().zip(d.row_classes.iter()).enumerate()
        {
            self.tx.execute(
                "INSERT INTO row_record(dataset_id, row_id, source_row, row_class, reason)
                 VALUES (?1, ?2, ?3, ?4, NULL)",
                params![
                    d.id.0.to_string(),
                    i64_from_usize(idx)?,
                    i64::from(*source_row),
                    class.tag()
                ],
            )?;
        }
        for (column, data) in d.columns.iter().zip(d.cells.iter()) {
            let total = data.values.len();
            let mut chunk_no: u32 = 0;
            let mut start = 0usize;
            while start < total {
                let end = (start + CHUNK_ROWS).min(total);
                let values = data.values.slice(start, end);
                let mut sparse = BTreeMap::new();
                for (idx, meta) in &data.sparse {
                    let idx_usize = usize::try_from(*idx).map_err(|_| encoding("row id"))?;
                    if idx_usize >= start && idx_usize < end {
                        sparse.insert(*idx, meta.clone());
                    }
                }
                let chunk = StoredChunk { values, sparse };
                let bytes = serde_json::to_vec(&chunk).map_err(|e| encoding(e.to_string()))?;
                self.put_chunk(column.id, chunk_no, &bytes)?;
                chunk_no = chunk_no
                    .checked_add(1)
                    .ok_or_else(|| encoding("chunk number overflow"))?;
                start = end;
            }
        }
        Ok(())
    }
}

fn read_base_hash(blob: &[u8]) -> Result<Sha256, StoreError> {
    let bytes: [u8; 32] = blob
        .try_into()
        .map_err(|_| encoding("bad base hash length"))?;
    Ok(Sha256(bytes))
}

impl ProjectStore {
    pub fn list_datasets(&self) -> Result<Vec<DatasetSummary>, StoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, head_revision, row_count FROM dataset ORDER BY id")?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (id, head, count) = row?;
            out.push(DatasetSummary {
                id,
                head_revision: u32_from_i64(head)?,
                row_count: u64::try_from(count).map_err(|_| encoding("negative row count"))?,
            });
        }
        Ok(out)
    }

    pub fn load_view(
        &self,
        dataset: DatasetId,
        revision: Revision,
    ) -> Result<DatasetView, StoreError> {
        let row: Option<(String, String, String, Vec<u8>, i64)> = self
            .conn
            .query_row(
                "SELECT sheet_id, region, spec, base_hash, head_revision FROM dataset WHERE id = ?1",
                params![dataset.0.to_string()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .optional()?;
        let Some((sheet_id, region_text, spec_text, base_blob, head)) = row else {
            return Err(encoding("dataset not found"));
        };
        let dataset_spec: DatasetSpec =
            serde_json::from_str(&spec_text).map_err(|e| encoding(e.to_string()))?;
        let head_revision = Revision(u32_from_i64(head)?);
        if revision != Revision(0) {
            return Err(encoding("revision not found"));
        }
        let sheet = SheetId::parse_str(&sheet_id)?;
        let region: Region =
            serde_json::from_str(&region_text).map_err(|e| encoding(e.to_string()))?;
        let base_hash = read_base_hash(&base_blob)?;

        let mut stmt = self
            .conn
            .prepare("SELECT id, spec FROM data_column WHERE dataset_id = ?1")?;
        let rows: Vec<Result<(String, String), rusqlite::Error>> = stmt
            .query_map(params![dataset.0.to_string()], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?
            .collect();
        let mut by_id: BTreeMap<String, Column> = BTreeMap::new();
        for row in rows {
            let (id, text): (String, String) = row?;
            let column: Column =
                serde_json::from_str(&text).map_err(|e| encoding(e.to_string()))?;
            by_id.insert(id, column);
        }
        let mut columns = Vec::with_capacity(dataset_spec.column_order.len());
        for id in &dataset_spec.column_order {
            let column = by_id
                .remove(id)
                .ok_or_else(|| encoding("dataset column order mismatch"))?;
            columns.push(column);
        }
        if !by_id.is_empty() {
            return Err(encoding("dataset has extra columns"));
        }

        let mut cells = Vec::new();
        let mut source_rows = Vec::new();
        let mut row_classes = Vec::new();
        let mut record_stmt = self.conn.prepare(
            "SELECT source_row, row_class FROM row_record WHERE dataset_id = ?1 ORDER BY row_id",
        )?;
        let records: Vec<Result<(i64, String), rusqlite::Error>> = record_stmt
            .query_map(params![dataset.0.to_string()], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })?
            .collect();
        for record in records {
            let (source_row, class): (i64, String) = record?;
            let source_row = u32_from_i64(source_row)?;
            let class = RowClass::parse_tag(&class).ok_or_else(|| encoding("bad row class"))?;
            source_rows.push(source_row);
            row_classes.push(class);
        }

        for column in &columns {
            let mut chunk_stmt = self.conn.prepare(
                "SELECT chunk_no FROM column_chunk WHERE column_id = ?1 ORDER BY chunk_no",
            )?;
            let chunk_rows = chunk_stmt
                .query_map(params![column.id.0.to_string()], |row| row.get::<_, i64>(0))?;
            let mut values: Option<ColumnValues> = None;
            let mut sparse = BTreeMap::new();
            for chunk_no in chunk_rows {
                let chunk_no = u32_from_i64(chunk_no?)?;
                let bytes = chunks::read(&self.conn, column.id, chunk_no)?;
                let decoded: StoredChunk =
                    serde_json::from_slice(&bytes).map_err(|e| encoding(e.to_string()))?;
                match &mut values {
                    Some(existing) => existing
                        .append(decoded.values)
                        .map_err(|_| encoding("chunk type mismatch"))?,
                    None => values = Some(decoded.values),
                }
                sparse.extend(decoded.sparse);
            }
            let values = values.ok_or_else(|| encoding("dataset column has no chunks"))?;
            cells.push(ColumnData { values, sparse });
        }
        if cells.len() != columns.len() {
            return Err(encoding("dataset columns incomplete"));
        }
        let dataset = Dataset {
            id: dataset,
            sheet,
            region,
            columns,
            source_rows,
            row_classes,
            cells,
            base_hash,
        };
        if dataset.content_hash() != base_hash {
            return Err(StoreError::TamperDetected(
                "dataset base hash mismatch".into(),
            ));
        }
        Ok(DatasetView {
            dataset,
            revision,
            head_revision,
        })
    }

    pub fn dataset_exists(&self, dataset: DatasetId) -> Result<bool, StoreError> {
        let found: Option<i64> = self
            .conn
            .query_row(
                "SELECT 1 FROM dataset WHERE id = ?1",
                params![dataset.0.to_string()],
                |row| row.get(0),
            )
            .optional()?;
        Ok(found.is_some())
    }

    pub fn dataset_page(
        &self,
        dataset: DatasetId,
        revision: Revision,
        req: PageReq,
    ) -> Result<Page<DatasetRow>, StoreError> {
        let view = self.load_view(dataset, revision)?;
        let total = view.dataset.source_rows.len();
        let total_u64 = u64::try_from(total).map_err(|_| encoding("row count overflow"))?;
        let offset = usize::try_from(req.offset).map_err(|_| encoding("offset overflow"))?;
        let limit = usize::try_from(req.limit).map_err(|_| encoding("limit overflow"))?;
        let start = offset.min(total);
        let end = start.saturating_add(limit).min(total);
        let mut items = Vec::new();
        for idx in start..end {
            let mut values: Vec<Normalized> = Vec::with_capacity(view.dataset.columns.len());
            for (column, data) in view.dataset.columns.iter().zip(view.dataset.cells.iter()) {
                values.push(
                    data.values
                        .normalized_at(idx, column.norm.currency.as_ref()),
                );
            }
            items.push(DatasetRow {
                row_id: RowId(u32::try_from(idx).map_err(|_| encoding("row id overflow"))?),
                source_row: view.dataset.source_rows.get(idx).copied().unwrap_or(0),
                class: view
                    .dataset
                    .row_classes
                    .get(idx)
                    .copied()
                    .unwrap_or(RowClass::Blank),
                values,
            });
        }
        Ok(Page {
            items,
            total: total_u64,
            offset: req.offset,
            limit: req.limit,
        })
    }
}
