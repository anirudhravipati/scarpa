# Builds the paper-loop slice: Blood CLI (loop/) and Rust crates (sense, eval).
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File scripts\loop-build.ps1 [-SkipCargo] [-SkipBlood]
param([switch]$SkipCargo, [switch]$SkipBlood)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'env.ps1')
$root = Split-Path -Parent $PSScriptRoot
$build = Join-Path $root 'build'
New-Item -ItemType Directory -Force $build | Out-Null

if (-not $SkipBlood) {
    Push-Location (Join-Path $root 'loop')
    try {
        & blood --db $env:BLOOD_DB check --all-errors
        if ($LASTEXITCODE -ne 0) { throw 'blood check failed' }
        & blood --db $env:BLOOD_DB build -o (Join-Path $build 'scarpa-loop.exe')
        if ($LASTEXITCODE -ne 0) { throw 'blood build failed' }
    } finally { Pop-Location }
}

if (-not $SkipCargo) {
    foreach ($crate in @('sense', 'eval', 'trace', 'ui', 'relay', 'agent', 'speech')) {
        $dir = Join-Path $root "loop\$crate"
        if (-not (Test-Path (Join-Path $dir 'Cargo.toml'))) { continue }
        Push-Location $dir
        try {
            & cargo build --release
            if ($LASTEXITCODE -ne 0) { throw "cargo build failed in loop/$crate" }
        } finally { Pop-Location }
    }
    $rel = Join-Path $env:CARGO_TARGET_DIR 'release'
    foreach ($name in @('scarpa-sense.exe', 'scarpa-eval.exe', 'scarpa-trace.exe', 'scarpa-ui.exe', 'scarpa-relay.exe', 'scarpa-agent.exe', 'scarpa-speech.exe')) {
        $src = Join-Path $rel $name
        if (Test-Path $src) { Copy-Item $src (Join-Path $build $name) -Force }
    }
}

Get-ChildItem $build -Filter 'scarpa-*.exe' -ErrorAction SilentlyContinue | ForEach-Object {
    "built $($_.Name) $($_.Length) bytes"
}
exit 0
