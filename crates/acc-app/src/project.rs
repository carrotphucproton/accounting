use acc_engine::{
    apply_decision_to_run, inspect, propose_table, reconcile, row_hash, suggest, validate_config,
};
use acc_export::{
    Destination, ExportColumn, ExportData, ExportOptions, ExportSheet, check_plan_current,
    plan as export_plan, write_verified,
};
use acc_ingest::{
    CancelToken, CollectingSink, Limits, ProjectDirs, RawSheet, StoredSource, guard_and_store,
    reader_for,
};
use acc_model::{
    AuditEvent, ColumnSpec, DatasetId, DatasetRow, DatasetView, Decision, ModelError, Normalized,
    Outcome, Page, PageReq, RawValue, ReconConfig, Revision, RunResult, TableProposal, TableSpec,
};
use acc_store::{AuditEntryView, BackupManifest, DatasetSummary, ProjectStore, StoreError};
use std::collections::BTreeMap;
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

pub struct QualityView {
    pub report: acc_model::QualityReport,
    pub suggestions: Vec<acc_model::Suggestion>,
}

#[derive(Clone)]
pub struct ReconRowView {
    pub row: u32,
    pub outcome: String,
    pub row_hash: String,
    pub values: Vec<(String, String)>,
}

pub struct ReconSummaryView {
    pub outcomes_a: BTreeMap<String, u64>,
    pub outcomes_b: BTreeMap<String, u64>,
    pub groups: usize,
    pub decision_seq: u64,
}

struct ReconRunState {
    config: acc_engine::ValidConfig,
    a: DatasetView,
    b: DatasetView,
    result: RunResult,
    seq: u64,
}

pub struct DatasetExport {
    pub data: ExportData,
    pub options: ExportOptions,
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
    recon_runs: HashMap<String, ReconRunState>,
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
            recon_runs: HashMap::new(),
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
            recon_runs: HashMap::new(),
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

    pub fn datasets(&self) -> Result<Vec<DatasetSummary>, ServiceError> {
        Ok(self.store.list_datasets()?)
    }

    pub fn audit(&self, limit: u32) -> Result<Vec<AuditEntryView>, ServiceError> {
        Ok(self.store.list_audit(limit)?)
    }

    fn table_spec_from_view(view: &DatasetView) -> TableSpec {
        TableSpec {
            dataset: view.dataset.id,
            sheet: view.dataset.sheet,
            region: view.dataset.region,
            header_row: 0,
            data_start_row: 1,
            total_rows: Vec::new(),
            date_1904: false,
            columns: view
                .dataset
                .columns
                .iter()
                .map(|c| ColumnSpec {
                    source_col: c.source_col,
                    header: c.header.clone(),
                    logical: c.logical,
                    norm: c.norm.clone(),
                })
                .collect(),
        }
    }

    fn parse_dataset_id(value: &str) -> Result<DatasetId, ServiceError> {
        DatasetId::parse_str(value)
            .map_err(|_| ServiceError::new("USR-1000", "error.dataset.not_found"))
    }

    pub fn quality_run(&self, dataset_id: &str) -> Result<QualityView, ServiceError> {
        let id = Self::parse_dataset_id(dataset_id)?;
        let view = self.store.load_view(id, Revision(0))?;
        let rules = acc_engine::RuleSet::builtin();
        let report = inspect(&view, &rules, &CancelToken::new()).map_err(engine_error)?;
        let suggestions = suggest(&view, &report.findings);
        Ok(QualityView {
            report,
            suggestions,
        })
    }

    fn load_recon_views(
        &self,
        cfg: &ReconConfig,
    ) -> Result<(DatasetView, DatasetView), ServiceError> {
        let a = self
            .store
            .load_view(cfg.side_a.dataset, cfg.side_a.revision)?;
        let b = self
            .store
            .load_view(cfg.side_b.dataset, cfg.side_b.revision)?;
        Ok((a, b))
    }

    pub fn recon_validate(&self, cfg: &ReconConfig) -> Result<(), ServiceError> {
        let (a, b) = self.load_recon_views(cfg)?;
        let spec_a = Self::table_spec_from_view(&a);
        let spec_b = Self::table_spec_from_view(&b);
        validate_config(cfg, &spec_a, &spec_b).map_err(engine_error)?;
        Ok(())
    }

    pub fn recon_start(&mut self, cfg: ReconConfig) -> Result<String, ServiceError> {
        let (a, b) = self.load_recon_views(&cfg)?;
        let spec_a = Self::table_spec_from_view(&a);
        let spec_b = Self::table_spec_from_view(&b);
        let valid = validate_config(&cfg, &spec_a, &spec_b).map_err(engine_error)?;
        let result = reconcile(&valid, &a, &b, &[], &CancelToken::new()).map_err(engine_error)?;
        let run_id = new_id();
        self.recon_runs.insert(
            run_id.clone(),
            ReconRunState {
                config: valid,
                a,
                b,
                result,
                seq: 0,
            },
        );
        self.tasks.insert(run_id.clone(), "succeeded".into());
        Ok(run_id)
    }

