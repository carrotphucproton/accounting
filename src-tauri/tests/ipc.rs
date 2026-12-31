use acc_desktop::{DatasetPageInput, Desktop, ImportConfirmInput, PageReqInput};
use acc_model::{ColumnSpec, DatasetId, LogicalType, NormSpec, Region, SheetId, TableSpec};
use std::path::{Path, PathBuf};

fn sample(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../samples")
        .join(name)
}

#[test]
fn import_preview_confirm_and_reopen_project() {
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(e) => panic!("tempdir: {e}"),
    };
    let root: &Path = dir.path();
    let mut desktop = Desktop::new(root);
    if let Err(e) = desktop.create_project("demo") {
        panic!("create project: {:?}", e.code);
    }
    let tickets = match desktop.add_paths(&[sample("edge_cases.xlsx")]) {
        Ok(t) => t,
        Err(e) => panic!("tickets: {:?}", e.code),
    };
    let task =
        match desktop.import_start(&tickets.iter().map(|t| t.ticket.clone()).collect::<Vec<_>>()) {
            Ok(t) => t,
            Err(e) => panic!("import: {:?}", e.code),
        };
    assert!(!task.is_empty());
    let sources = match desktop.sources() {
        Ok(s) => s,
        Err(e) => panic!("sources: {:?}", e.code),
    };
    assert_eq!(sources.len(), 1);
    let source = match sources.first() {
        Some(s) => s,
        None => panic!("source missing"),
    };
    let sheet = match source.sheets.iter().find(|s| s.name == "Dinh_dang") {
        Some(s) => s,
        None => panic!("sheet missing"),
    };
    let preview = match desktop.sheet_preview(&acc_desktop::SheetPreviewInput {
        sheet_id: sheet.sheet_id.clone(),
        req: PageReqInput {
            offset: 0,
            limit: 10,
        },
    }) {
        Ok(p) => p,
        Err(e) => panic!("preview: {:?}", e.code),
    };
    assert!(!preview.items.is_empty());
    let proposals = match desktop.proposals(&source.source_id) {
        Ok(p) => p,
        Err(e) => panic!("proposals: {:?}", e.code),
    };
    let proposal = match proposals.first() {
        Some(p) => p,
        None => panic!("proposal missing"),
    };
    let region = match proposal.region {
        Some(r) => r,
        None => panic!("region missing"),
    };
    let header_row = proposal.header_row.unwrap_or(1);
    let columns = proposal
        .columns
        .iter()
        .map(|c| ColumnSpec {
            source_col: c.source_col,
            header: c.header.clone(),
            logical: LogicalType::Text,
            norm: NormSpec::default(),
        })
        .collect();
    let spec = TableSpec {
        dataset: DatasetId::from_u128(901),
        sheet: SheetId::parse_str(&sheet.sheet_id).unwrap_or_else(|e| panic!("{e}")),
        region: Region::new(
            region.start_row(),
            region.start_col(),
            region.end_row(),
            region.end_col(),
        )
        .unwrap_or_else(|e| panic!("{e}")),
        header_row,
        data_start_row: header_row.saturating_add(1),
        total_rows: proposal.total_rows.clone(),
        date_1904: false,
        columns,
    };
    let confirm_input = ImportConfirmInput {
        sheet_id: sheet.sheet_id.clone(),
        spec,
    };
    let confirm_task = match desktop.confirm(&confirm_input) {
        Ok(t) => t,
        Err(e) => panic!("confirm: {:?}", e.code),
    };
    assert!(!confirm_task.is_empty());
    let duplicate = desktop.confirm(&confirm_input);
    assert!(duplicate.is_err());
    if let Err(err) = duplicate {
        assert_eq!(err.code, "USR-1001");
    }
    let page = match desktop.dataset_page(&DatasetPageInput {
        dataset_id: DatasetId::from_u128(901).0.to_string(),
        revision: 0,
        req: PageReqInput {
            offset: 0,
            limit: 5,
        },
    }) {
        Ok(p) => p,
        Err(e) => panic!("dataset page: {:?}", e.code),
    };
    assert!(!page.items.is_empty());
    drop(desktop);

    let reopened = Desktop::new(root);
    let mut reopened = reopened;
    if let Err(e) = reopened.open_project("demo") {
        panic!("open project: {:?}", e.code);
    }
    let page2 = match reopened.dataset_page(&DatasetPageInput {
        dataset_id: DatasetId::from_u128(901).0.to_string(),
        revision: 0,
        req: PageReqInput {
            offset: 0,
            limit: 5,
        },
    }) {
        Ok(p) => p,
        Err(e) => panic!("dataset page after reopen: {:?}", e.code),
    };
    assert_eq!(page.items, page2.items);
    assert_eq!(page.total, page2.total);
}

