use acc_model::ColumnId;
use acc_store::{AuditEntry, ProjectStore, StoreError};
use serde_json::json;
use std::io::Write;

fn main() -> Result<(), StoreError> {
    let mut args = std::env::args().skip(1);
    let db = args.next().unwrap_or_else(|| "project.db".to_string());
    let mut store = ProjectStore::open(db)?;
    let payload = json!({"note": "uncommitted"});
    store.write(
        AuditEntry::new(
            "ImportCommitted",
            "2026-12-30T00:00:00Z",
            "user",
            "0.1.0",
            &payload,
        ),
        |tx| {
            for i in 0..200u32 {
                tx.put_setting(&format!("kill-key-{i}"), "value")?;
                tx.put_chunk(ColumnId::from_u128(7), i, &vec![7u8; 4096])?;
            }
            println!("READY");
            let _ = std::io::stdout().flush();
            loop {
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
        },
    )
}
