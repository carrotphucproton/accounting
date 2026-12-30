use acc_ingest::{
    CancelToken, CollectingSink, IngestError, Limits, ProjectDirs, RawWorkbook, SourceFormat,
    guard_and_store,
};
use acc_model::Sha256;
use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}
fn sample(name: &str) -> PathBuf {
    root().join("samples").join(name)
}
fn hostile(name: &str) -> PathBuf {
    root().join("spikes/fixtures/hostile").join(name)
}
fn tempdir() -> tempfile::TempDir {
    match tempfile::tempdir() {
        Ok(d) => d,
        Err(e) => panic!("tempdir: {e}"),
    }
}

fn store_and_read(
    path: &Path,
    limits: &Limits,
) -> (
    Result<(), IngestError>,
    Option<RawWorkbook>,
    Option<acc_ingest::ParseReport>,
) {
    let dir = tempdir();
    let proj = ProjectDirs::new(dir.path());
    let stored = guard_and_store(path, &proj, limits);
    let Ok(stored) = stored else {
        return (
            Err(stored.err().unwrap_or(IngestError::Cancelled)),
            None,
            None,
        );
    };
    let reader = acc_ingest::reader_for(stored.format);
    let mut sink = CollectingSink::new(false);
    let report = reader.read(&stored, &mut sink, &CancelToken::new());
    let wb = sink.into_workbook();
    match report {
        Ok(rep) => (Ok(()), Some(wb), Some(rep)),
        Err(e) => (Err(e), None, None),
    }
}

#[test]
fn valid_samples_copy_hash_and_read() {
    for (name, format) in [
        ("date_1904.xlsx", SourceFormat::Xlsx),
        ("edge_cases.xlsx", SourceFormat::Xlsx),
        ("hoadon_A.xlsx", SourceFormat::Xlsx),
        ("soketoan_B.xlsx", SourceFormat::Xlsx),
        ("hoadon_A.xls", SourceFormat::Xls),
    ] {
        let path = sample(name);
        let original_bytes = match fs::read(&path) {
            Ok(b) => b,
            Err(e) => panic!("read {name}: {e}"),
        };
        let dir = tempdir();
        let proj = ProjectDirs::new(dir.path());
        let stored = match guard_and_store(&path, &proj, &Limits::default()) {
            Ok(s) => s,
            Err(e) => panic!("guard {name}: {e}"),
        };
        assert_eq!(stored.format, format);
        assert_eq!(stored.sha256, Sha256::digest(&original_bytes));
        assert!(stored.stored_path.starts_with(&proj.sources));
        assert_ne!(stored.stored_path, path);
        let after = match fs::read(&path) {
            Ok(b) => b,
            Err(e) => panic!("read after {name}: {e}"),
        };
        assert_eq!(original_bytes, after, "source file changed");
        let copied = match fs::read(&stored.stored_path) {
            Ok(b) => b,
            Err(e) => panic!("read copy {name}: {e}"),
        };
        assert_eq!(copied, original_bytes);

        let reader = acc_ingest::reader_for(stored.format);
        let mut sink = CollectingSink::new(false);
        let report = match reader.read(&stored, &mut sink, &CancelToken::new()) {
            Ok(r) => r,
            Err(e) => panic!("read {name}: {e}"),
        };
        assert!(!report.incomplete, "{name} unexpectedly incomplete");
        let wb = sink.into_workbook();
        assert!(!wb.sheets.is_empty());
        assert!(wb.sheets.iter().any(|s| !s.cells.is_empty()));
    }
}

#[test]
fn broken_and_hostile_files_return_codes_without_panic() {
    let cases: &[(&Path, Option<&str>)] = &[
        (&sample("broken_not_excel.xlsx"), Some("ING-2002")),
        (&sample("broken_truncated.xlsx"), Some("ING-2005")),
        (&hostile("empty.xlsx"), Some("ING-2001")),
        (&hostile("wrong_magic.xlsx"), Some("ING-2002")),
        (&hostile("truncated.xlsx"), Some("ING-2005")),
        (&hostile("encrypted.xlsx"), Some("ING-2003")),
        (&hostile("zip_bomb.xlsx"), Some("ING-2004")),
        (&hostile("deep_xml.xlsx"), Some("ING-2004")),
        (&hostile("huge_dimension.xlsx"), None),
        (&hostile("deep_xml_entropy.xlsx"), None),
    ];
    for (path, expected_code) in cases {
        let (result, wb, report) = store_and_read(path, &Limits::default());
        match expected_code {
            Some(code) => match result {
                Err(e) => assert_eq!(e.code(), *code, "wrong code for {path:?}"),
                Ok(()) => panic!("expected guard reject for {path:?}"),
            },
            None => {
                assert!(result.is_ok(), "expected accept for {path:?}: {result:?}");
                assert!(wb.is_some());
                assert!(report.is_some());
            }
        }
    }
}

