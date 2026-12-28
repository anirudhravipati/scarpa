#requires -Version 5.1
<#
.SYNOPSIS
  Phase 9b D7 harness: timings for the 1:10 A3 detail sheet (SVG and vector PDF).

.DESCRIPTION
  Times a fixed set of CLI workloads on the built native executable and records
  p50 / p95 / p99 wall clock (nearest rank over N timed runs after one warm-up)
  plus the peak working set of each child process. Numbers are one host's
  recording, not a benchmark claim.

  Workloads (each is one complete process: load + validate the declared model,
  compose the 1:10 A3 sheet, write the SVG or PDF document):
    a501-svg   sheet archdetail-detail A501 as SVG (A3)
    a501-pdf   the same sheet as vector PDF (P9-05 / P9-07 single PDF page)

  Outputs are written to the scratch directory only; the committed repo is
  never modified. Every run's exit code is recorded, and after the timed runs
  the produced documents are checked (the PDF is one page with an A3 420 x
  297 mm page box; the SVG carries the 1:10 viewBox).

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts\performance-phase9b.ps1 -Exe build\scarpa-phase9b.exe -Label phase9b -Runs 11 -OutCsv build\perf-phase9b.csv
#>
param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [Parameter(Mandatory = $true)][string]$Label,
    [int]$Runs = 11,
    [int]$Warmup = 1,
    [string]$OutCsv = "build\perf-$Label.csv",
    [string]$ScratchDir = "build\perf-phase9b"
)

$ErrorActionPreference = "Stop"
$root = (Get-Location).Path
if (-not (Test-Path $Exe)) { throw "executable not found: $Exe" }
$exePath = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force -Path $ScratchDir | Out-Null
New-Item -ItemType Directory -Force -Path (Split-Path $OutCsv -Parent) | Out-Null

$detail = "examples\archdetail-detail.scarpa.json"
$title = "External wall, flat roof and ground slab junction with a window: detail section at 1:10 (authored nominal detail, not a survey)"
$panels = @("section:x:1200:-x@10", "page:A3", "rev:A")

function Quote([string]$a) {
    if ($a -match '[\s"]') { return '"' + ($a -replace '"', '\"') + '"' }
    return $a
}

$workloads = @(
    @{ Name = "a501-svg"; A = (@("sheet", $detail, "$ScratchDir\a501.svg", "A501", $title) + $panels) },
    @{ Name = "a501-pdf"; A = (@("sheet", $detail, "$ScratchDir\a501.pdf", "A501", $title) + $panels) }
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
    Write-Host ("{0,-8} {1,-10} p50 {2,8:N1}  p95 {3,8:N1}  p99 {4,8:N1}  min {5,7:N1}  max {6,7:N1}  peak {7,6:N2} MB  runs {8}  bad-exits {9}" -f $Label, $w.Name, $row.p50_ms, $row.p95_ms, $row.p99_ms, $row.min_ms, $row.max_ms, $row.peak_ws_mb, $row.runs, $row.nonzero_exit)
}
$rows | Export-Csv -Path $OutCsv -NoTypeInformation -Encoding UTF8

# Output sanity: the produced documents exist, the PDF is one page with an A3
# page box (420 x 297 mm) and the SVG carries the A3 1:10 viewBox.
if (Test-Path "$ScratchDir\a501.pdf") {
    $pdf = [System.IO.File]::ReadAllText((Resolve-Path "$ScratchDir\a501.pdf").Path, [System.Text.Encoding]::GetEncoding(28591))
    $pages = ([regex]::Matches($pdf, "/Type /Page ")).Count
    $box = ([regex]::Match($pdf, "/MediaBox \[0 0 ([0-9.]+) ([0-9.]+)\]"))
    $wmm = if ($box.Success) { [Math]::Round([double]$box.Groups[1].Value / 72.0 * 25.4, 2) } else { 0 }
    $hmm = if ($box.Success) { [Math]::Round([double]$box.Groups[2].Value / 72.0 * 25.4, 2) } else { 0 }
    Write-Host ("a501.pdf: pages {0}, page box {1} x {2} mm, {3} bytes" -f $pages, $wmm, $hmm, (Get-Item "$ScratchDir\a501.pdf").Length)
}
if (Test-Path "$ScratchDir\a501.svg") {
    $svg = [System.IO.File]::ReadAllText((Resolve-Path "$ScratchDir\a501.svg").Path)
    $vb = ([regex]::Match($svg, 'viewBox="([^"]+)"')).Groups[1].Value
    Write-Host ("a501.svg: viewBox {0}, {1} bytes" -f $vb, (Get-Item "$ScratchDir\a501.svg").Length)
}
