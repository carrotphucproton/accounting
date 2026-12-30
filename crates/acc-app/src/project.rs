use acc_engine::propose_table;
use acc_ingest::{
    CancelToken, CollectingSink, Limits, ProjectDirs, RawSheet, StoredSource, guard_and_store,
    reader_for,
};
use acc_model::{
    AuditEvent, DatasetId, DatasetRow, ModelError, Page, PageReq, RawValue, Revision,
    TableProposal, TableSpec,
};
use acc_store::{ProjectStore, StoreError};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct ServiceError {
    pub code: String,
    pub message_key: &'static str,
}

impl ServiceError {
    fn new(code: &str, message_key: &'static str) -> Self {
        Self {
            code: code.to_string(),
            message_key,
        }
    }
}

impl From<acc_ingest::IngestError> for ServiceError {
    fn from(value: acc_ingest::IngestError) -> Self {
        Self::new(value.code(), value.message_key())
    }
}

impl From<StoreError> for ServiceError {
    fn from(value: StoreError) -> Self {
        let code = match &value {
            StoreError::ReadOnly
            | StoreError::Locked
            | StoreError::TamperDetected(_)
            | StoreError::ChunkCorrupt { .. } => "STO-8000",
            StoreError::Model(_)
            | StoreError::Sqlite(_)
            | StoreError::Io(_)
            | StoreError::Encoding(_)
            | StoreError::NewerSchema { .. } => "STO-8001",
        };
        Self::new(code, "error.store")
    }
}

impl From<ModelError> for ServiceError {
    fn from(_: ModelError) -> Self {
        Self::new("USR-1001", "error.dataset.spec")
    }
}

#[derive(Clone, Debug)]
pub struct SheetView {
    pub sheet_id: String,
    pub name: String,
    pub hidden: bool,
    pub cells: u64,
    pub status: &'static str,
    pub error_code: Option<String>,
    pub warnings: Vec<&'static str>,
}

#[derive(Clone, Debug)]
pub struct SourceView {
    pub source_id: String,
    pub name: String,
    pub sha256: String,
    pub sheets: Vec<SheetView>,
}

#[derive(Clone, Debug)]
pub struct PreviewCell {
    pub row: u32,
    pub col: u16,
    pub value: String,
    pub formula: Option<String>,
}

struct SourceSession {
    stored: StoredSource,
    workbook: acc_ingest::RawWorkbook,
    sheet_ids: HashMap<String, String>,
    preview_cells: HashMap<String, Vec<PreviewCell>>,
    reports: Vec<acc_ingest::SheetReport>,
    warnings: Vec<&'static str>,
}

pub struct ProjectSession {
    root: PathBuf,
    dirs: ProjectDirs,
    store: ProjectStore,
    name: String,
    sources: HashMap<String, SourceSession>,
    sheets: HashMap<String, String>,
    tasks: HashMap<String, String>,
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 80
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn now_text() -> String {
    chrono::Utc::now().to_rfc3339()
}

impl ProjectSession {
    pub fn create(root: &Path, name: &str) -> Result<Self, ServiceError> {
        if !valid_name(name) {
            return Err(ServiceError::new("USR-1000", "error.project.name"));
        }
        let project_root = root.join(name);
        let dirs = ProjectDirs::new(&project_root);
        dirs.ensure()?;
        let store = ProjectStore::open(project_root.join("project.db"))?;
        Ok(Self {
            root: project_root,
            dirs,
            store,
            name: name.to_string(),
            sources: HashMap::new(),
            sheets: HashMap::new(),
            tasks: HashMap::new(),
        })
    }

