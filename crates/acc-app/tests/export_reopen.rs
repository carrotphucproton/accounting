use acc_app::ProjectSession;
use acc_export::{Destination, write_verified};
use acc_model::{
    CancelToken, ColumnSpec, DatasetId, LogicalType, NormSpec, Region, SheetId, TableSpec,
};
use std::path::{Path, PathBuf};

fn sample(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../samples")
        .join(name)
}

#[test]
fn reopened_project_protects_sources_in_export_plan() {
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(e) => panic!("tempdir: {e}"),
    };
    let root: &Path = dir.path();
    let mut session = match ProjectSession::create(root, "demo") {
        Ok(s) => s,
        Err(e) => panic!("create: {}", e.code),
    };
    if let Err(e) = session.import_files(&[sample("hoadon_A.xlsx")]) {
        panic!("import: {}", e.code);
    }
    let sources = session.sources();
    let source = match sources.first() {
        Some(s) => s,
        None => panic!("source missing"),
    };
    let sheet = match source.sheets.first() {
        Some(s) => s,
        None => panic!("sheet missing"),
    };
    let proposals = match session.proposals_for_source(&source.source_id) {
        Ok(p) => p,
        Err(e) => panic!("proposals: {}", e.code),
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
        dataset: DatasetId::from_u128(889),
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
    if let Err(e) = session.confirm_table(&spec) {
        panic!("confirm: {}", e.code);
    }
    drop(session);

    let session = match ProjectSession::open(root, "demo") {
        Ok(s) => s,
        Err(e) => panic!("open: {}", e.code),
    };
    let dataset_id = DatasetId::from_u128(889).0.to_string();
    let export = match session.export_data(&dataset_id, 0) {
        Ok(e) => e,
        Err(e) => panic!("export data: {}", e.code),
    };
    let plan = match acc_export::plan(&export.data, &export.options) {
        Ok(p) => p,
        Err(e) => panic!("plan: {}", e.code),
    };
    assert!(
        plan.protected_paths
            .iter()
            .any(|path| path.ends_with("project.db"))
    );
    let source_path = session.root().join("sources").join(&source.sha256);
    assert!(
        plan.protected_paths.iter().any(|path| path == &source_path),
        "source path missing from protected paths"
    );
    assert!(
        plan.protected_hashes
            .iter()
            .any(|hash| hash.to_string() == source.sha256)
    );

    let err = write_verified(&plan, &Destination::new(&source_path), &CancelToken::new()).err();
    let err = err.unwrap_or_else(|| panic!("expected source path refusal"));
    assert_eq!(err.code, "EXP-7001");

    let copy = dir.path().join("copy.xlsx");
    std::fs::copy(&source_path, &copy).unwrap_or_else(|e| panic!("copy: {e}"));
    let err = write_verified(&plan, &Destination::new(&copy), &CancelToken::new()).err();
    let err = err.unwrap_or_else(|| panic!("expected source hash refusal"));
    assert_eq!(err.code, "EXP-7001");
}