    fn recon_state(&self, run_id: &str) -> Result<&ReconRunState, ServiceError> {
        self.recon_runs
            .get(run_id)
            .ok_or_else(|| ServiceError::new("USR-1000", "error.run.not_found"))
    }

    pub fn recon_summary(&self, run_id: &str) -> Result<ReconSummaryView, ServiceError> {
        let run = self.recon_state(run_id)?;
        let outcomes_a = count_outcomes(&run.result.outcomes_a);
        let outcomes_b = count_outcomes(&run.result.outcomes_b);
        Ok(ReconSummaryView {
            outcomes_a,
            outcomes_b,
            groups: run.result.groups.len(),
            decision_seq: run.seq,
        })
    }

    pub fn recon_page(
        &self,
        run_id: &str,
        side: &str,
        outcome_filter: Option<&str>,
        req: PageReq,
    ) -> Result<Page<ReconRowView>, ServiceError> {
        let run = self.recon_state(run_id)?;
        let (view, outcomes) = if side == "a" {
            (&run.a, &run.result.outcomes_a)
        } else if side == "b" {
            (&run.b, &run.result.outcomes_b)
        } else {
            return Err(ServiceError::new("USR-1000", "error.run.side"));
        };
        let mut filtered = Vec::new();
        for item in outcomes {
            let outcome = outcome_name(item.outcome);
            if outcome_filter.is_some_and(|wanted| wanted != outcome) {
                continue;
            }
            let row_index = usize::try_from(item.row.0)
                .map_err(|_| ServiceError::new("INT-9000", "error.internal"))?;
            let mut values = Vec::with_capacity(view.dataset.columns.len());
            for (column, data) in view.dataset.columns.iter().zip(view.dataset.cells.iter()) {
                let normalized = data
                    .values
                    .normalized_at(row_index, column.norm.currency.as_ref());
                values.push((column.header.to_string(), display_normalized(&normalized)));
            }
            filtered.push(ReconRowView {
                row: item.row.0,
                outcome: outcome.to_string(),
                row_hash: row_hash(view, item.row)
                    .map(|hash| hash.to_string())
                    .unwrap_or_default(),
                values,
            });
        }
        let total = u64::try_from(filtered.len())
            .map_err(|_| ServiceError::new("INT-9000", "error.internal"))?;
        let offset = usize::try_from(req.offset).unwrap_or(0);
        let limit = usize::try_from(req.limit).unwrap_or(0);
        let start = offset.min(filtered.len());
        let end = start.saturating_add(limit).min(filtered.len());
        let items = filtered.get(start..end).unwrap_or(&[]).to_vec();
        Ok(Page {
            items,
            total,
            offset: req.offset,
            limit: req.limit,
        })
    }

    pub fn recon_decide(&mut self, run_id: &str, decision: Decision) -> Result<u64, ServiceError> {
        let run = self
            .recon_runs
            .get_mut(run_id)
            .ok_or_else(|| ServiceError::new("USR-1000", "error.run.not_found"))?;
        let (result, _delta) =
            apply_decision_to_run(&run.config, &run.a, &run.b, &run.result, &decision)
                .map_err(engine_error)?;
        run.result = result;
        run.seq = run
            .seq
            .checked_add(1)
            .ok_or_else(|| ServiceError::new("INT-9000", "error.internal"))?;
        Ok(run.seq)
    }

