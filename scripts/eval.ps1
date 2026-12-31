# Thin wrapper around the Rust paper-loop eval harness (loop/eval, crate scarpa-eval).
# All scenario logic lives in Rust; this only builds/copies build\scarpa-eval.exe if missing
# and forwards flags.
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File scripts\eval.ps1 [-Build] [-Keep] [-Only <name>[,<name>...]]
param(
    [switch]$Build,
    [switch]$Keep,
    [string[]]$Only
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'env.ps1')
$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root 'build\scarpa-eval.exe'

if (-not (Test-Path $exe)) {
    $crate = Join-Path $root 'loop\eval'
    Push-Location $crate
    try {
        & cargo build --release
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    } finally { Pop-Location }
    $src = Join-Path $env:CARGO_TARGET_DIR 'release\scarpa-eval.exe'
    New-Item -ItemType Directory -Force (Join-Path $root 'build') | Out-Null
    Copy-Item $src $exe -Force
}

$evalArgs = @()
if ($Build) { $evalArgs += '--build' }
if ($Keep) { $evalArgs += '--keep' }
foreach ($name in $Only) {
    $evalArgs += '--only'
    $evalArgs += $name
}
& $exe @evalArgs
exit $LASTEXITCODE
