#requires -Version 7.4
$ErrorActionPreference='Stop'
$PSNativeCommandUseErrorActionPreference=$true
Set-Location "$PSScriptRoot/.."
$env:PEEK_SANDBOX="$PWD/sandbox/oss-tests"
./scripts/fixtures.ps1
Push-Location apps/peek-viewer
try { node --test i18n.test.mjs } finally { Pop-Location }
cargo clippy --locked --workspace
cargo build --locked -p peek-thumb
cargo test --locked --workspace
./scripts/audit-oss.ps1
