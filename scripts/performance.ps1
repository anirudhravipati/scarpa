#requires -Version 5.1
<#
.SYNOPSIS
  D7 pack performance harness for Scarpa.

.DESCRIPTION
  Times a fixed set of CLI workloads on the built native executable and
  records p50 / p95 / p99 wall clock (nearest rank over N timed runs after one
  warm-up) plus the peak working set of each child process. Numbers are one
  host's recording, not a benchmark claim.

  Run it from a checkout root: the script executes the example JSON files in
  that checkout with the executable it is given, so a baseline checkout and a
  branch checkout are measured with the same methodology.

.EXAMPLE
  powershell -NoProfile -File scripts\performance.ps1 -Exe build\scarpa-phase5.exe -Label branch -Runs 21 -OutCsv build\perf-branch.csv
#>
param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [Parameter(Mandatory = $true)][string]$Label,
    [int]$Runs = 21,
    [int]$Warmup = 1,
    [string]$OutCsv = "build\perf-$Label.csv",
    [string]$ScratchDir = "build\perf-scratch"
)

$ErrorActionPreference = "Stop"
$root = (Get-Location).Path
if (-not (Test-Path $Exe)) { throw "executable not found: $Exe" }
$exePath = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force -Path $ScratchDir | Out-Null
New-Item -ItemType Directory -Force -Path (Split-Path $OutCsv -Parent) | Out-Null

function Quote([string]$a) {
    if ($a -match '[\s"]') { return '"' + ($a -replace '"', '\"') + '"' }
    return $a
}

# name | example JSON | arguments (view / schedule kind / sheet panels)
$workloads = @(
    @{ Name = "wall-report";               Fixture = "insulated-wall";    Args = @("examples\insulated-wall.scarpa.json") },
    @{ Name = "wall-elevation";            Fixture = "insulated-wall";    Args = @("render", "examples\insulated-wall.scarpa.json", "$ScratchDir\out.svg", "elevation") },
    @{ Name = "wall-takeoff";              Fixture = "insulated-wall";    Args = @("schedule", "examples\insulated-wall.scarpa.json", "$ScratchDir\out.txt", "takeoff") },
    @{ Name = "wall-sheet";                Fixture = "insulated-wall";    Args = @("sheet", "examples\insulated-wall.scarpa.json", "$ScratchDir\out.svg", "A101", "Wall elevation and takeoff", "elevation@100", "schedule:takeoff") },
    @{ Name = "house-report";              Fixture = "ordinary-house";    Args = @("examples\ordinary-house.scarpa.json") },
    @{ Name = "house-elevation";           Fixture = "ordinary-house";    Args = @("render", "examples\ordinary-house.scarpa.json", "$ScratchDir\out.svg", "elevation") },
    @{ Name = "house-plan";                Fixture = "ordinary-house";    Args = @("render", "examples\ordinary-house.scarpa.json", "$ScratchDir\out.svg", "plan:ground:1200") },
    @{ Name = "house-takeoff";             Fixture = "ordinary-house";    Args = @("schedule", "examples\ordinary-house.scarpa.json", "$ScratchDir\out.txt", "takeoff") },
    @{ Name = "house-sheet-a101";          Fixture = "ordinary-house";    Args = @("sheet", "examples\ordinary-house.scarpa.json", "$ScratchDir\out.svg", "A101", "General arrangement: plan, section and door/window schedule", "plan:ground:1200@100", "section:x:6000:-x@100", "schedule:openings") },
    @{ Name = "hapco-report";              Fixture = "hapco";             Args = @("examples\hapco-house-26-4.scarpa.json") },
    @{ Name = "hapco-elevation";           Fixture = "hapco";             Args = @("render", "examples\hapco-house-26-4.scarpa.json", "$ScratchDir\out.svg", "elevation") },
    @{ Name = "hapco-plan";                Fixture = "hapco";             Args = @("render", "examples\hapco-house-26-4.scarpa.json", "$ScratchDir\out.svg", "plan:living:1200") },
    @{ Name = "hapco-takeoff";             Fixture = "hapco";             Args = @("schedule", "examples\hapco-house-26-4.scarpa.json", "$ScratchDir\out.txt", "takeoff") },
    @{ Name = "hapco-sheet-a101";          Fixture = "hapco";             Args = @("sheet", "examples\hapco-house-26-4.scarpa.json", "$ScratchDir\out.svg", "A101", "HAPCo House, 644 Lanai Avenue reconstruction: plan, cross section, elevation -Y and door/window schedule", "plan:living:1200@100", "section:x:4450:-x@100", "elevation@100", "schedule:openings") },
    @{ Name = "school-report";             Fixture = "school";            Args = @("examples\school-archetype.scarpa.json") },
    @{ Name = "school-elevation";          Fixture = "school";            Args = @("render", "examples\school-archetype.scarpa.json", "$ScratchDir\out.svg", "elevation") },
    @{ Name = "school-plan";               Fixture = "school";            Args = @("render", "examples\school-archetype.scarpa.json", "$ScratchDir\out.svg", "plan:ground:1200") },
    @{ Name = "school-takeoff";            Fixture = "school";            Args = @("schedule", "examples\school-archetype.scarpa.json", "$ScratchDir\out.txt", "takeoff") },
    @{ Name = "school-sheet-a101";         Fixture = "school";            Args = @("sheet", "examples\school-archetype.scarpa.json", "$ScratchDir\out.svg", "A101", "Primary school archetype: general arrangement - plan (cut 1.2 m), cross section, elevation -Y and space schedule", "plan:ground:1200@500", "section:x:44500:-x@100", "elevation@500", "schedule:spaces") },
    @{ Name = "office-report";             Fixture = "office";            Args = @("examples\office-archetype.scarpa.json") },
    @{ Name = "office-elevation";          Fixture = "office";            Args = @("render", "examples\office-archetype.scarpa.json", "$ScratchDir\out.svg", "elevation") },
    @{ Name = "office-plan";               Fixture = "office";            Args = @("render", "examples\office-archetype.scarpa.json", "$ScratchDir\out.svg", "plan:l1:1200") },
    @{ Name = "office-takeoff";            Fixture = "office";            Args = @("schedule", "examples\office-archetype.scarpa.json", "$ScratchDir\out.txt", "takeoff") },
    @{ Name = "office-sheet-a101";         Fixture = "office";            Args = @("sheet", "examples\office-archetype.scarpa.json", "$ScratchDir\out.svg", "A101", "Mid-rise office archetype: general arrangement - ground plan, typical floor L1 plan, section y = 19 m and elevation -Y", "plan:ground:1200@250", "plan:l1:1200@250", "section:y:19000:-y@250", "elevation@250") }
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
    # Busy-poll (no Start-Sleep: the Windows timer granularity would add up to
    # ~16 ms to every short run); sample the working set as fast as possible.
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
    for ($i = 0; $i -lt ($Warmup + $Runs); $i++) {
        $r = Measure-One $w.Args
        $codes += $r.code
        if ($i -ge $Warmup) {
            $samples += $r.ms
            if ($r.peak -gt $peakMax) { $peakMax = $r.peak }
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
    Write-Host ("{0,-8} {1,-22} p50 {2,7:N1}  p95 {3,7:N1}  p99 {4,7:N1}  peak {5,5:N2} MB  runs {6}  bad-exits {7}" -f $Label, $w.Name, $row.p50_ms, $row.p95_ms, $row.p99_ms, $row.peak_ws_mb, $row.runs, $row.nonzero_exit)
}
$rows | Export-Csv -Path $OutCsv -NoTypeInformation -Encoding UTF8
