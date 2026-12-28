# Scarpa deterministic design-eval harness (Phase 9 drawing surfaces).
#
# Usage:
#   pwsh -NoProfile scripts/design-eval.ps1 -Out design-eval-out [-Commit <sha>] [-UpdateGoldens]
#
# Builds the native CLI with the documented Blood commands, then runs
# scripts/design-eval.py, which regenerates every committed artifact, measures
# real text boxes in Edge 159 (headless, localhost getBBox), checks contrast,
# layer bands, extension lines, the opening storey column and the titleblock
# composition, captures the 13 committed sheets and diffs them against the
# committed goldens, and writes <Out>/report.md + report.json.
# Exit code 0 only when every implemented required check passes and no check
# is NOT IMPLEMENTED. No network access is used.
param(
    [Parameter(Mandatory = $true)][string]$Out,
    [string]$Commit = '',
    [switch]$UpdateGoldens,
    [switch]$SkipBuild
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$env:Path = "C:\Program Files\LLVM\bin;$env:LOCALAPPDATA\Programs\Blood\bin;$env:Path"
$exe = Join-Path $root 'build\scarpa-phase9.exe'
if (-not $SkipBuild) {
    New-Item -ItemType Directory -Force (Join-Path $root 'build') | Out-Null
    Push-Location $root
    try {
        & blood build -o $exe 2>&1 | Select-Object -Last 1
        if ($LASTEXITCODE -ne 0) { throw 'blood build failed' }
    } finally { Pop-Location }
}
if (-not (Test-Path $exe)) { throw "missing executable $exe" }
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
try {
    & python @pyArgs
    $code = $LASTEXITCODE
} finally { Pop-Location }
exit $code