#[test]
fn forged_or_reused_ticket_is_rejected() {
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(e) => panic!("tempdir: {e}"),
    };
    let mut desktop = Desktop::new(dir.path());
    if let Err(e) = desktop.create_project("demo") {
        panic!("create project: {:?}", e.code);
    }
    let bad = desktop.import_start(&["forged".to_string()]);
    assert!(bad.is_err());
    let tickets = match desktop.add_paths(&[sample("edge_cases.xlsx")]) {
        Ok(t) => t,
        Err(e) => panic!("tickets: {:?}", e.code),
    };
    let ticket = tickets
        .first()
        .map(|t| t.ticket.clone())
        .unwrap_or_default();
    assert!(desktop.import_start(std::slice::from_ref(&ticket)).is_ok());
    let reused = desktop.import_start(&[ticket]);
    assert!(reused.is_err());
}

#[test]
fn import_failure_keeps_tickets_and_leaves_no_sources() {
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(e) => panic!("tempdir: {e}"),
    };
    let mut desktop = Desktop::new(dir.path());
    if let Err(e) = desktop.create_project("demo") {
        panic!("create project: {:?}", e.code);
    }
    let tickets =
        match desktop.add_paths(&[sample("edge_cases.xlsx"), sample("broken_not_excel.xlsx")]) {
            Ok(t) => t,
            Err(e) => panic!("tickets: {:?}", e.code),
        };
    let ids: Vec<String> = tickets.iter().map(|t| t.ticket.clone()).collect();
    assert!(desktop.import_start(&ids).is_err());
    let sources = match desktop.sources() {
        Ok(s) => s,
        Err(e) => panic!("sources: {:?}", e.code),
    };
    assert!(sources.is_empty(), "failed import must not keep sources");
    let good_ticket = tickets
        .first()
        .map(|t| t.ticket.clone())
        .unwrap_or_default();
    assert!(desktop.import_start(&[good_ticket]).is_ok());
    let sources = match desktop.sources() {
        Ok(s) => s,
        Err(e) => panic!("sources after retry: {:?}", e.code),
    };
    assert_eq!(sources.len(), 1);
}

#[test]
fn sheet_preview_slices_cached_cells_fast() {
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(e) => panic!("tempdir: {e}"),
    };
    let mut desktop = Desktop::new(dir.path());
    if let Err(e) = desktop.create_project("demo") {
        panic!("create project: {:?}", e.code);
    }
    let tickets = match desktop.add_paths(&[sample("hoadon_A.xlsx")]) {
        Ok(t) => t,
        Err(e) => panic!("tickets: {:?}", e.code),
    };
    let ids: Vec<String> = tickets.iter().map(|t| t.ticket.clone()).collect();
    if let Err(e) = desktop.import_start(&ids) {
        panic!("import: {:?}", e.code);
    }
    let sources = match desktop.sources() {
        Ok(s) => s,
        Err(e) => panic!("sources: {:?}", e.code),
    };
    let sheet_id = sources
        .first()
        .and_then(|s| s.sheets.first())
        .map(|s| s.sheet_id.clone())
        .unwrap_or_default();
    let input = acc_desktop::SheetPreviewInput {
        sheet_id,
        req: PageReqInput {
            offset: 0,
            limit: 5,
        },
    };
    let start = std::time::Instant::now();
    for _ in 0..2000 {
        if desktop.sheet_preview(&input).is_err() {
            panic!("preview failed");
        }
    }
    assert!(
        start.elapsed().as_secs() < 2,
        "repeated page preview too slow"
    );
}

