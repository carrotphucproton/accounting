#![no_main]
use acc_ingest::{
    guard_and_store, reader_for, CancelToken, CollectingSink, Limits, ProjectDirs,
};
use libfuzzer_sys::fuzz_target;
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fuzz_target!(|data: &[u8]| {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let base = std::env::temp_dir().join(format!("acc-fuzz-reader-{}-{n}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    let input = base.join("input.bin");
    if std::fs::write(&input, data).is_err() {
        return;
    }
    let proj = ProjectDirs::new(base.join("project"));
    if let Ok(stored) = guard_and_store(&input, &proj, &Limits::default()) {
        let reader = reader_for(stored.format);
        let mut sink = CollectingSink::new(false);
        let _ = reader.read(&stored, &mut sink, &CancelToken::new());
    }
    let _ = std::fs::remove_dir_all(&base);
});
