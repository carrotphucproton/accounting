use std::process::Command;

#[test]
fn panic_hook_redacts_payload_on_stderr() {
    let exe = env!("CARGO_BIN_EXE_panic_probe");
    let output = match Command::new(exe).output() {
        Ok(o) => o,
        Err(e) => panic!("run panic_probe: {e}"),
    };
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("message redacted"), "stderr: {stderr}");
    for marker in [
        "SECRET_CELL_VALUE_9f2",
        "MARKER_HEADER_7a1",
        "/home/secret/full/path.xlsx",
    ] {
        assert!(!stderr.contains(marker), "stderr leaked {marker}: {stderr}");
    }
}