#[test]
fn quality_export_backup_and_audit_ui_flow() {
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(e) => panic!("tempdir: {e}"),
    };
    let mut desktop = Desktop::new(dir.path());
    if let Err(e) = desktop.create_project("demo") {
        panic!("create project: {:?}", e.code);
    }
    let tickets = match desktop.add_paths(&[sample("hoadon_A.xlsx")]) {
        Ok(t) => t,
        Err(e) => panic!("tickets: {:?}", e.code),
    };
    let ids: Vec<String> = tickets.iter().map(|t| t.ticket.clone()).collect();
    if let Err(e) = desktop.import_start(&ids) {
        panic!("import: {:?}", e.code);
    }
    let sources = match desktop.sources() {
        Ok(s) => s,
        Err(e) => panic!("sources: {:?}", e.code),
    };
    let source = match sources.first() {
        Some(s) => s,
        None => panic!("source missing"),
    };
    let sheet = match source.sheets.first() {
        Some(s) => s,
        None => panic!("sheet missing"),
    };
    let proposals = match desktop.proposals(&source.source_id) {
        Ok(p) => p,
        Err(e) => panic!("proposals: {:?}", e.code),
    };
    let proposal = match proposals.first() {
        Some(p) => p,
        None => panic!("proposal missing"),
    };
    let region = match proposal.region {
        Some(r) => r,
        None => panic!("region missing"),
    };
    let header_row = proposal.header_row.unwrap_or(0);
    let columns = proposal
        .columns
        .iter()
        .map(|c| ColumnSpec {
            source_col: c.source_col,
            header: c.header.clone(),
            logical: LogicalType::Text,
            norm: NormSpec::default(),
        })
        .collect();
    let spec = TableSpec {
        dataset: DatasetId::from_u128(777),
        sheet: SheetId::parse_str(&sheet.sheet_id).unwrap_or_else(|e| panic!("{e}")),
        region: Region::new(
            region.start_row(),
            region.start_col(),
            region.end_row(),
            region.end_col(),
        )
        .unwrap_or_else(|e| panic!("{e}")),
        header_row,
        data_start_row: header_row.saturating_add(1),
        total_rows: proposal.total_rows.clone(),
        date_1904: false,
        columns,
    };
    if let Err(e) = desktop.confirm(&ImportConfirmInput {
        sheet_id: sheet.sheet_id.clone(),
        spec,
    }) {
        panic!("confirm: {:?}", e.code);
    }
    let dataset_id = DatasetId::from_u128(777).0.to_string();
    let datasets = match desktop.datasets() {
        Ok(d) => d,
        Err(e) => panic!("datasets: {:?}", e.code),
    };
    assert_eq!(datasets.len(), 1);

    let quality = match desktop.quality_run(&acc_desktop::DatasetIdInput {
        dataset_id: dataset_id.clone(),
    }) {
        Ok(q) => q,
        Err(e) => panic!("quality: {:?}", e.code),
    };
    assert!(quality.get("report").is_some());

    let plan = match desktop.export_plan(&acc_desktop::ExportPlanInput {
        dataset_id: dataset_id.clone(),
        revision: 0,
    }) {
        Ok(p) => p,
        Err(e) => panic!("export plan: {:?}", e.code),
    };
    let out = dir.path().join("out.xlsx");
    let destination = match desktop.add_destination(std::slice::from_ref(&out)) {
        Ok(t) => t,
        Err(e) => panic!("destination: {:?}", e.code),
    };
    let ticket = destination
        .first()
        .map(|t| t.ticket.clone())
        .unwrap_or_default();
    let stale = desktop.export_start(&acc_desktop::ExportStartInput {
        plan_id: "missing-plan".into(),
        ticket: ticket.clone(),
        acknowledged_losses: true,
    });
    assert!(stale.is_err());
    if let Err(err) = stale {
        assert_eq!(err.code, "EXP-7004");
    }
    let manifest = match desktop.export_start(&acc_desktop::ExportStartInput {
        plan_id: plan.plan_id,
        ticket,
        acknowledged_losses: true,
    }) {
        Ok(m) => m,
        Err(e) => panic!("export start: {:?}", e.code),
    };
    assert!(out.is_file());
    assert_eq!(manifest.sha256.len(), 64);

    let backup = match desktop.backup_create() {
        Ok(b) => b,
        Err(e) => panic!("backup: {:?}", e.code),
    };
    let second = match desktop.backup_create() {
        Ok(b) => b,
        Err(e) => panic!("second backup: {:?}", e.code),
    };
    assert!(backup.file_name.ends_with(".zip"));
    assert_ne!(backup.file_name, second.file_name);
    let backups = dir.path().join("demo").join("backups");
    assert!(backups.join(&backup.file_name).is_file());
    assert!(backups.join(&second.file_name).is_file());
    let audit = match desktop.audit_page(&acc_desktop::AuditPageInput { limit: 50 }) {
        Ok(a) => a,
        Err(e) => panic!("audit: {:?}", e.code),
    };
    assert!(audit.len() >= 3);
    assert!(desktop.list_projects().is_ok());
}