    pub fn open(root: &Path, name: &str) -> Result<Self, ServiceError> {
        if !valid_name(name) {
            return Err(ServiceError::new("USR-1000", "error.project.name"));
        }
        let project_root = root.join(name);
        if !project_root.exists() {
            return Err(ServiceError::new("USR-1000", "error.project.not_found"));
        }
        let dirs = ProjectDirs::new(&project_root);
        let store = ProjectStore::open(project_root.join("project.db"))?;
        Ok(Self {
            root: project_root,
            dirs,
            store,
            name: name.to_string(),
            sources: HashMap::new(),
            sheets: HashMap::new(),
            tasks: HashMap::new(),
        })
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    #[must_use]
    pub fn dirs(&self) -> &ProjectDirs {
        &self.dirs
    }

    pub fn import_files(&mut self, paths: &[PathBuf]) -> Result<String, ServiceError> {
        let limits = Limits::default();
        let mut staged_sources = Vec::new();
        let mut staged_sheets = Vec::new();
        for path in paths {
            let stored = guard_and_store(path, &self.dirs, &limits)?;
            let reader = reader_for(stored.format);
            let mut sink = CollectingSink::new(false);
            let report = reader.read(&stored, &mut sink, &CancelToken::new())?;
            let workbook = sink.into_workbook();
            let source_id = new_id();
            let mut sheet_ids = HashMap::new();
            let mut preview_cells = HashMap::new();
            for sheet in &workbook.sheets {
                let sid = new_id();
                sheet_ids.insert(sid.clone(), sheet.meta.name.clone());
                staged_sheets.push((sid.clone(), sheet.meta.name.clone()));
                let mut cells: Vec<PreviewCell> = sheet
                    .cells
                    .iter()
                    .map(|cell| PreviewCell {
                        row: cell.row,
                        col: cell.col,
                        value: preview_value(&cell.value),
                        formula: cell.formula.as_ref().map(|f| f.text.to_string()),
                    })
                    .collect();
                cells.sort_by_key(|c| (c.row, c.col));
                preview_cells.insert(sid, cells);
            }
            let mut warnings = Vec::new();
            for warning in &report.warnings {
                warnings.push(warning.code());
            }
            staged_sources.push((
                source_id,
                SourceSession {
                    stored,
                    workbook,
                    sheet_ids,
                    preview_cells,
                    reports: report.sheets,
                    warnings,
                },
            ));
        }
        for (id, name) in staged_sheets {
            self.sheets.insert(id, name);
        }
        for (id, source) in staged_sources {
            self.sources.insert(id, source);
        }
        let task_id = new_id();
        self.tasks.insert(task_id.clone(), "succeeded".into());
        Ok(task_id)
    }

    #[must_use]
    pub fn sources(&self) -> Vec<SourceView> {
        let mut out = Vec::new();
        let mut ids: Vec<&String> = self.sources.keys().collect();
        ids.sort();
        for source_id in ids {
            if let Some(source) = self.sources.get(source_id) {
                let sheets = source
                    .reports
                    .iter()
                    .map(|report| {
                        let sheet_id = source
                            .sheet_ids
                            .iter()
                            .find_map(|(id, name)| (name == &report.name).then(|| id.clone()))
                            .unwrap_or_default();
                        let hidden = source
                            .workbook
                            .sheets
                            .iter()
                            .find(|s| s.meta.name == report.name)
                            .is_some_and(|s| {
                                s.meta.visibility != acc_model::SheetVisibility::Visible
                            });
                        SheetView {
                            sheet_id,
                            name: report.name.clone(),
                            hidden,
                            cells: report.cells,
                            status: match report.status {
                                acc_ingest::SheetStatus::Ok => "ok",
                                acc_ingest::SheetStatus::Failed => "failed",
                            },
                            error_code: report.error_code.map(str::to_string),
                            warnings: source.warnings.clone(),
                        }
                    })
                    .collect();
                out.push(SourceView {
                    source_id: source_id.clone(),
                    name: source.stored.original_name.clone(),
                    sha256: source.stored.sha256.to_string(),
                    sheets,
                });
            }
        }
        out
    }

    fn sheet_by_id(&self, sheet_id: &str) -> Option<(&SourceSession, &RawSheet)> {
        for source in self.sources.values() {
            if let Some(name) = source.sheet_ids.get(sheet_id)
                && let Some(sheet) = source.workbook.sheets.iter().find(|s| &s.meta.name == name)
            {
                return Some((source, sheet));
            }
        }
        None
    }

    pub fn sheet_preview(
        &self,
        sheet_id: &str,
        req: PageReq,
    ) -> Result<Page<PreviewCell>, ServiceError> {
        let (source, _) = self
            .sheet_by_id(sheet_id)
            .ok_or_else(|| ServiceError::new("USR-1000", "error.sheet.not_found"))?;
        let cells = source
            .preview_cells
            .get(sheet_id)
            .ok_or_else(|| ServiceError::new("USR-1000", "error.sheet.not_found"))?;
        let total = u64::try_from(cells.len())
            .map_err(|_| ServiceError::new("INT-9000", "error.internal"))?;
        let offset = usize::try_from(req.offset).unwrap_or(0);
        let limit = usize::try_from(req.limit).unwrap_or(0);
        let start = offset.min(cells.len());
        let end = start.saturating_add(limit).min(cells.len());
        let items = cells.get(start..end).unwrap_or(&[]).to_vec();
        Ok(Page {
            items,
            total,
            offset: req.offset,
            limit: req.limit,
        })
    }

    pub fn table_proposal(&self, sheet_id: &str) -> Result<Vec<TableProposal>, ServiceError> {
        let (_, sheet) = self
            .sheet_by_id(sheet_id)
            .ok_or_else(|| ServiceError::new("USR-1000", "error.sheet.not_found"))?;
        Ok(vec![propose_table(sheet)])
    }

    pub fn confirm_table(&mut self, spec: &TableSpec) -> Result<String, ServiceError> {
        if self.store.dataset_exists(spec.dataset)? {
            return Err(ServiceError::new("USR-1001", "error.dataset.duplicate"));
        }
        let (source_hash, dataset) = {
            let (source, sheet) = self
                .sheet_by_id(&spec.sheet.0.to_string())
                .ok_or_else(|| ServiceError::new("USR-1000", "error.sheet.not_found"))?;
            let (dataset, _accounting) = acc_ingest::build_dataset(sheet, spec)?;
            (source.stored.sha256, dataset)
        };
        let event = AuditEvent::ImportCommitted {
            dataset: dataset.id,
            source_hash,
        };
        self.store.write_event(
            &event,
            &now_text(),
            "user",
            env!("CARGO_PKG_VERSION"),
            |tx| tx.save_dataset(&dataset),
        )?;
        let task_id = new_id();
        self.tasks.insert(task_id.clone(), "succeeded".into());
        Ok(task_id)
    }

    pub fn dataset_page(
        &self,
        dataset: DatasetId,
        revision: Revision,
        req: PageReq,
    ) -> Result<Page<DatasetRow>, ServiceError> {
        Ok(self.store.dataset_page(dataset, revision, req)?)
    }

    #[must_use]
    pub fn task_state(&self, task_id: &str) -> Option<String> {
        self.tasks.get(task_id).cloned()
    }

    pub fn proposals_for_source(
        &self,
        source_id: &str,
    ) -> Result<Vec<TableProposal>, ServiceError> {
        let source = self
            .sources
            .get(source_id)
            .ok_or_else(|| ServiceError::new("USR-1000", "error.source.not_found"))?;
        let mut out = Vec::new();
        for sheet in &source.workbook.sheets {
            out.push(propose_table(sheet));
        }
        Ok(out)
    }
}

fn new_id() -> String {
    acc_model::TaskId::new_random().0.to_string()
}

fn preview_value(value: &RawValue) -> String {
    match value {
        RawValue::Empty => String::new(),
        RawValue::Text(s) => s.to_string(),
        RawValue::Number(n) => n.to_string(),
        RawValue::Bool(b) => b.to_string(),
        RawValue::DateSerial(n) => n.to_string(),
        RawValue::IsoDateTime(s) => s.to_string(),
        RawValue::Error(e) => format!("{e:?}"),
        RawValue::Unknown(s) => s.to_string(),
    }
}
