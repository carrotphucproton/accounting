use std::path::PathBuf;

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

#[test]
fn offline_installer_config_is_locked_down() {
    let config_text = std::fs::read_to_string(workspace().join("src-tauri/tauri.conf.json"))
        .unwrap_or_else(|e| panic!("config read: {e}"));
    let config: serde_json::Value =
        serde_json::from_str(&config_text).unwrap_or_else(|e| panic!("config json: {e}"));
    assert_eq!(
        config.pointer("/bundle/active").and_then(|v| v.as_bool()),
        Some(true)
    );
    assert_eq!(
        config
            .pointer("/bundle/windows/webviewInstallMode/type")
            .and_then(|v| v.as_str()),
        Some("offlineInstaller")
    );
    let csp = config
        .pointer("/app/security/csp")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    assert!(!csp.contains("http://") && !csp.contains("https://"));

    for file in ["frontend/app.js", "frontend/state.js"] {
        let text = std::fs::read_to_string(workspace().join(file))
            .unwrap_or_else(|e| panic!("{file}: {e}"));
        for forbidden in ["fetch(", "XMLHttpRequest", "WebSocket(", "EventSource("] {
            assert!(
                !text.contains(forbidden),
                "{file} must not call network APIs"
            );
        }
    }
}
