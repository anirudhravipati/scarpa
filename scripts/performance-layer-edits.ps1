#requires -Version 5.1
<#
.SYNOPSIS
  Phase 7 D7 ride-along harness: coupled layer-edit (edit-layer) and materials
  takeoff timings for Scarpa.

.DESCRIPTION
  Times a fixed set of CLI workloads on the built native executable and records
  p50 / p95 / p99 wall clock (nearest rank over N timed runs after one warm-up)
  plus the peak working set of each child process. Numbers are one host's
  recording, not a benchmark claim.

  Workloads cover the two edit-layer targets (the legacy insulated wall element
  and the families external-wall type), the edit followed by a plan render, the
  materials schedule / report / sheet of the materials fixture. The committed
  fixtures are never modified: every edit writes to the scratch directory.
  Every run's exit code is recorded.

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts\performance-layer-edits.ps1 -Exe build\scarpa-phase7.exe -Label phase7 -Runs 21 -OutCsv build\perf-phase7.csv
#>
param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [Parameter(Mandatory = $true)][string]$Label,
    [int]$Runs = 21,
    [int]$Warmup = 1,
    [string]$OutCsv = "build\perf-$Label.csv",
    [string]$ScratchDir = "build\perf-assemblies"
)

$ErrorActionPreference = "Stop"
$root = (Get-Location).Path
if (-not (Test-Path $Exe)) { throw "executable not found: $Exe" }
$exePath = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force -Path $ScratchDir | Out-Null
New-Item -ItemType Directory -Force -Path (Split-Path $OutCsv -Parent) | Out-Null

$wallJson = "examples\insulated-wall.scarpa.json"
$familiesJson = "examples\office-archetype-families.scarpa.json"
$materialsJson = "examples\office-archetype-families-materials.scarpa.json"
$materialsA101Args = @("A101", "Mid-rise office archetype, materials fixture: general arrangement - ground plan, section y = 19 m, elevation -Y and materials takeoff", "plan:ground:1200@250", "section:y:19000:-y@250", "elevation@250", "schedule:materials")

function Quote([string]$a) {
    if ($a -match '[\s"]') { return '"' + ($a -replace '"', '\"') + '"' }
    return $a
}

# name | fixture | argument list, or Chain = list of argument lists (timed as one sample)
$workloads = @(
    @{ Name = "wall-report";            Fixture = "wall"; Runs = $Runs; A = @($wallJson) },
    @{ Name = "wall-edit-layer";        Fixture = "wall"; Runs = $Runs; A = @("edit-layer", $wallJson, "wall-south", "1", "thickness", "200000", "$ScratchDir\wall-edited.json") },
    @{ Name = "wall-edit-material";     Fixture = "wall"; Runs = $Runs; A = @("edit-layer", $wallJson, "wall-south", "1", "material", "brick", "$ScratchDir\wall-brick.json") },
    @{ Name = "families-report";        Fixture = "families"; Runs = $Runs; A = @($familiesJson) },
    @{ Name = "families-edit-layer";    Fixture = "families"; Runs = $Runs; A = @("edit-layer", $familiesJson, "external-wall", "1", "thickness", "100000", "$ScratchDir\families-edited.json") },
    @{ Name = "families-edit-layer-render"; Fixture = "families"; Runs = $Runs; Chain = @(
            @("edit-layer", $familiesJson, "external-wall", "1", "thickness", "100000", "$ScratchDir\families-edited.json"),
            @("render", "$ScratchDir\families-edited.json", "$ScratchDir\families-edited.svg", "plan:ground:1200")) },
    @{ Name = "materials-report";       Fixture = "materials"; Runs = $Runs; A = @($materialsJson) },
    @{ Name = "materials-schedule";     Fixture = "materials"; Runs = $Runs; A = @("schedule", $materialsJson, "$ScratchDir\materials.txt", "materials") },
    @{ Name = "materials-sheet-a101";   Fixture = "materials"; Runs = $Runs; A = @("sheet", $materialsJson, "$ScratchDir\materials.svg") + $materialsA101Args },
    @{ Name = "materials-edit-layer";   Fixture = "materials"; Runs = $Runs; A = @("edit-layer", $materialsJson, "external-wall", "1", "thickness", "100000", "$ScratchDir\materials-edited.json") }
)

function Measure-One([string[]]$Arguments) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $exePath
    $psi.Arguments = ($Arguments | ForEach-Object { Quote $_ }) -join " "
    $psi.WorkingDirectory = $root
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $p = [System.Diagnostics.Process]::Start($psi)
    $null = $p.Handle   # retain the handle so PeakWorkingSet64 stays readable after exit
    $null = $p.StandardOutput.ReadToEndAsync()
    $null = $p.StandardError.ReadToEndAsync()
    $peak = 0L
    while (-not $p.HasExited) {
        try { $ws = $p.WorkingSet64; if ($ws -gt $peak) { $peak = $ws } } catch { }
    }
    $sw.Stop()
    try { if ($p.PeakWorkingSet64 -gt $peak) { $peak = $p.PeakWorkingSet64 } } catch { }
    $code = $p.ExitCode
    return @{ ms = $sw.Elapsed.TotalMilliseconds; peak = $peak; code = $code }
}

$rows = @()
foreach ($w in $workloads) {
    $samples = @()
    $peakMax = 0L
    $codes = @()
    $runCount = [int]$w.Runs
    for ($i = 0; $i -lt ($Warmup + $runCount); $i++) {
        if ($w.ContainsKey("Chain")) {
            $total = 0.0
            $peak = 0L
            $code = 0
            foreach ($step in $w.Chain) {
                $r = Measure-One $step
                $total += $r.ms
                if ($r.peak -gt $peak) { $peak = $r.peak }
                if ($r.code -ne 0) { $code = $r.code }
            }
        } else {
            $r = Measure-One $w.A
            $total = $r.ms
            $peak = $r.peak
            $code = $r.code
        }
        $codes += $code
        if ($i -ge $Warmup) {
            $samples += $total
            if ($peak -gt $peakMax) { $peakMax = $peak }
        }
    }
    $sorted = $samples | Sort-Object
    $n = $sorted.Count
    $p50 = $sorted[[int][Math]::Ceiling(0.50 * $n) - 1]
    $p95 = $sorted[[int][Math]::Ceiling(0.95 * $n) - 1]
    $p99 = $sorted[[int][Math]::Ceiling(0.99 * $n) - 1]
    $min = $sorted[0]
    $max = $sorted[$n - 1]
    $failCodes = @($codes | Where-Object { $_ -ne 0 }).Count
    $row = [pscustomobject]@{
        label = $Label
        workload = $w.Name
        fixture = $w.Fixture
        runs = $n
        p50_ms = [Math]::Round($p50, 1)
        p95_ms = [Math]::Round($p95, 1)
        p99_ms = [Math]::Round($p99, 1)
        min_ms = [Math]::Round($min, 1)
        max_ms = [Math]::Round($max, 1)
        peak_ws_mb = [Math]::Round($peakMax / 1MB, 2)
        nonzero_exit = $failCodes
    }
    $rows += $row
    Write-Host ("{0,-8} {1,-26} p50 {2,8:N1}  p95 {3,8:N1}  p99 {4,8:N1}  peak {5,6:N2} MB  runs {6}  bad-exits {7}" -f $Label, $w.Name, $row.p50_ms, $row.p95_ms, $row.p99_ms, $row.peak_ws_mb, $row.runs, $row.nonzero_exit)
}
$rows | Export-Csv -Path $OutCsv -NoTypeInformation -Encoding UTF8