#[test]
fn guard_limits_are_enforced_per_kind() {
    let valid = sample("hoadon_A.xlsx");
    let dir = tempdir();
    let proj = ProjectDirs::new(dir.path());
    let cases: Vec<(Limits, &str)> = vec![
        (
            Limits {
                max_file_bytes: 10,
                ..Limits::default()
            },
            "ING-2004",
        ),
        (
            Limits {
                max_zip_entries: 1,
                ..Limits::default()
            },
            "ING-2004",
        ),
        (
            Limits {
                max_entry_uncompressed: 10,
                ..Limits::default()
            },
            "ING-2004",
        ),
        (
            Limits {
                max_total_uncompressed: 10,
                ..Limits::default()
            },
            "ING-2004",
        ),
        (
            Limits {
                max_compression_ratio: 1,
                ..Limits::default()
            },
            "ING-2004",
        ),
    ];
    for (limits, code) in cases {
        match guard_and_store(&valid, &proj, &limits) {
            Err(e) => assert_eq!(e.code(), code),
            Ok(_) => panic!("expected limit error {code}"),
        }
    }
}

#[test]
fn read_uses_copy_not_original() {
    let dir = tempdir();
    let source = dir.path().join("original.xlsx");
    if let Err(e) = fs::copy(sample("edge_cases.xlsx"), &source) {
        panic!("copy sample: {e}");
    }
    let proj = ProjectDirs::new(dir.path().join("project"));
    let stored = match guard_and_store(&source, &proj, &Limits::default()) {
        Ok(s) => s,
        Err(e) => panic!("guard: {e}"),
    };
    if let Err(e) = fs::write(&source, b"mutated") {
        panic!("mutate original: {e}");
    }
    let reader = acc_ingest::reader_for(stored.format);
    let mut sink = CollectingSink::new(false);
    match reader.read(&stored, &mut sink, &CancelToken::new()) {
        Ok(report) => assert!(!report.incomplete),
        Err(e) => panic!("read stored copy failed: {e}"),
    }
}

#[test]
fn guard_limit_max_sheets_and_reject_cleans_incoming() {
    let path = root().join("spikes/fixtures/x04_many_sheets.xlsx");
    let dir = tempdir();
    let proj = ProjectDirs::new(dir.path());
    let err = match guard_and_store(
        &path,
        &proj,
        &Limits {
            max_sheets: 2,
            ..Limits::default()
        },
    ) {
        Ok(_) => panic!("expected max_sheets rejection"),
        Err(e) => e,
    };
    assert_eq!(err.code(), "ING-2004");

    let rejected = hostile("wrong_magic.xlsx");
    let err = match guard_and_store(&rejected, &proj, &Limits::default()) {
        Ok(_) => panic!("expected rejection"),
        Err(e) => e,
    };
    assert_eq!(err.code(), "ING-2002");
    let leftovers: Vec<_> = match fs::read_dir(&proj.sources) {
        Ok(rd) => rd
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect(),
        Err(e) => panic!("read sources: {e}"),
    };
    assert!(
        leftovers.is_empty(),
        "rejected files must not leave sources behind: {leftovers:?}"
    );
}

#[test]
fn reader_rejects_tampered_stored_copy() {
    let dir = tempdir();
    let proj = ProjectDirs::new(dir.path());
    let stored = match guard_and_store(&sample("hoadon_A.xlsx"), &proj, &Limits::default()) {
        Ok(s) => s,
        Err(e) => panic!("guard: {e}"),
    };
    let mut bytes = match fs::read(&stored.stored_path) {
        Ok(b) => b,
        Err(e) => panic!("read copy: {e}"),
    };
    if let Some(last) = bytes.last_mut() {
        *last ^= 0xFF;
    }
    if let Err(e) = fs::write(&stored.stored_path, &bytes) {
        panic!("tamper copy: {e}");
    }
    let reader = acc_ingest::reader_for(stored.format);
    let mut sink = CollectingSink::new(false);
    let err = match reader.read(&stored, &mut sink, &CancelToken::new()) {
        Ok(_) => panic!("tampered copy must be rejected"),
        Err(e) => e,
    };
    assert_eq!(err.code(), "ING-2005");
}

#[test]
fn encrypted_legacy_xls_returns_ing_2003() {
    let (result, wb, report) = store_and_read(&hostile("encrypted_legacy.xls"), &Limits::default());
    assert!(wb.is_none());
    assert!(report.is_none());
    match result {
        Err(e) => assert_eq!(e.code(), "ING-2003"),
        Ok(()) => panic!("expected encrypted legacy rejection"),
    }
}
