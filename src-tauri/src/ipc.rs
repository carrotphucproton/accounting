#![allow(clippy::result_large_err)]
use acc_app::{ProjectSession, ServiceError};
use acc_model::{
    DatasetId, Decision, DecisionAction, PageReq, ReconConfig, Revision, RowId, Sha256,
    TableProposal, TableSpec,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::Mutex;
use tauri::Manager;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectCreateInput {
    pub name: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectInfo {
    pub name: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FileTicket {
    pub ticket: String,
    pub name: String,
    pub size: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ImportStartInput {
    pub tickets: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SheetPreviewInput {
    pub sheet_id: String,
    pub req: PageReqInput,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ImportProposalsInput {
    pub source_id: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ImportConfirmInput {
    pub sheet_id: String,
    pub spec: TableSpec,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DatasetPageInput {
    pub dataset_id: String,
    pub revision: u32,
    pub req: PageReqInput,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TaskStatusInput {
    pub task_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PageReqInput {
    pub offset: u32,
    pub limit: u32,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageDto<T> {
    pub items: Vec<T>,
    pub total: String,
    pub offset: u32,
    pub limit: u32,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewCellDto {
    pub row: u32,
    pub col: u16,
    pub value: String,
    pub formula: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetDto {
    pub sheet_id: String,
    pub name: String,
    pub hidden: bool,
    pub cells: String,
    pub status: String,
    pub error_code: Option<String>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceDto {
    pub source_id: String,
    pub name: String,
    pub sha256: String,
    pub sheets: Vec<SheetDto>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskDto {
    pub task_id: String,
    pub state: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IpcError {
    pub code: String,
    pub category: String,
    pub message_key: String,
    pub params: BTreeMap<String, String>,
    pub action: Option<String>,
    pub correlation_id: String,
}

impl IpcError {
    fn from_service(error: ServiceError) -> Self {
        let category = match error
            .code
            .split_once('-')
            .map_or("internal", |(prefix, _)| prefix)
        {
            "USR" => "user",
            "ING" => "file_parsing",
            "STO" => "storage",
            "INT" => "internal",
            _ => "internal",
        };
        Self {
            code: error.code,
            category: category.into(),
            message_key: error.message_key.into(),
            params: BTreeMap::new(),
            action: None,
            correlation_id: acc_model::TaskId::new_random().0.to_string(),
        }
    }

    fn new(code: &str, message_key: &str) -> Self {
        Self {
            code: code.into(),
            category: "user".into(),
            message_key: message_key.into(),
            params: BTreeMap::new(),
            action: None,
            correlation_id: acc_model::TaskId::new_random().0.to_string(),
        }
    }
}

#[derive(Clone)]
struct TicketEntry {
    path: PathBuf,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExportPlanInput {
    pub dataset_id: String,
    pub revision: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportPlanDto {
    pub plan_id: String,
    pub losses: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DestinationTicketDto {
    pub ticket: String,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExportStartInput {
    pub plan_id: String,
    pub ticket: String,
    pub acknowledged_losses: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportManifestDto {
    pub file_name: String,
    pub sha256: String,
    pub sheets: Vec<serde_json::Value>,
    pub losses: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DatasetIdInput {
    pub dataset_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReconConfigInput {
    pub config: ReconConfig,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReconStartInput {
    pub config: ReconConfig,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconStartDto {
    pub run_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReconRunInput {
    pub run_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconSummaryDto {
    pub outcomes_a: BTreeMap<String, String>,
    pub outcomes_b: BTreeMap<String, String>,
    pub groups: String,
    pub decision_seq: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReconPageInput {
    pub run_id: String,
    pub side: String,
    pub outcome: Option<String>,
    pub req: PageReqInput,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconValueDto {
    pub header: String,
    pub value: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconRowDto {
    pub row: u32,
    pub outcome: String,
    pub row_hash: String,
    pub values: Vec<ReconValueDto>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DecisionInput {
    pub action: String,
    pub rows_a: Vec<u32>,
    pub rows_b: Vec<u32>,
    pub expected_row_hashes: Vec<String>,
    pub reason: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReconDecideInput {
    pub run_id: String,
    pub decision: DecisionInput,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DecisionSeqDto {
    pub decision_seq: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AuditPageInput {
    pub limit: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditDto {
    pub seq: String,
    pub at: String,
    pub kind: String,
    pub body: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DatasetSummaryDto {
    pub id: String,
    pub head_revision: u32,
    pub row_count: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectListItemDto {
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectRestoreInput {
    pub name: String,
    pub ticket: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupDto {
    pub file_name: String,
    pub sha256: String,
    pub sources: String,
}

#[derive(Clone)]
struct StoredPlan {
    plan: acc_app::ExportPlan,
    dataset_id: String,
    revision: u32,
}

pub struct Desktop {
    root: PathBuf,
    session: Option<ProjectSession>,
    tickets: BTreeMap<String, TicketEntry>,
    plans: BTreeMap<String, StoredPlan>,
    destinations: BTreeMap<String, PathBuf>,
}

impl Desktop {
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            session: None,
            tickets: BTreeMap::new(),
            plans: BTreeMap::new(),
            destinations: BTreeMap::new(),
        }
    }

    pub fn create_project(&mut self, name: &str) -> Result<ProjectInfo, IpcError> {
        let session = ProjectSession::create(&self.root, name).map_err(IpcError::from_service)?;
        self.session = Some(session);
        Ok(ProjectInfo {
            name: name.to_string(),
        })
    }

    pub fn open_project(&mut self, name: &str) -> Result<ProjectInfo, IpcError> {
        let session = ProjectSession::open(&self.root, name).map_err(IpcError::from_service)?;
        self.session = Some(session);
        Ok(ProjectInfo {
            name: name.to_string(),
        })
    }

    pub fn add_paths(&mut self, paths: &[PathBuf]) -> Result<Vec<FileTicket>, IpcError> {
        let mut out = Vec::new();
        for path in paths {
            let metadata = fs::metadata(path)
                .map_err(|_| IpcError::new("USR-1000", "error.file.unreadable"))?;
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file")
                .to_string();
            let ticket = acc_model::TaskId::new_random().0.to_string();
            let size = metadata.len();
            self.tickets
                .insert(ticket.clone(), TicketEntry { path: path.clone() });
            out.push(FileTicket {
                ticket,
                name,
                size: size.to_string(),
            });
        }
        Ok(out)
    }

    pub fn import_start(&mut self, tickets: &[String]) -> Result<String, IpcError> {
        let session = self
            .session
            .as_mut()
            .ok_or_else(|| IpcError::new("USR-1000", "error.project.not_open"))?;
        if tickets.is_empty() {
            return Err(IpcError::new("USR-1000", "error.ticket.empty"));
        }
        let mut entries = Vec::with_capacity(tickets.len());
        for ticket in tickets {
            let entry = self
                .tickets
                .get(ticket)
                .cloned()
                .ok_or_else(|| IpcError::new("USR-1000", "error.ticket.unknown"))?;
            entries.push(entry);
        }
        let paths: Vec<PathBuf> = entries.iter().map(|entry| entry.path.clone()).collect();
        let result = session.import_files(&paths).map_err(IpcError::from_service);
        if result.is_ok() {
            for ticket in tickets {
                self.tickets.remove(ticket);
            }
        }
        result
    }

    pub fn sources(&self) -> Result<Vec<SourceDto>, IpcError> {
        let session = self
            .session
            .as_ref()
            .ok_or_else(|| IpcError::new("USR-1000", "error.project.not_open"))?;
        Ok(session
            .sources()
            .into_iter()
            .map(|source| SourceDto {
                source_id: source.source_id,
                name: source.name,
                sha256: source.sha256,
                sheets: source
                    .sheets
                    .into_iter()
                    .map(|sheet| SheetDto {
                        sheet_id: sheet.sheet_id,
                        name: sheet.name,
                        hidden: sheet.hidden,
                        cells: sheet.cells.to_string(),
                        status: sheet.status.to_string(),
                        error_code: sheet.error_code,
                        warnings: sheet.warnings.into_iter().map(str::to_string).collect(),
                    })
                    .collect(),
            })
            .collect())
    }

    pub fn sheet_preview(
        &self,
        input: &SheetPreviewInput,
    ) -> Result<PageDto<PreviewCellDto>, IpcError> {
        let session = self
            .session
            .as_ref()
            .ok_or_else(|| IpcError::new("USR-1000", "error.project.not_open"))?;
        let page = session
            .sheet_preview(
                &input.sheet_id,
                PageReq::new(input.req.offset, input.req.limit),
            )
            .map_err(IpcError::from_service)?;
        Ok(PageDto {
            items: page
                .items
                .into_iter()
                .map(|cell| PreviewCellDto {
                    row: cell.row,
                    col: cell.col,
                    value: cell.value,
                    formula: cell.formula,
                })
                .collect(),
            total: page.total.to_string(),
            offset: page.offset,
            limit: page.limit,
        })
    }

    pub fn proposals(&self, source_id: &str) -> Result<Vec<TableProposal>, IpcError> {
        let session = self
            .session
            .as_ref()
            .ok_or_else(|| IpcError::new("USR-1000", "error.project.not_open"))?;
        session
            .proposals_for_source(source_id)
            .map_err(IpcError::from_service)
    }

    pub fn confirm(&mut self, input: &ImportConfirmInput) -> Result<String, IpcError> {
        let expected = acc_model::SheetId::parse_str(&input.sheet_id)
            .map_err(|_| IpcError::new("USR-1000", "error.sheet.not_found"))?;
        if expected != input.spec.sheet {
            return Err(IpcError::new("USR-1000", "error.sheet.mismatch"));
        }
        let session = self
            .session
            .as_mut()
            .ok_or_else(|| IpcError::new("USR-1000", "error.project.not_open"))?;
        session
            .confirm_table(&input.spec)
            .map_err(IpcError::from_service)
    }

    pub fn dataset_page(
        &self,
        input: &DatasetPageInput,
    ) -> Result<PageDto<serde_json::Value>, IpcError> {
        let session = self
            .session
            .as_ref()
            .ok_or_else(|| IpcError::new("USR-1000", "error.project.not_open"))?;
        let dataset_id = DatasetId::parse_str(&input.dataset_id)
            .map_err(|_| IpcError::new("USR-1000", "error.dataset.not_found"))?;
        let page = session
            .dataset_page(
                dataset_id,
                Revision(input.revision),
                PageReq::new(input.req.offset, input.req.limit),
            )
            .map_err(IpcError::from_service)?;
        let items = page
            .items
            .into_iter()
            .map(|row| serde_json::to_value(row).unwrap_or(serde_json::Value::Null))
            .collect();
        Ok(PageDto {
            items,
            total: page.total.to_string(),
            offset: page.offset,
            limit: page.limit,
        })
    }

    pub fn list_projects(&self) -> Result<Vec<ProjectListItemDto>, IpcError> {
        let mut out = Vec::new();
        if let Ok(entries) = fs::read_dir(&self.root) {
            for entry in entries.flatten() {
                if entry.path().join("project.db").is_file()
                    && let Some(name) = entry.file_name().to_str()
                {
                    out.push(ProjectListItemDto {
                        name: name.to_string(),
                    });
                }
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    pub fn add_destination(
        &mut self,
        paths: &[PathBuf],
    ) -> Result<Vec<DestinationTicketDto>, IpcError> {
        let mut out = Vec::new();
        for path in paths {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("export.xlsx")
                .to_string();
            let ticket = acc_model::TaskId::new_random().0.to_string();
            self.destinations.insert(ticket.clone(), path.clone());
            out.push(DestinationTicketDto { ticket, name });
        }
        Ok(out)
    }

    pub fn export_plan(&mut self, input: &ExportPlanInput) -> Result<ExportPlanDto, IpcError> {
        let session = self
            .session
            .as_ref()
            .ok_or_else(|| IpcError::new("USR-1000", "error.project.not_open"))?;
        let plan = session
            .plan_export(&input.dataset_id, input.revision)
            .map_err(IpcError::from_service)?;
        let plan_id = acc_model::TaskId::new_random().0.to_string();
        let losses = plan.losses.clone();
        self.plans.insert(
            plan_id.clone(),
            StoredPlan {
                plan,
                dataset_id: input.dataset_id.clone(),
                revision: input.revision,
            },
        );
        Ok(ExportPlanDto { plan_id, losses })
    }

    pub fn export_start(
        &mut self,
        input: &ExportStartInput,
    ) -> Result<ExportManifestDto, IpcError> {
        let path = self
            .destinations
            .get(&input.ticket)
            .cloned()
            .ok_or_else(|| IpcError::new("USR-1000", "error.ticket.unknown"))?;
        let stored = self
            .plans
            .get(&input.plan_id)
            .cloned()
            .ok_or_else(|| IpcError::new("EXP-7004", "error.export.stale_plan"))?;
        if !stored.plan.losses.is_empty() && !input.acknowledged_losses {
            return Err(IpcError::new(
                "USR-1000",
                "error.export.losses_unacknowledged",
            ));
        }
        let session = self
            .session
            .as_mut()
            .ok_or_else(|| IpcError::new("USR-1000", "error.project.not_open"))?;
        session
            .check_export_plan(&stored.plan, &stored.dataset_id, stored.revision)
            .map_err(IpcError::from_service)?;
        let manifest = session
            .write_export(&stored.plan, &path)
            .map_err(IpcError::from_service)?;
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("export.xlsx")
            .to_string();
        let sheets = manifest
            .sheets
            .iter()
            .map(|sheet| {
                serde_json::json!({
                    "name": sheet.name,
                    "rows": sheet.rows.to_string(),
                    "columns": sheet.columns.to_string(),
                    "digest": sheet.digest.to_string(),
                })
            })
            .collect();
        self.plans.remove(&input.plan_id);
        self.destinations.remove(&input.ticket);
        Ok(ExportManifestDto {
            file_name,
            sha256: manifest.file_hash.to_string(),
            sheets,
            losses: manifest.losses,
        })
    }

    pub fn quality_run(&self, input: &DatasetIdInput) -> Result<serde_json::Value, IpcError> {
        let session = self
            .session
            .as_ref()
            .ok_or_else(|| IpcError::new("USR-1000", "error.project.not_open"))?;
        let view = session
            .quality_run(&input.dataset_id)
            .map_err(IpcError::from_service)?;
        Ok(serde_json::json!({
            "report": view.report,
            "suggestions": view.suggestions,
        }))
    }

    pub fn recon_validate(&self, input: &ReconConfigInput) -> Result<bool, IpcError> {
        let session = self
            .session
            .as_ref()
            .ok_or_else(|| IpcError::new("USR-1000", "error.project.not_open"))?;
        session
            .recon_validate(&input.config)
            .map(|_| true)
            .map_err(IpcError::from_service)
    }

    pub fn recon_start(&mut self, input: ReconStartInput) -> Result<ReconStartDto, IpcError> {
        let session = self
            .session
            .as_mut()
            .ok_or_else(|| IpcError::new("USR-1000", "error.project.not_open"))?;
        let run_id = session
            .recon_start(input.config)
            .map_err(IpcError::from_service)?;
        Ok(ReconStartDto { run_id })
    }

    pub fn recon_summary(&self, input: &ReconRunInput) -> Result<ReconSummaryDto, IpcError> {
        let session = self
            .session
            .as_ref()
            .ok_or_else(|| IpcError::new("USR-1000", "error.project.not_open"))?;
        let summary = session
            .recon_summary(&input.run_id)
            .map_err(IpcError::from_service)?;
        Ok(ReconSummaryDto {
            outcomes_a: summary
                .outcomes_a
                .into_iter()
                .map(|(k, v)| (k, v.to_string()))
                .collect(),
            outcomes_b: summary
                .outcomes_b
                .into_iter()
                .map(|(k, v)| (k, v.to_string()))
                .collect(),
            groups: summary.groups.to_string(),
            decision_seq: summary.decision_seq.to_string(),
        })
    }

    pub fn recon_page(&self, input: &ReconPageInput) -> Result<PageDto<ReconRowDto>, IpcError> {
        let session = self
            .session
            .as_ref()
            .ok_or_else(|| IpcError::new("USR-1000", "error.project.not_open"))?;
        let page = session
            .recon_page(
                &input.run_id,
                &input.side,
                input.outcome.as_deref(),
                PageReq::new(input.req.offset, input.req.limit),
            )
            .map_err(IpcError::from_service)?;
        Ok(PageDto {
            items: page
                .items
                .into_iter()
                .map(|row| ReconRowDto {
                    row: row.row,
                    outcome: row.outcome,
                    row_hash: row.row_hash,
                    values: row
                        .values
                        .into_iter()
                        .map(|(header, value)| ReconValueDto { header, value })
                        .collect(),
                })
                .collect(),
            total: page.total.to_string(),
            offset: page.offset,
            limit: page.limit,
        })
    }

    pub fn recon_decide(&mut self, input: &ReconDecideInput) -> Result<DecisionSeqDto, IpcError> {
        let action = match input.decision.action.as_str() {
            "confirm" => DecisionAction::Confirm,
            "reject" => DecisionAction::Reject,
            "unmatch" => DecisionAction::Unmatch,
            "note" => DecisionAction::Note,
            _ => return Err(IpcError::new("USR-1000", "error.decision.invalid")),
        };
        let hashes = input
            .decision
            .expected_row_hashes
            .iter()
            .map(|hash| Sha256::from_str(hash))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| IpcError::new("USR-1000", "error.decision.invalid"))?;
        let decision = Decision::new(
            action,
            input
                .decision
                .rows_a
                .iter()
                .map(|row| RowId(*row))
                .collect(),
            input
                .decision
                .rows_b
                .iter()
                .map(|row| RowId(*row))
                .collect(),
            hashes,
            input.decision.reason.clone(),
        )
        .map_err(|_| IpcError::new("USR-1000", "error.decision.invalid"))?;
        let session = self
            .session
            .as_mut()
            .ok_or_else(|| IpcError::new("USR-1000", "error.project.not_open"))?;
        let seq = session
            .recon_decide(&input.run_id, decision)
            .map_err(IpcError::from_service)?;
        Ok(DecisionSeqDto {
            decision_seq: seq.to_string(),
        })
    }

    pub fn audit_page(&self, input: &AuditPageInput) -> Result<Vec<AuditDto>, IpcError> {
        let session = self
            .session
            .as_ref()
            .ok_or_else(|| IpcError::new("USR-1000", "error.project.not_open"))?;
        let entries = session.audit(input.limit).map_err(IpcError::from_service)?;
        Ok(entries
            .into_iter()
            .map(|entry| AuditDto {
                seq: entry.seq.to_string(),
                at: entry.at,
                kind: entry.kind,
                body: entry.body,
            })
            .collect())
    }

    pub fn backup_create(&mut self) -> Result<BackupDto, IpcError> {
        let session = self
            .session
            .as_mut()
            .ok_or_else(|| IpcError::new("USR-1000", "error.project.not_open"))?;
        let (name, manifest) = session.backup_default().map_err(IpcError::from_service)?;
        Ok(BackupDto {
            file_name: name,
            sha256: manifest.sha256.to_string(),
            sources: manifest.sources.to_string(),
        })
    }

    pub fn project_restore(
        &mut self,
        input: &ProjectRestoreInput,
    ) -> Result<ProjectInfo, IpcError> {
        let entry = self
            .tickets
            .remove(&input.ticket)
            .ok_or_else(|| IpcError::new("USR-1000", "error.ticket.unknown"))?;
        if !valid_project_name(&input.name) {
            return Err(IpcError::new("USR-1000", "error.project.name"));
        }
        let dest = self.root.join(&input.name);
        acc_app::restore_project(&entry.path, &dest).map_err(IpcError::from_service)?;
        self.open_project(&input.name)
    }

    pub fn datasets(&self) -> Result<Vec<DatasetSummaryDto>, IpcError> {
        let session = self
            .session
            .as_ref()
            .ok_or_else(|| IpcError::new("USR-1000", "error.project.not_open"))?;
        let rows = session.datasets().map_err(IpcError::from_service)?;
        Ok(rows
            .into_iter()
            .map(|row| DatasetSummaryDto {
                id: row.id,
                head_revision: row.head_revision,
                row_count: row.row_count.to_string(),
            })
            .collect())
    }

    pub fn task_status(&self, task_id: &str) -> Result<TaskDto, IpcError> {
        let session = self
            .session
            .as_ref()
            .ok_or_else(|| IpcError::new("USR-1000", "error.project.not_open"))?;
        let state = session
            .task_state(task_id)
            .ok_or_else(|| IpcError::new("USR-1000", "error.task.not_found"))?;
        Ok(TaskDto {
            task_id: task_id.to_string(),
            state,
        })
    }
}

fn valid_project_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 80
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

pub struct AppState(pub Mutex<Desktop>);

#[tauri::command]
pub fn project_create(
    state: tauri::State<'_, AppState>,
    input: ProjectCreateInput,
) -> Result<ProjectInfo, IpcError> {
    let mut desktop = state
        .0
        .lock()
        .map_err(|_| IpcError::new("INT-9000", "error.store.lock_poisoned"))?;
    desktop.create_project(&input.name)
}

#[tauri::command]
pub fn project_open(
    state: tauri::State<'_, AppState>,
    input: ProjectCreateInput,
) -> Result<ProjectInfo, IpcError> {
    let mut desktop = state
        .0
        .lock()
        .map_err(|_| IpcError::new("INT-9000", "error.store.lock_poisoned"))?;
    desktop.open_project(&input.name)
}

#[tauri::command]
pub async fn import_pick_files(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<Vec<FileTicket>, IpcError> {
    use tauri_plugin_dialog::DialogExt;
    let picked = app
        .dialog()
        .file()
        .add_filter("Excel", &["xlsx", "xls"])
        .blocking_pick_files()
        .unwrap_or_default();
    let mut paths = Vec::new();
    for item in picked {
        if let Ok(path) = item.into_path() {
            paths.push(path);
        }
    }
    let mut desktop = state
        .0
        .lock()
        .map_err(|_| IpcError::new("INT-9000", "error.store.lock_poisoned"))?;
    desktop.add_paths(&paths)
}

#[tauri::command]
pub fn import_start(
    state: tauri::State<'_, AppState>,
    input: ImportStartInput,
) -> Result<String, IpcError> {
    let mut desktop = state
        .0
        .lock()
        .map_err(|_| IpcError::new("INT-9000", "error.store.lock_poisoned"))?;
    desktop.import_start(&input.tickets)
}

#[tauri::command]
pub fn import_sources(state: tauri::State<'_, AppState>) -> Result<Vec<SourceDto>, IpcError> {
    let desktop = state
        .0
        .lock()
        .map_err(|_| IpcError::new("INT-9000", "error.store.lock_poisoned"))?;
    desktop.sources()
}

#[tauri::command]
pub fn sheet_preview(
    state: tauri::State<'_, AppState>,
    input: SheetPreviewInput,
) -> Result<PageDto<PreviewCellDto>, IpcError> {
    let desktop = state
        .0
        .lock()
        .map_err(|_| IpcError::new("INT-9000", "error.store.lock_poisoned"))?;
    desktop.sheet_preview(&input)
}

#[tauri::command]
pub fn import_proposals(
    state: tauri::State<'_, AppState>,
    input: ImportProposalsInput,
) -> Result<Vec<TableProposal>, IpcError> {
    let desktop = state
        .0
        .lock()
        .map_err(|_| IpcError::new("INT-9000", "error.store.lock_poisoned"))?;
    desktop.proposals(&input.source_id)
}

#[tauri::command]
pub fn import_confirm(
    state: tauri::State<'_, AppState>,
    input: ImportConfirmInput,
) -> Result<String, IpcError> {
    let mut desktop = state
        .0
        .lock()
        .map_err(|_| IpcError::new("INT-9000", "error.store.lock_poisoned"))?;
    desktop.confirm(&input)
}

#[tauri::command]
pub fn dataset_page(
    state: tauri::State<'_, AppState>,
    input: DatasetPageInput,
) -> Result<PageDto<serde_json::Value>, IpcError> {
    let desktop = state
        .0
        .lock()
        .map_err(|_| IpcError::new("INT-9000", "error.store.lock_poisoned"))?;
    desktop.dataset_page(&input)
}

#[tauri::command]
pub fn task_status(
    state: tauri::State<'_, AppState>,
    input: TaskStatusInput,
) -> Result<TaskDto, IpcError> {
    let desktop = state
        .0
        .lock()
        .map_err(|_| IpcError::new("INT-9000", "error.store.lock_poisoned"))?;
    desktop.task_status(&input.task_id)
}

#[tauri::command]
pub fn project_list(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<ProjectListItemDto>, IpcError> {
    let desktop = state
        .0
        .lock()
        .map_err(|_| IpcError::new("INT-9000", "error.store.lock_poisoned"))?;
    desktop.list_projects()
}

#[tauri::command]
pub fn dataset_list(state: tauri::State<'_, AppState>) -> Result<Vec<DatasetSummaryDto>, IpcError> {
    let desktop = state
        .0
        .lock()
        .map_err(|_| IpcError::new("INT-9000", "error.store.lock_poisoned"))?;
    desktop.datasets()
}

#[tauri::command]
pub fn quality_run(
    state: tauri::State<'_, AppState>,
    input: DatasetIdInput,
) -> Result<serde_json::Value, IpcError> {
    let desktop = state
        .0
        .lock()
        .map_err(|_| IpcError::new("INT-9000", "error.store.lock_poisoned"))?;
    desktop.quality_run(&input)
}

#[tauri::command]
pub fn recon_validate(
    state: tauri::State<'_, AppState>,
    input: ReconConfigInput,
) -> Result<bool, IpcError> {
    let desktop = state
        .0
        .lock()
        .map_err(|_| IpcError::new("INT-9000", "error.store.lock_poisoned"))?;
    desktop.recon_validate(&input)
}

#[tauri::command]
pub fn recon_start(
    state: tauri::State<'_, AppState>,
    input: ReconStartInput,
) -> Result<ReconStartDto, IpcError> {
    let mut desktop = state
        .0
        .lock()
        .map_err(|_| IpcError::new("INT-9000", "error.store.lock_poisoned"))?;
    desktop.recon_start(input)
}

#[tauri::command]
pub fn recon_summary(
    state: tauri::State<'_, AppState>,
    input: ReconRunInput,
) -> Result<ReconSummaryDto, IpcError> {
    let desktop = state
        .0
        .lock()
        .map_err(|_| IpcError::new("INT-9000", "error.store.lock_poisoned"))?;
    desktop.recon_summary(&input)
}

#[tauri::command]
pub fn recon_page(
    state: tauri::State<'_, AppState>,
    input: ReconPageInput,
) -> Result<PageDto<ReconRowDto>, IpcError> {
    let desktop = state
        .0
        .lock()
        .map_err(|_| IpcError::new("INT-9000", "error.store.lock_poisoned"))?;
    desktop.recon_page(&input)
}

#[tauri::command]
pub fn recon_decide(
    state: tauri::State<'_, AppState>,
    input: ReconDecideInput,
) -> Result<DecisionSeqDto, IpcError> {
    let mut desktop = state
        .0
        .lock()
        .map_err(|_| IpcError::new("INT-9000", "error.store.lock_poisoned"))?;
    desktop.recon_decide(&input)
}

#[tauri::command]
pub fn audit_page(
    state: tauri::State<'_, AppState>,
    input: AuditPageInput,
) -> Result<Vec<AuditDto>, IpcError> {
    let desktop = state
        .0
        .lock()
        .map_err(|_| IpcError::new("INT-9000", "error.store.lock_poisoned"))?;
    desktop.audit_page(&input)
}

#[tauri::command]
pub fn backup_create(state: tauri::State<'_, AppState>) -> Result<BackupDto, IpcError> {
    let mut desktop = state
        .0
        .lock()
        .map_err(|_| IpcError::new("INT-9000", "error.store.lock_poisoned"))?;
    desktop.backup_create()
}

#[tauri::command]
pub async fn backup_pick(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<Vec<FileTicket>, IpcError> {
    use tauri_plugin_dialog::DialogExt;
    let picked = app
        .dialog()
        .file()
        .add_filter("Backup", &["zip"])
        .blocking_pick_files()
        .unwrap_or_default();
    let mut paths = Vec::new();
    for item in picked {
        if let Ok(path) = item.into_path() {
            paths.push(path);
        }
    }
    let mut desktop = state
        .0
        .lock()
        .map_err(|_| IpcError::new("INT-9000", "error.store.lock_poisoned"))?;
    desktop.add_paths(&paths)
}

#[tauri::command]
pub fn project_restore(
    state: tauri::State<'_, AppState>,
    input: ProjectRestoreInput,
) -> Result<ProjectInfo, IpcError> {
    let mut desktop = state
        .0
        .lock()
        .map_err(|_| IpcError::new("INT-9000", "error.store.lock_poisoned"))?;
    desktop.project_restore(&input)
}

#[tauri::command]
pub fn export_plan(
    state: tauri::State<'_, AppState>,
    input: ExportPlanInput,
) -> Result<ExportPlanDto, IpcError> {
    let mut desktop = state
        .0
        .lock()
        .map_err(|_| IpcError::new("INT-9000", "error.store.lock_poisoned"))?;
    desktop.export_plan(&input)
}

#[tauri::command]
pub async fn export_pick_destination(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<Vec<DestinationTicketDto>, IpcError> {
    use tauri_plugin_dialog::DialogExt;
    let picked = app
        .dialog()
        .file()
        .add_filter("Excel", &["xlsx"])
        .blocking_save_file();
    let mut paths = Vec::new();
    if let Some(item) = picked
        && let Ok(path) = item.into_path()
    {
        paths.push(path);
    }
    let mut desktop = state
        .0
        .lock()
        .map_err(|_| IpcError::new("INT-9000", "error.store.lock_poisoned"))?;
    desktop.add_destination(&paths)
}

#[tauri::command]
pub fn export_start(
    state: tauri::State<'_, AppState>,
    input: ExportStartInput,
) -> Result<ExportManifestDto, IpcError> {
    let mut desktop = state
        .0
        .lock()
        .map_err(|_| IpcError::new("INT-9000", "error.store.lock_poisoned"))?;
    desktop.export_start(&input)
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let root = std::env::var_os("ACCOUNTING_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    app.path()
                        .app_local_data_dir()
                        .unwrap_or_else(|_| PathBuf::from("."))
                });
            let _ = std::fs::create_dir_all(&root);
            app.manage(AppState(Mutex::new(Desktop::new(root))));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            project_create,
            project_open,
            import_pick_files,
            import_start,
            import_sources,
            sheet_preview,
            import_proposals,
            import_confirm,
            dataset_page,
            task_status,
            project_list,
            dataset_list,
            quality_run,
            recon_validate,
            recon_start,
            recon_summary,
            recon_page,
            recon_decide,
            audit_page,
            backup_create,
            backup_pick,
            project_restore,
            export_plan,
            export_pick_destination,
            export_start,
        ])
        .run(tauri::generate_context!())
        .unwrap_or_else(|e| eprintln!("tauri error: {e}"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipc_inputs_reject_unknown_fields() {
        let project = serde_json::json!({"name": "demo", "extra": 1});
        assert!(serde_json::from_value::<ProjectCreateInput>(project).is_err());
        let start = serde_json::json!({"tickets": [], "extra": 1});
        assert!(serde_json::from_value::<ImportStartInput>(start).is_err());
        let preview = serde_json::json!({
            "sheetId": "x",
            "req": {"offset": 0, "limit": 10},
            "extra": 1
        });
        assert!(serde_json::from_value::<SheetPreviewInput>(preview).is_err());
        let confirm = serde_json::json!({
            "sheetId": "x",
            "spec": {},
            "extra": 1
        });
        assert!(serde_json::from_value::<ImportConfirmInput>(confirm).is_err());
    }

    fn base_spec() -> serde_json::Value {
        serde_json::json!({
            "dataset": "00000000-0000-0000-0000-000000000001",
            "sheet": "00000000-0000-0000-0000-000000000002",
            "region": {"start_row": 0, "start_col": 0, "end_row": 1, "end_col": 0},
            "header_row": 0,
            "data_start_row": 1,
            "total_rows": [],
            "date_1904": false,
            "columns": [{
                "source_col": 0,
                "header": "A",
                "logical": "text",
                "norm": {
                    "profile": "strict",
                    "profile_version": 1,
                    "date_pattern": null,
                    "decimal_separator": null,
                    "grouping_separator": null,
                    "strip_leading_zeros": false,
                    "currency": null
                }
            }]
        })
    }

    #[test]
    fn nested_spec_fields_reject_unknown_fields() {
        let mut column_extra = base_spec();
        if let Some(column) = column_extra
            .get_mut("columns")
            .and_then(|v| v.get_mut(0))
            .and_then(|v| v.as_object_mut())
        {
            column.insert("extra".into(), serde_json::json!(1));
        }
        let input = serde_json::json!({
            "sheetId": "00000000-0000-0000-0000-000000000002",
            "spec": column_extra
        });
        assert!(serde_json::from_value::<ImportConfirmInput>(input).is_err());

        let mut norm_extra = base_spec();
        if let Some(norm) = norm_extra
            .get_mut("columns")
            .and_then(|v| v.get_mut(0))
            .and_then(|v| v.get_mut("norm"))
            .and_then(|v| v.as_object_mut())
        {
            norm.insert("extra".into(), serde_json::json!(1));
        }
        let input = serde_json::json!({
            "sheetId": "00000000-0000-0000-0000-000000000002",
            "spec": norm_extra
        });
        assert!(serde_json::from_value::<ImportConfirmInput>(input).is_err());

        let mut region_extra = base_spec();
        if let Some(region) = region_extra
            .get_mut("region")
            .and_then(|v| v.as_object_mut())
        {
            region.insert("extra".into(), serde_json::json!(1));
        }
        let input = serde_json::json!({
            "sheetId": "00000000-0000-0000-0000-000000000002",
            "spec": region_extra
        });
        assert!(serde_json::from_value::<ImportConfirmInput>(input).is_err());
    }
}
