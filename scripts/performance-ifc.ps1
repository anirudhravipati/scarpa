#requires -Version 5.1
<#
.SYNOPSIS
  Phase 8 D7 harness: read-only IFC import timings for Scarpa (FZK Haus and Duplex).

.DESCRIPTION
  Times the two real-file IFC import workloads (`import-fzk`, `import-duplex`)
  on the built native executable and records p50 / p95 / p99 wall clock
  (nearest rank over N timed runs after one warm-up) plus the peak working set
  of each child process. Numbers are one host's recording, not a benchmark
  claim.

  Inputs are the pinned corpus files in the external cache (default sibling
  directory `..\scarpa-corpus-cache\ifc` relative to this checkout, or
  `$env:SCARPA_IFC_CORPUS_DIR`, or `-CorpusDir`). Each input's SHA-256 is
  verified against the pinned value BEFORE any timed run; a missing file or a
  hash mismatch stops the harness with an explicit `asset unavailable`
  message. Corpus files are never copied into this repository. Every import
  writes its saved building and disposition report to the scratch directory;
  the committed repo is never modified. Every run's exit code is recorded.

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts\performance-ifc.ps1 -Exe build\scarpa-phase8.exe -Label phase8 -Runs 21 -OutCsv build\perf-phase8-ifc.csv
#>
param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [Parameter(Mandatory = $true)][string]$Label,
    [int]$Runs = 21,
    [int]$Warmup = 1,
    [string]$OutCsv = "build\perf-$Label.csv",
    [string]$ScratchDir = "build\perf-ifc",
    [string]$CorpusDir = ""
)

$ErrorActionPreference = "Stop"
$root = (Get-Location).Path
if (-not (Test-Path $Exe)) { throw "executable not found: $Exe" }
$exePath = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force -Path $ScratchDir | Out-Null
New-Item -ItemType Directory -Force -Path (Split-Path $OutCsv -Parent) | Out-Null

if (-not $CorpusDir) {
    if ($env:SCARPA_IFC_CORPUS_DIR) { $CorpusDir = $env:SCARPA_IFC_CORPUS_DIR }
    else { $CorpusDir = Join-Path (Split-Path $root -Parent) "scarpa-corpus-cache\ifc" }
}

$inputs = @(
    @{ Name = "import-fzk";    File = "fzk_house_arc.ifc"; Sha = "70cc8ff245fc0894201d96496c031005a5cbd7a96b22d8a1b87c5a883fb77994"; Json = "$ScratchDir\fzk.json";    Report = "$ScratchDir\fzk-report.txt" },
    @{ Name = "import-duplex"; File = "duplex_arc.ifc";    Sha = "707a032566dee8e969a44d95509be46d646440e2443624709f8d3ae2b45f4656"; Json = "$ScratchDir\duplex.json"; Report = "$ScratchDir\duplex-report.txt" }
)

foreach ($input in $inputs) {
    $path = Join-Path $CorpusDir $input.File
    if (-not (Test-Path $path)) { throw "asset unavailable: $path (IFC corpus cache absent; hash-checked input required)" }
    $actual = (Get-FileHash -Algorithm SHA256 -Path $path).Hash.ToLower()
    if ($actual -ne $input.Sha) { throw "asset unavailable: $path (SHA-256 mismatch: got $actual, expected $($input.Sha))" }
    $input.ShaVerified = $actual
}

function Quote([string]$a) {
    if ($a -match '[\s"]') { return '"' + ($a -replace '"', '\"') + '"' }
    return $a
}

$workloads = @()
foreach ($input in $inputs) {
    $ifcPath = Join-Path $CorpusDir $input.File
    $workloads += @{ Name = $input.Name; Fixture = $input.File; Runs = $Runs; A = @("import-ifc", $ifcPath, $input.Json, $input.Report) }
}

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
