# Fast test gate for the paper-loop slice: Blood tests, Rust crate tests, Rust eval harness.
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File scripts\loop-test.ps1 [-SkipBuild] [-Full]
param([switch]$SkipBuild, [switch]$Full)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'env.ps1')
$root = Split-Path -Parent $PSScriptRoot
$fail = 0

Push-Location (Join-Path $root 'loop')
try {
    & blood --db $env:BLOOD_DB check --all-errors
    if ($LASTEXITCODE -ne 0) { $fail++ }
    $targs = @('--db', $env:BLOOD_DB, 'test', '--engine', 'native', '--timeout', '180')
    if ($Full) { $targs += '--all-reaching' }
    & blood @targs
    if ($LASTEXITCODE -ne 0) { $fail++ }
} finally { Pop-Location }

foreach ($crate in @('sense', 'eval', 'trace', 'ui', 'relay', 'agent', 'speech')) {
    $dir = Join-Path $root "loop\$crate"
    if (-not (Test-Path (Join-Path $dir 'Cargo.toml'))) { continue }
    Push-Location $dir
    try {
        & cargo test
        if ($LASTEXITCODE -ne 0) { $fail++ }
    } finally { Pop-Location }
}

if (-not $SkipBuild) {
    & (Join-Path $PSScriptRoot 'loop-build.ps1')
    if ($LASTEXITCODE -ne 0) { $fail++ }
}

$eval = Join-Path $root 'build\scarpa-eval.exe'
if (Test-Path $eval) {
    & $eval
    if ($LASTEXITCODE -ne 0) { $fail++ }
} else {
    Write-Output 'scarpa-eval.exe not built — eval skipped'
}

if ($fail -gt 0) { Write-Output "LOOP TEST GATE FAILED ($fail failures)"; exit 1 }
Write-Output 'LOOP TEST GATE OK'
exit 0