    pub fn export_data(
        &self,
        dataset_id: &str,
        revision: u32,
    ) -> Result<DatasetExport, ServiceError> {
        let id = Self::parse_dataset_id(dataset_id)?;
        let view = self.store.load_view(id, Revision(revision))?;
        let columns = view
            .dataset
            .columns
            .iter()
            .map(|column| ExportColumn {
                header: column.header.to_string(),
            })
            .collect::<Vec<_>>();
        let mut rows = Vec::with_capacity(view.dataset.source_rows.len());
        for row_index in 0..view.dataset.source_rows.len() {
            let mut row = Vec::with_capacity(view.dataset.columns.len());
            for (column, data) in view.dataset.columns.iter().zip(view.dataset.cells.iter()) {
                row.push(
                    data.values
                        .normalized_at(row_index, column.norm.currency.as_ref()),
                );
            }
            rows.push(row);
        }
        let data = ExportData {
            sheets: vec![ExportSheet {
                name: "Dataset".into(),
                columns,
                rows,
            }],
        };
        let mut protected_paths = vec![self.root.join("project.db")];
        let mut protected_hashes = Vec::new();
        for source in self.sources.values() {
            protected_paths.push(source.stored.stored_path.clone());
            protected_hashes.push(source.stored.sha256);
        }
        if let Ok(entries) = std::fs::read_dir(self.root.join("sources")) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                    continue;
                };
                if let Ok(hash) = name.parse::<acc_model::Sha256>() {
                    if !protected_paths.iter().any(|item| item == &path) {
                        protected_paths.push(path);
                    }
                    if !protected_hashes.contains(&hash) {
                        protected_hashes.push(hash);
                    }
                }
            }
        }
        let options = ExportOptions {
            included_scope: Some(format!("dataset:{dataset_id}@{revision}")),
            data_revision: Some(u64::from(revision)),
            decision_seq: None,
            protected_paths,
            protected_hashes,
        };
        Ok(DatasetExport { data, options })
    }

    pub fn plan_export(
        &self,
        dataset_id: &str,
        revision: u32,
    ) -> Result<acc_export::ExportPlan, ServiceError> {
        let export = self.export_data(dataset_id, revision)?;
        export_plan(&export.data, &export.options).map_err(export_error)
    }

    pub fn check_export_plan(
        &self,
        plan: &acc_export::ExportPlan,
        dataset_id: &str,
        revision: u32,
    ) -> Result<(), ServiceError> {
        let export = self.export_data(dataset_id, revision)?;
        check_plan_current(plan, &export.data, &export.options).map_err(export_error)?;
        let id = Self::parse_dataset_id(dataset_id)?;
        let view = self.store.load_view(id, Revision(revision))?;
        if u64::from(view.head_revision.0) != u64::from(revision) {
            return Err(ServiceError {
                code: "EXP-7004".into(),
                message_key: "error.export.stale_plan",
            });
        }
        Ok(())
    }

    pub fn write_export(
        &mut self,
        plan: &acc_export::ExportPlan,
        dest: &std::path::Path,
    ) -> Result<acc_export::ExportManifest, ServiceError> {
        let manifest = write_verified(plan, &Destination::new(dest), &CancelToken::new())
            .map_err(export_error)?;
        let name = dest
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("export.xlsx");
        let event = AuditEvent::ExportCompleted {
            file_name: name.into(),
            sha256: manifest.file_hash,
        };
        self.store.write_event(
            &event,
            &now_text(),
            "user",
            env!("CARGO_PKG_VERSION"),
            |_| Ok(()),
        )?;
        Ok(manifest)
    }

    pub fn backup_default(&mut self) -> Result<(String, BackupManifest), ServiceError> {
        let dir = self.root.join("backups");
        std::fs::create_dir_all(&dir).map_err(|_| ServiceError::new("STO-8001", "error.backup"))?;
        let base = format!("backup-{}", chrono::Utc::now().format("%Y%m%d-%H%M%S"));
        let mut serial = 0u32;
        let name = loop {
            let candidate = if serial == 0 {
                format!("{base}.zip")
            } else {
                format!("{base}-{serial}.zip")
            };
            if !dir.join(&candidate).exists() {
                break candidate;
            }
            serial = serial
                .checked_add(1)
                .ok_or_else(|| ServiceError::new("STO-8001", "error.backup"))?;
        };
        let dest = dir.join(&name);
        let manifest = self.backup(&dest)?;
        Ok((name, manifest))
    }

    pub fn backup(&mut self, dest: &Path) -> Result<BackupManifest, ServiceError> {
        Ok(self
            .store
            .backup_to(dest, &now_text(), "user", env!("CARGO_PKG_VERSION"))?)
    }

    pub fn prepare_export_data(
        &self,
        dataset_id: &str,
        revision: u32,
    ) -> Result<DatasetExport, ServiceError> {
        self.export_data(dataset_id, revision)
    }
}

fn engine_error(error: acc_engine::RuleError) -> ServiceError {
    ServiceError {
        code: error.code.to_string(),
        message_key: "error.engine",
    }
}

fn export_error(error: acc_export::ExportError) -> ServiceError {
    ServiceError {
        code: error.code.to_string(),
        message_key: "error.export",
    }
}

fn outcome_name(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Matched => "matched",
        Outcome::GroupMatched => "group_matched",
        Outcome::PendingReview => "pending_review",
        Outcome::Conflict => "conflict",
        Outcome::Ambiguous => "ambiguous",
        Outcome::Potential => "potential",
        Outcome::Unmatched => "unmatched",
        Outcome::Invalid => "invalid",
        Outcome::Excluded => "excluded",
    }
}

fn count_outcomes(outcomes: &[acc_model::RowOutcome]) -> BTreeMap<String, u64> {
    let mut counts = BTreeMap::new();
    for item in outcomes {
        *counts
            .entry(outcome_name(item.outcome).to_string())
            .or_insert(0) += 1;
    }
    counts
}

fn display_normalized(value: &Normalized) -> String {
    match value {
        Normalized::Missing => String::new(),
        Normalized::Text(text) | Normalized::Code(text) => text.to_string(),
        Normalized::Integer(value) => value.to_string(),
        Normalized::Decimal(value) => value.to_string(),
        Normalized::Money { amount, currency } => match currency {
            Some(currency) => format!("{amount} {}", currency.0),
            None => amount.to_string(),
        },
        Normalized::Date(value) => value.to_string(),
        Normalized::DateTime(value) => value.to_string(),
        Normalized::Bool(value) => value.to_string(),
        Normalized::Invalid(reason) => format!("[invalid:{reason:?}]"),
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

pub fn restore_project(archive: &Path, dest: &Path) -> Result<(), ServiceError> {
    acc_store::restore_project(archive, dest).map_err(ServiceError::from)
}
