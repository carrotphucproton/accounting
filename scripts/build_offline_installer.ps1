# Build the Windows offline installer. Run on a clean Windows 10/11 machine with
# the Rust toolchain, Node.js and cargo-tauri preinstalled; all dependencies must
# already be vendored/cached because the build must not use the network.
$ErrorActionPreference = "Stop"
Set-Location (Join-Path $PSScriptRoot "..")

python scripts/check_offline_ready.py
node --test frontend/state.test.cjs
cargo fmt --all --check
cargo clippy --workspace --all-targets --offline --locked -- -D warnings
cargo test --workspace --offline --locked
Push-Location src-tauri
try {
    cargo tauri build --bundles nsis
} finally {
    Pop-Location
}

$installer = $null
foreach ($candidate in @("target/release/bundle/nsis", "src-tauri/target/release/bundle/nsis")) {
    if (Test-Path $candidate) {
        $installer = Get-ChildItem -Path $candidate -Filter "*.exe" | Select-Object -First 1
        if ($installer) { break }
    }
}
if (-not $installer) { throw "NSIS installer was not produced" }
New-Item -ItemType Directory -Force -Path "dist" | Out-Null
Copy-Item $installer.FullName "dist/"
$hash = (Get-FileHash $installer.FullName -Algorithm SHA256).Hash.ToLower()
"$($installer.Name)  sha256=$hash" | Set-Content "dist/SHA256SUMS.txt"
Write-Host "Installer ready: dist/$($installer.Name)"
