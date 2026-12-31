#!/usr/bin/env python3
"""Static gate for the offline Windows installer configuration."""
from __future__ import annotations

import json
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
errors: list[str] = []

def check(condition: bool, message: str) -> None:
    if not condition:
        errors.append(message)

config = json.loads((ROOT / "src-tauri/tauri.conf.json").read_text(encoding="utf-8"))
bundle = config.get("bundle", {})
check(bundle.get("active") is True, "bundle.active must be true")
check("nsis" in bundle.get("targets", []), "bundle.targets must include nsis")
webview = bundle.get("windows", {}).get("webviewInstallMode", {})
check(webview.get("type") == "offlineInstaller", "WebView2 must use offlineInstaller mode")

csp = config.get("app", {}).get("security", {}).get("csp", "")
check("http://" not in csp and "https://" not in csp, "CSP must not allow remote origins")

capabilities = json.loads(
    (ROOT / "src-tauri/capabilities/default.json").read_text(encoding="utf-8")
)
permissions = capabilities.get("permissions", [])
for forbidden in ("shell:", "http:", "fs:", "updater:"):
    check(not any(p.startswith(forbidden) for p in permissions), f"forbidden permission {forbidden}")

for manifest in [ROOT / "Cargo.toml", *(ROOT / "crates").glob("*/Cargo.toml"), ROOT / "src-tauri/Cargo.toml"]:
    text = manifest.read_text(encoding="utf-8")
    for forbidden in ("tauri-plugin-updater", "tauri-plugin-http", "reqwest", "ureq"):
        check(forbidden not in text, f"{manifest.relative_to(ROOT)} must not depend on {forbidden}")

frontend = ROOT / "frontend"
for path in frontend.glob("*.js"):
    text = path.read_text(encoding="utf-8")
    for forbidden in ("fetch(", "XMLHttpRequest", "WebSocket(", "EventSource(", "https://", "http://"):
        check(forbidden not in text, f"{path.relative_to(ROOT)} must not contain {forbidden}")

if errors:
    print("OFFLINE CHECK FAILED")
    for error in errors:
        print(f" - {error}")
    sys.exit(1)
print("Offline packaging configuration check passed")
