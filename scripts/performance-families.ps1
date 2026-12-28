#requires -Version 5.1
<#
.SYNOPSIS
  Phase 6 D7 evidence harness: families edit -> recompute -> render timings and
  the 1k / 10k / 100k instance scale sweep for Scarpa.

.DESCRIPTION
  Times a fixed set of CLI workloads on the built native executable and records
  p50 / p95 / p99 wall clock (nearest rank over N timed runs after one warm-up)
  plus the peak working set of each child process. Numbers are one host's
  recording, not a benchmark claim.

  Scale models are generated from examples\office-archetype-families.scarpa.json
  by appending `meet-partition` wall instances (same type, level and frame
  shape, on a 6 m grid outside the building) and raising only the declared
  resource budget in the generated copy; the committed fixture is never
  modified. Every run's exit code is recorded.

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts\performance-families.ps1 -Exe build\scarpa-phase6.exe -Label phase6 -Runs 21 -OutCsv build\perf-phase6.csv
#>
param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [Parameter(Mandatory = $true)][string]$Label,
    [int]$Runs = 21,
    [int]$Warmup = 1,
    [int]$ScaleRuns = 11,
    [int]$ScaleWarmup = 1,
    [int[]]$Scales = @(1000, 10000, 100000),
    [string]$OutCsv = "build\perf-$Label.csv",
    [string]$ScratchDir = "build\perf-families",
    [switch]$SkipScaleRender
)

$ErrorActionPreference = "Stop"
$root = (Get-Location).Path
if (-not (Test-Path $Exe)) { throw "executable not found: $Exe" }
$exePath = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force -Path $ScratchDir | Out-Null
New-Item -ItemType Directory -Force -Path (Split-Path $OutCsv -Parent) | Out-Null

$familiesJson = "examples\office-archetype-families.scarpa.json"
$officeJson = "examples\office-archetype.scarpa.json"
$officeA101PanelArgs = @("A101", "Mid-rise office archetype: general arrangement - ground plan, typical floor L1 plan, section y = 19 m and elevation -Y", "plan:ground:1200@250", "plan:l1:1200@250", "section:y:19000:-y@250", "elevation@250")

function Quote([string]$a) {
    if ($a -match '[\s"]') { return '"' + ($a -replace '"', '\"') + '"' }
    return $a
}

# ------------------------------------------------------------ scale models ----
function New-ScaleModel([int]$Instances) {
    $path = Join-Path $ScratchDir "scale-$Instances.json"
    if (Test-Path $path) { return $path }
    $base = [System.IO.File]::ReadAllText((Resolve-Path $familiesJson).Path)
    $suffix = "`n  ]`n}"
    if (-not $base.EndsWith($suffix)) { throw "unexpected families fixture suffix" }
    $baseCount = ([regex]::Matches($base, '"type_id":')).Count
    $extra = $Instances - $baseCount
    if ($extra -lt 0) { throw "scale $Instances is smaller than the base fixture ($baseCount instances)" }
    $prefix = $base.Substring(0, $base.Length - $suffix.Length)
    $prefix = $prefix.Replace('"max_entities": 16384', '"max_entities": 1000000')
    $prefix = $prefix.Replace('"max_component_records": 131072', '"max_component_records": 20000000')
    # Streamed in ~1 MB chunks so the 100k model is never held as one giant
    # string (a single StringBuilder append of the whole tail was the
    # OutOfMemoryException source when several probes ran concurrently).
    $nl = "`n"
    $enc = [System.Text.UTF8Encoding]::new($false)
    $writer = New-Object System.IO.StreamWriter($path, $false, $enc)
    try {
        $writer.Write($prefix)
        $chunk = New-Object System.Text.StringBuilder
        for ($i = 0; $i -lt $extra; $i++) {
            $x = ($i % 100) * 6000000
            $y = 100000000 + [Math]::Floor($i / 100) * 6000000
            $id = "scale-part-{0:D6}" -f ($i + 1)
            [void]$chunk.Append(",$nl    {`"id`":`"$id`",`"type_id`":`"meet-partition`",`"level_id`":`"ground`",`"frame`":{`"origin_um`":{`"x_um`":$x,`"y_um`":$y,`"z_um`":0},`"yaw_millidegrees`":0}}")
            if ($chunk.Length -ge 1048576) {
                $writer.Write($chunk.ToString())
                [void]$chunk.Clear()
            }
        }
        if ($chunk.Length -gt 0) { $writer.Write($chunk.ToString()) }
        $writer.Write($suffix)
    } finally {
        $writer.Dispose()
    }
    return $path
}

