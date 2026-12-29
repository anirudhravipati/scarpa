# DXF spike build + run.
#
# A Blood `.Path` dependency must resolve to a workspace member, and the
# repository root has no `workspace.blood` (and this spike is additive only:
# nothing outside spikes/dxf/ is touched). So the script stages a throwaway
# workspace under spikes/dxf/build/ws/ (gitignored):
#
#   build/ws/workspace.blood            members: ["scarpa", "dxf"]
#   build/ws/scarpa/                    byte copy of the repository's package.blood + src/ (+ viewer/lib)
#   build/ws/dxf/                       this spike's blood/*.blood.txt copied in as *.blood
#
# The spike then builds against the repository's own `scarpa-core` package
# (the copy is refreshed on every run, so it is the current checkout).
#
# Usage:
#   powershell -NoProfile -ExecutionPolicy Bypass -File spikes/dxf/build.ps1 [-Probe stats|export|roundtrip|all]
param(
    [string]$Probe = 'stats',
    [string]$Model = 'examples/ordinary-house.scarpa',
    [string]$Level = 'ground',
    [string]$Out = 'spikes/dxf/samples/ordinary-house-plan-ground.dxf'
)

$ErrorActionPreference = 'Stop'
$SpikeRoot = Split-Path -Parent $MyInvocation.MyCommand.Path
$RepoRoot = (Resolve-Path (Join-Path $SpikeRoot '..\..')).Path
$WsDir = Join-Path $SpikeRoot 'build/ws'
$ScarpaCopy = Join-Path $WsDir 'scarpa'
$DxfPkg = Join-Path $WsDir 'dxf'
$blood = Join-Path $env:LOCALAPPDATA 'Programs/Blood/bin/blood.exe'
if (-not (Test-Path $blood)) { throw "blood.exe not found at $blood" }
$env:Path = "$(Split-Path $blood);C:\Program Files\LLVM\bin;" + $env:Path

# ---------------------------------------------------------------- 1. stage ---
New-Item -ItemType Directory -Force -Path $ScarpaCopy, $DxfPkg | Out-Null
if (Test-Path (Join-Path $ScarpaCopy 'src')) { Remove-Item -Recurse -Force (Join-Path $ScarpaCopy 'src') }
Copy-Item (Join-Path $RepoRoot 'src') (Join-Path $ScarpaCopy 'src') -Recurse -Force
# The scratch copy drops the repository's `test_deps` line (hemostat, a Git dep)
# because the spike only builds the library; tests are never compiled here.
$pkgText = Get-Content -Raw (Join-Path $RepoRoot 'package.blood')
$pkgText = [regex]::Replace($pkgText, '(?m)^\s*test_deps:[^\r\n]*\r?\n', '')
Set-Content -Encoding ascii (Join-Path $ScarpaCopy 'package.blood') $pkgText
New-Item -ItemType Directory -Force -Path (Join-Path $ScarpaCopy 'viewer/lib') | Out-Null
Copy-Item (Join-Path $RepoRoot 'viewer/lib/scarpa_viewer.lib') (Join-Path $ScarpaCopy 'viewer/lib/scarpa_viewer.lib') -Force
Set-Content -Encoding ascii (Join-Path $WsDir 'workspace.blood') 'Workspace { members: ["scarpa", "dxf"] }'

Get-ChildItem (Join-Path $SpikeRoot 'blood') -Filter '*.blood.txt' | ForEach-Object {
    $dest = Join-Path $DxfPkg ($_.Name -replace '\.txt$', '')
    Copy-Item $_.FullName $dest -Force
}

# ---------------------------------------------------------------- 2. build ---
Push-Location $DxfPkg
try {
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    & $blood build dxf_spike.main -o dxf_spike.exe
    if ($LASTEXITCODE -ne 0) { throw 'blood build failed' }
    $sw.Stop()
    Write-Host ("[dxf-spike] build {0:N1} s" -f $sw.Elapsed.TotalSeconds)
} finally {
    Pop-Location
}

# ------------------------------------------------------------------ 3. run ---
$exe = Join-Path $DxfPkg 'dxf_spike.exe'
$outDir = Split-Path -Parent (Join-Path $RepoRoot $Out)
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
Push-Location $RepoRoot
try {
    & $exe $Probe $Model $Level $Out
    exit $LASTEXITCODE
} finally {
    Pop-Location
}
