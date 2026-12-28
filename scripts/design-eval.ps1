# Scarpa deterministic design-eval harness (Phase 9 drawing surfaces + Phase 10 viewer contract).
#
# Usage:
#   pwsh -NoProfile scripts/design-eval.ps1 -Out design-eval-out [-Commit <sha>] [-UpdateGoldens] [-SkipBuild] [-SensitivityProbe]
#
# Builds the native CLI with the documented Blood commands, then runs
# scripts/design-eval.py, which regenerates every committed artifact, measures
# real text boxes in Edge 159 (headless, localhost getBBox), checks contrast,
# layer bands, extension lines, the opening storey column, the titleblock
# composition and the Phase 9b ArchDetail benchmark (AD-M1..M5, AD-S1..S11,
# AD-E1..E2: the committed detail fixture and its 1:10 A3 sheet), captures the
# committed sheets and diffs them against the committed goldens, runs the
# Phase 10 viewer section (P10-CLI + P10-01..P10-12: pre-Rust artefact-only
# checks pass on the pure-Blood viewer artefacts written by the
# scarpa.viewer_emit development entry; frame/PNG checks are reported
# NOT IMPLEMENTED until the Rust/wgpu backend exists), and writes
# <Out>/report.md + report.json.
# -SensitivityProbe is an opt-in control (P9-05): it deletes one visible
# 0.13 mm hatch stroke from a copy of the families sheet PDF, re-measures the
# same box-filtered raster parity and asserts the measure rises by at least
# 0.005 % of the page (metrics/pdf-parity-sensitivity.json).
# Exit code 0 only when every implemented required check passes and no check
# is NOT IMPLEMENTED. No network access is used.
param(
    [Parameter(Mandatory = $true)][string]$Out,
    [string]$Commit = '',
    [switch]$UpdateGoldens,
    [switch]$SkipBuild,
    [switch]$SensitivityProbe
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$env:Path = "C:\Program Files\LLVM\bin;$env:LOCALAPPDATA\Programs\Blood\bin;$env:Path"
$exe = Join-Path $root 'build\scarpa-phase10.exe'
$emitExe = Join-Path $root 'build\scarpa-phase10-emit.exe'
if (-not $SkipBuild) {
    New-Item -ItemType Directory -Force (Join-Path $root 'build') | Out-Null
    Push-Location $root
    try {
        & blood build -o $exe 2>&1 | Select-Object -Last 1
        if ($LASTEXITCODE -ne 0) { throw 'blood build failed' }
        # Phase 10 pre-Rust viewer artefact emitter (development entry; the
        # shipped `scarpa view --capture-png` path still refuses typed until
        # the Rust/wgpu backend exists).
        & blood build scarpa.viewer_emit.main -o $emitExe 2>&1 | Select-Object -Last 1
        if ($LASTEXITCODE -ne 0) { throw 'blood build scarpa.viewer_emit.main failed' }
    } finally { Pop-Location }
}
if (-not (Test-Path $exe)) { throw "missing executable $exe" }
if (-not (Test-Path $emitExe)) { throw "missing executable $emitExe" }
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
$pyArgs = @((Join-Path $PSScriptRoot 'design-eval.py'), '--out', $Out, '--commit', $commit, '--exe', $exe, '--blood', "$bloodVersion", '--branch', $branch, '--viewer-emit', $emitExe)
if ($UpdateGoldens) { $pyArgs += '--update-goldens' }
if ($SensitivityProbe) { $pyArgs += '--sensitivity-probe' }
try {
    & python @pyArgs
    $code = $LASTEXITCODE
} finally { Pop-Location }
exit $code