# name | fixture | argument list, or Chain = list of argument lists (timed as one sample)
$workloads = @(
    @{ Name = "families-report";        Fixture = "families"; Runs = $Runs; A = @($familiesJson) },
    @{ Name = "families-elevation";     Fixture = "families"; Runs = $Runs; A = @("render", $familiesJson, "$ScratchDir\out.svg", "elevation") },
    @{ Name = "families-plan-l1";       Fixture = "families"; Runs = $Runs; A = @("render", $familiesJson, "$ScratchDir\out.svg", "plan:l1:1200") },
    @{ Name = "families-takeoff";       Fixture = "families"; Runs = $Runs; A = @("schedule", $familiesJson, "$ScratchDir\out.txt", "takeoff") },
    @{ Name = "families-types";         Fixture = "families"; Runs = $Runs; A = @("schedule", $familiesJson, "$ScratchDir\out.txt", "types") },
    @{ Name = "families-instances";     Fixture = "families"; Runs = $Runs; A = @("schedule", $familiesJson, "$ScratchDir\out.txt", "instances") },
    @{ Name = "families-sheet-a101";    Fixture = "families"; Runs = $Runs; A = @("sheet", $familiesJson, "$ScratchDir\out.svg") + $officeA101PanelArgs },
    @{ Name = "families-edit-recompute"; Fixture = "families"; Runs = $Runs; A = @("edit-type", $familiesJson, "meeting-room", "width", "6500000", "$ScratchDir\edited-room.json") },
    @{ Name = "families-edit-render";   Fixture = "families"; Runs = $Runs; Chain = @(
            @("edit-type", $familiesJson, "meeting-room", "width", "6500000", "$ScratchDir\edited-room.json"),
            @("render", "$ScratchDir\edited-room.json", "$ScratchDir\edited-room.svg", "plan:ground:1200")) },
    @{ Name = "office-report";          Fixture = "office"; Runs = $Runs; A = @($officeJson) },
    @{ Name = "office-elevation";       Fixture = "office"; Runs = $Runs; A = @("render", $officeJson, "$ScratchDir\out.svg", "elevation") },
    @{ Name = "office-plan-l1";         Fixture = "office"; Runs = $Runs; A = @("render", $officeJson, "$ScratchDir\out.svg", "plan:l1:1200") },
    @{ Name = "office-takeoff";         Fixture = "office"; Runs = $Runs; A = @("schedule", $officeJson, "$ScratchDir\out.txt", "takeoff") },
    @{ Name = "office-sheet-a101";      Fixture = "office"; Runs = $Runs; A = @("sheet", $officeJson, "$ScratchDir\out.svg") + $officeA101PanelArgs }
)

foreach ($n in $Scales) {
    $scaleJson = New-ScaleModel $n
    $workloads += @{ Name = "scale-${n}-types";   Fixture = "scale-$n"; Runs = $ScaleRuns; A = @("schedule", $scaleJson, "$ScratchDir\scale-$n-types.txt", "types") }
    $workloads += @{ Name = "scale-${n}-edit";    Fixture = "scale-$n"; Runs = $ScaleRuns; A = @("edit-type", $scaleJson, "meet-partition", "length", "4800000", "$ScratchDir\scale-$n-edited.json") }
    if (-not $SkipScaleRender -and $n -le 1000) {
        $workloads += @{ Name = "scale-${n}-render"; Fixture = "scale-$n"; Runs = $ScaleRuns; A = @("render", $scaleJson, "$ScratchDir\scale-$n.svg", "elevation") }
    }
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
    Write-Host ("{0,-8} {1,-24} p50 {2,8:N1}  p95 {3,8:N1}  p99 {4,8:N1}  peak {5,6:N2} MB  runs {6}  bad-exits {7}" -f $Label, $w.Name, $row.p50_ms, $row.p95_ms, $row.p99_ms, $row.peak_ws_mb, $row.runs, $row.nonzero_exit)
}
$rows | Export-Csv -Path $OutCsv -NoTypeInformation -Encoding UTF8
