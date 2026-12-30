# Scarpa deterministic design-eval harness (Phase 9 drawing surfaces + Phase 10 viewer).
#
# Usage:
#   pwsh -NoProfile scripts/design-eval.ps1 -Out design-eval-out [-Commit <sha>] [-UpdateGoldens] [-SkipBuild] [-SkipViewerBuild] [-SensitivityProbe] [-Jobs <n>] [-Only <id,id,...>] [-ReferencePython] [-EvalKit <path>]
#
# -Jobs is the worker pool size for independent subprocess work (default 8 —
# measured full-run wall at this schedule 108.0 s quiet default on the W1 branch,
# 115.4 s native and 116.9 s reference-python on the proof commit; 1 is the serial
# harness; 0 or less is rejected). -Only runs just the stages the named check ids need
# and writes a report with only those rows (python design-eval.py --only-list
# lists every id and its stages). -ReferencePython passes --reference-python:
# the pure-Python pixel kernels for every evalkit call site (the reference
# path). -EvalKit passes --evalkit <path>; without it the harness uses
# build\evalkit.exe when it exists, else tools\evalkit\target\release\evalkit.exe
# (built offline by this script when missing and -SkipBuild is not set).
#
# Builds the Rust viewer backend (`scripts/build-viewer.ps1` -> build/scarpa_viewer.dll
# + viewer/lib/scarpa_viewer.lib), then the native CLI with the documented Blood
# commands, then runs scripts/design-eval.py, which regenerates every committed
# artifact, measures real text boxes in Edge 159 (headless, localhost getBBox),
# checks contrast, layer bands, extension lines, the opening storey column, the
# titleblock composition and the Phase 9b ArchDetail benchmark (AD-M1..M5,
# AD-S1..S11, AD-E1..E2), captures the committed sheets and diffs them against
# the committed goldens, runs the Phase 10 viewer section (P10-CLI + P10-01..
# P10-12: every capture is a real `scarpa view --capture-png` invocation of the
# Rust/wgpu backend, golden runs on WARP via `--adapter cpu`, performance on
# `--adapter gpu`), and writes <Out>/report.md + report.json.
# -SensitivityProbe is an opt-in control (P9-05).
# Exit code 0 only when every implemented required check passes and no check
# is NOT IMPLEMENTED. No network access is used at eval time (cargo may fetch
# crates on a cold build).
param(
    [Parameter(Mandatory = $true)][string]$Out,
    [string]$Commit = '',
    [switch]$UpdateGoldens,
    [switch]$SkipBuild,
    [switch]$SkipViewerBuild,
    [switch]$SensitivityProbe,
    [int]$Jobs = 8,
    [string]$Only = '',
    [switch]$ReferencePython,
    [string]$EvalKit = ''
)
$ErrorActionPreference = 'Stop'
if ($Jobs -lt 1) { throw "-Jobs must be 1 or more (got $Jobs); 1 is the serial harness, 8 is the default pool" }
$root = Split-Path -Parent $PSScriptRoot
$env:Path = "$env:USERPROFILE\.cargo\bin;C:\Program Files\LLVM\bin;$env:LOCALAPPDATA\Programs\Blood\bin;$env:Path"
$exe = Join-Path $root 'build\scarpa-phase10.exe'
$dll = Join-Path $root 'build\scarpa_viewer.dll'
if (-not $SkipBuild) {
    if (-not $SkipViewerBuild) {
        & (Join-Path $PSScriptRoot 'build-viewer.ps1') | Select-Object -Last 4
        if ($LASTEXITCODE -ne 0) { throw 'build-viewer.ps1 failed' }
    }
    New-Item -ItemType Directory -Force (Join-Path $root 'build') | Out-Null
    Push-Location $root
    try {
        & blood build -o $exe 2>&1 | Select-Object -Last 1
        if ($LASTEXITCODE -ne 0) { throw 'blood build failed' }
    } finally { Pop-Location }
    # evalkit (RQ-182 native kernels) is built offline when the release binary
    # is not there yet; scripts/design-eval.py picks build\evalkit.exe by default.
    $ek = Join-Path $root 'build\evalkit.exe'
    if (-not (Test-Path $ek) -and (Test-Path (Join-Path $root 'tools\evalkit\Cargo.toml'))) {
        & cargo build --release --offline --manifest-path (Join-Path $root 'tools\evalkit\Cargo.toml') 2>&1 | Select-Object -Last 1
        if ($LASTEXITCODE -ne 0) { throw 'evalkit cargo build failed' }
        New-Item -ItemType Directory -Force (Join-Path $root 'build') | Out-Null
        Copy-Item (Join-Path $root 'tools\evalkit\target\release\evalkit.exe') $ek -Force
    }
}
if (-not (Test-Path $exe)) { throw "missing executable $exe" }
if (-not (Test-Path $dll)) { throw "missing viewer DLL $dll — run scripts/build-viewer.ps1" }
$commit = $Commit
if ([string]::IsNullOrEmpty($commit)) {
    Push-Location $root
    try { $commit = (& git rev-parse HEAD).Trim() } finally { Pop-Location }
}
$branch = ''
Push-Location $root
try { $branch = (& git rev-parse --abbrev-ref HEAD).Trim() } finally { Pop-Location }
$bloodVersion = ''
try { $bloodVersion = (& blood --version 2>&1 | Select-Object -First 1) } catch { $bloodVersion = 'blood' }
Push-Location $root
$pyArgs = @((Join-Path $PSScriptRoot 'design-eval.py'), '--out', $Out, '--commit', $commit, '--exe', $exe, '--blood', "$bloodVersion", '--branch', $branch)
if ($UpdateGoldens) { $pyArgs += '--update-goldens' }
if ($SensitivityProbe) { $pyArgs += '--sensitivity-probe' }
if ($Jobs -gt 0) { $pyArgs += @('--jobs', [string]$Jobs) }
if (-not [string]::IsNullOrEmpty($Only)) { $pyArgs += @('--only', $Only) }
if ($ReferencePython) { $pyArgs += '--reference-python' }
if (-not [string]::IsNullOrEmpty($EvalKit)) { $pyArgs += @('--evalkit', $EvalKit) }
try {
    & python @pyArgs
    $code = $LASTEXITCODE
} finally { Pop-Location }
exit $code
