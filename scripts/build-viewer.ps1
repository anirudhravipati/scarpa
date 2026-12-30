# Builds the Scarpa embedded viewer backend (viewer/ Rust crate: wgpu + fontdue + png)
# and installs its outputs where the Blood package and the CLI expect them:
#
#   viewer/target/release/scarpa_viewer.dll      -> build/scarpa_viewer.dll
#   viewer/target/release/scarpa_viewer.dll.lib  -> viewer/lib/scarpa_viewer.lib   (package-internal import library; committed)
#
# Usage:
#   pwsh -NoProfile scripts/build-viewer.ps1 [-SkipCargo] [-CheckOnly]
#
# Without -SkipCargo the script builds the release DLL and then runs the crate's
# unit tests (`cargo test --lib` — 6 tests: camera 2 + instancing 4).
#
# -SkipCargo   reuse the existing target/release binaries (only copy + print hashes)
# -CheckOnly   do not copy anything; just verify the artifacts exist and print versions/hashes
#
# Prints: rustc version, cargo version, DLL path + sha256, import-library sha256.
# Fails with a clear message when the Rust toolchain is missing:
#   "Rust toolchain not installed (cargo not found on PATH or in %USERPROFILE%\.cargo\bin)"
param(
    [switch]$SkipCargo,
    [switch]$CheckOnly
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$env:Path = "$env:USERPROFILE\.cargo\bin;C:\Program Files\LLVM\bin;$env:Path"
$cargo = Get-Command cargo -ErrorAction SilentlyContinue
if (-not $cargo) {
    throw 'Rust toolchain not installed (cargo not found on PATH or in %USERPROFILE%\.cargo\bin) — install rustup stable-x86_64-pc-windows-msvc (see docs/phase10-viewer.md)'
}
$dll = Join-Path $root 'viewer\target\release\scarpa_viewer.dll'
$dllLib = Join-Path $root 'viewer\target\release\scarpa_viewer.dll.lib'
if (-not $SkipCargo) {
    Push-Location $root
    try {
        & cargo build --release --manifest-path (Join-Path $root 'viewer\Cargo.toml') --lib
        if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
        & cargo test --manifest-path (Join-Path $root 'viewer\Cargo.toml') --lib
        if ($LASTEXITCODE -ne 0) { throw 'cargo test --lib failed' }
    } finally { Pop-Location }
}
if (-not (Test-Path $dll)) { throw "missing $dll — run scripts/build-viewer.ps1 without -SkipCargo" }
if (-not (Test-Path $dllLib)) { throw "missing $dllLib — run scripts/build-viewer.ps1 without -SkipCargo" }
if (-not $CheckOnly) {
    New-Item -ItemType Directory -Force (Join-Path $root 'build'), (Join-Path $root 'viewer\lib') | Out-Null
    Copy-Item $dll (Join-Path $root 'build\scarpa_viewer.dll') -Force
    Copy-Item $dllLib (Join-Path $root 'viewer\lib\scarpa_viewer.lib') -Force
}
$rustcVersion = (& rustc -V)
$cargoVersion = (& cargo -V)
$dllHash = (Get-FileHash -Algorithm SHA256 (Join-Path $root 'build\scarpa_viewer.dll')).Hash.ToLowerInvariant()
$libHash = (Get-FileHash -Algorithm SHA256 (Join-Path $root 'viewer\lib\scarpa_viewer.lib')).Hash.ToLowerInvariant()
$dllBytes = (Get-Item (Join-Path $root 'build\scarpa_viewer.dll')).Length
$libBytes = (Get-Item (Join-Path $root 'viewer\lib\scarpa_viewer.lib')).Length
Write-Output "rustc: $rustcVersion"
Write-Output "cargo: $cargoVersion"
Write-Output "build/scarpa_viewer.dll bytes=$dllBytes sha256=$dllHash"
Write-Output "viewer/lib/scarpa_viewer.lib bytes=$libBytes sha256=$libHash"
