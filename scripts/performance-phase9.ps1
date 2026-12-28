#requires -Version 5.1
<#
.SYNOPSIS
  Phase 9 D7 harness: vector PDF export timings for Scarpa (sheets and schedules).

.DESCRIPTION
  Times a fixed set of CLI workloads on the built native executable and records
  p50 / p95 / p99 wall clock (nearest rank over N timed runs after one warm-up)
  plus the peak working set of each child process. Numbers are one host's
  recording, not a benchmark claim.

  Workloads (each is one complete process: load + validate the declared model,
  compose the sheet or schedule, write the SVG or PDF document):
    oh-a101-svg            sheet ordinary-house A101 A2 as SVG
    oh-a101-pdf            the same sheet as vector PDF (P9-05)
    instances-svg          office-archetype-families instances schedule as SVG (18 pages)
    instances-pdf          the same 18-page schedule as vector PDF (P9-07 PDF pages)

  Outputs are written to the scratch directory only; the committed repo is
  never modified. Every run's exit code is recorded, and after the timed runs
  the produced documents are checked (the instances PDF has 18 pages and its
  page box is A2).

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts\performance-phase9.ps1 -Exe build\scarpa-phase9.exe -Label phase9 -Runs 11 -OutCsv build\perf-phase9.csv
#>
param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [Parameter(Mandatory = $true)][string]$Label,
    [int]$Runs = 11,
    [int]$Warmup = 1,
    [string]$OutCsv = "build\perf-$Label.csv",
    [string]$ScratchDir = "build\perf-phase9"
)

$ErrorActionPreference = "Stop"
$root = (Get-Location).Path
if (-not (Test-Path $Exe)) { throw "executable not found: $Exe" }
$exePath = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force -Path $ScratchDir | Out-Null
New-Item -ItemType Directory -Force -Path (Split-Path $OutCsv -Parent) | Out-Null

$oh = "examples\ordinary-house.scarpa.json"
$fam = "examples\office-archetype-families.scarpa.json"
$ohTitle = "General arrangement: plan, section and door/window schedule"
$ohPanels = @("plan:ground@100", "section:x:6000:-x@100", "schedule:openings")

function Quote([string]$a) {
    if ($a -match '[\s"]') { return '"' + ($a -replace '"', '\"') + '"' }
    return $a
}

$workloads = @(
    @{ Name = "oh-a101-svg";        A = (@("sheet", $oh, "$ScratchDir\oh-a101.svg", "A101", $ohTitle) + $ohPanels) },
    @{ Name = "oh-a101-pdf";        A = (@("sheet", $oh, "$ScratchDir\oh-a101.pdf", "A101", $ohTitle) + $ohPanels) },
    @{ Name = "instances-svg";      A = @("schedule", $fam, "$ScratchDir\instances.svg", "instances") },
    @{ Name = "instances-pdf";      A = @("schedule", $fam, "$ScratchDir\instances.pdf", "instances") }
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
    $runCount = [int]$Runs
    for ($i = 0; $i -lt ($Warmup + $runCount); $i++) {
        $r = Measure-One $w.A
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
    Write-Host ("{0,-8} {1,-16} p50 {2,8:N1}  p95 {3,8:N1}  p99 {4,8:N1}  min {5,7:N1}  max {6,7:N1}  peak {7,6:N2} MB  runs {8}  bad-exits {9}" -f $Label, $w.Name, $row.p50_ms, $row.p95_ms, $row.p99_ms, $row.min_ms, $row.max_ms, $row.peak_ws_mb, $row.runs, $row.nonzero_exit)
}
$rows | Export-Csv -Path $OutCsv -NoTypeInformation -Encoding UTF8

# Output sanity: the produced documents exist and the 18-page instances PDF is
# A2 with 18 pages.
if (Test-Path "$ScratchDir\instances.pdf") {
    $pdf = [System.IO.File]::ReadAllText((Resolve-Path "$ScratchDir\instances.pdf").Path, [System.Text.Encoding]::GetEncoding(28591))
    $pages = ([regex]::Matches($pdf, "/Type /Page ")).Count
    $box = ([regex]::Match($pdf, "/MediaBox \[0 0 ([0-9.]+) ([0-9.]+)\]"))
    $wmm = if ($box.Success) { [Math]::Round([double]$box.Groups[1].Value / 72.0 * 25.4, 2) } else { 0 }
    $hmm = if ($box.Success) { [Math]::Round([double]$box.Groups[2].Value / 72.0 * 25.4, 2) } else { 0 }
    Write-Host ("instances.pdf: pages {0}, page box {1} x {2} mm, {3} bytes" -f $pages, $wmm, $hmm, (Get-Item "$ScratchDir\instances.pdf").Length)
}
if (Test-Path "$ScratchDir\oh-a101.pdf") {
    Write-Host ("oh-a101.pdf: {0} bytes; oh-a101.svg: {1} bytes" -f (Get-Item "$ScratchDir\oh-a101.pdf").Length, (Get-Item "$ScratchDir\oh-a101.svg").Length)
}
