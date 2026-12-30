#![allow(clippy::result_large_err)]
use acc_app::{ProjectSession, ServiceError};
use acc_model::{DatasetId, PageReq, Revision, TableProposal, TableSpec};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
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

#[derive(Clone, Serialize, Deserialize)]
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

pub struct Desktop {
    root: PathBuf,
    session: Option<ProjectSession>,
    tickets: BTreeMap<String, TicketEntry>,
}

impl Desktop {
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            session: None,
            tickets: BTreeMap::new(),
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
