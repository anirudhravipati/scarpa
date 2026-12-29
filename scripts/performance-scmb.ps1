#requires -Version 5.1
<#
.SYNOPSIS
  SCMB v1 D7 measurement harness: per committed .scarpa fixture, JSON bytes,
  SCMB bytes, ratio, encode p50 ms, decode p50 ms and peak working set.

.DESCRIPTION
  Builds nothing. Runs build\scmb_bench.exe (built with
  `blood build scarpa.scmb_bench.main -o build\scmb_bench.exe`) once per
  fixture: each child decodes and re-encodes that model 21 times (one warm-up
  excluded) and prints the p50/min milliseconds; the parent records the child
  process's peak working set and process wall time. Every number is one host's
  recording, not a benchmark claim.

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts\performance-scmb.ps1 -Exe build\scmb_bench.exe -Label scmb -OutCsv build\perf-scmb.csv
#>
param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [string]$Label = "scmb",
    [int]$Runs = 21,
    [string]$OutCsv = "build\perf-scmb.csv",
    [string]$Markdown = ""
)

$ErrorActionPreference = "Stop"
$root = (Get-Location).Path
if (-not (Test-Path $Exe)) { throw "executable not found: $Exe" }
$exePath = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force -Path (Split-Path $OutCsv -Parent) | Out-Null

# scarpa binary | paired JSON model fixture
$fixtures = @(
    @{ Scarpa = "examples\office-archetype.scarpa";                             Json = "examples\office-archetype.scarpa.json" },
    @{ Scarpa = "examples\office-archetype-families.scarpa";                    Json = "examples\office-archetype-families.scarpa.json" },
    @{ Scarpa = "examples\office-archetype-families-materials.scarpa";          Json = "examples\office-archetype-families-materials.scarpa.json" },
    @{ Scarpa = "examples\office-archetype-families-materials-edited.scarpa";   Json = "examples\office-archetype-families-materials-edited.scarpa.json" },
    @{ Scarpa = "examples\school-archetype.scarpa";                             Json = "examples\school-archetype.scarpa.json" },
    @{ Scarpa = "examples\ordinary-house.scarpa";                               Json = "examples\ordinary-house.scarpa.json" },
    @{ Scarpa = "examples\hapco-house-26-4.scarpa";                             Json = "examples\hapco-house-26-4.scarpa.json" },
    @{ Scarpa = "examples\archdetail-detail.scarpa";                            Json = "examples\archdetail-detail.scarpa.json" },
    @{ Scarpa = "examples\archdetail-detail-edited.scarpa";                     Json = "examples\archdetail-detail-edited.scarpa.json" },
    @{ Scarpa = "examples\wave-field-roof.scarpa";                              Json = "examples\wave-field-roof.scarpa.json" },
    @{ Scarpa = "examples\insulated-wall.scarpa";                               Json = "examples\insulated-wall.scarpa.json" },
    @{ Scarpa = "examples\core-v2-fixtures\layered-wall.v2.scarpa";             Json = "examples\core-v2-fixtures\layered-wall.v2.json" },
    @{ Scarpa = "examples\core-v2-fixtures\highrise-topology.v2.scarpa";        Json = "examples\core-v2-fixtures\highrise-topology.v2.json" },
    @{ Scarpa = "examples\design-eval\dense-openings.scarpa";                   Json = "examples\design-eval\dense-openings.scarpa.json" },
    @{ Scarpa = "examples\design-eval\many-materials.scarpa";                   Json = "examples\design-eval\many-materials.scarpa.json" },
    @{ Scarpa = "examples\design-eval\thin-layers.scarpa";                      Json = "examples\design-eval\thin-layers.scarpa.json" },
    @{ Scarpa = "examples\design-eval\long-names.scarpa";                       Json = "examples\design-eval\long-names.scarpa.json" },
    @{ Scarpa = "examples\design-eval\missing-claims.scarpa";                   Json = "examples\design-eval\missing-claims.scarpa.json" },
    @{ Scarpa = "examples\design-eval\empty-building.scarpa";                   Json = "examples\design-eval\empty-building.scarpa.json" },
    @{ Scarpa = "examples\design-eval\long-names-empty.scarpa";                 Json = "examples\design-eval\long-names-empty.scarpa.json" }
)

function Measure-Bench([string[]]$Arguments) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $exePath
    $psi.Arguments = ($Arguments | ForEach-Object { if ($_ -match '[\s"]') { '"' + ($_ -replace '"', '\"') + '"' } else { $_ } }) -join " "
    $psi.WorkingDirectory = $root
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $p = [System.Diagnostics.Process]::Start($psi)
    $null = $p.Handle
    $outTask = $p.StandardOutput.ReadToEndAsync()
    $errTask = $p.StandardError.ReadToEndAsync()
    $peak = 0L
    while (-not $p.HasExited) {
        try { $ws = $p.WorkingSet64; if ($ws -gt $peak) { $peak = $ws } } catch { }
    }
    $sw.Stop()
    try { if ($p.PeakWorkingSet64 -gt $peak) { $peak = $p.PeakWorkingSet64 } } catch { }
    $stdout = $outTask.Result
    $stderr = $errTask.Result
    return @{ Code = $p.ExitCode; WallMs = $sw.Elapsed.TotalMilliseconds; PeakMb = $peak / 1MB; Stdout = $stdout; Stderr = $stderr }
}

# One untimed pass first so the file cache is warm.
$warm = Measure-Bench @($fixtures[0].Scarpa)
if ($warm.Code -ne 0) { throw "bench warm-up failed: $($warm.Stderr)" }

$rows = @()
foreach ($f in $fixtures) {
    $jsonBytes = (Get-Item (Join-Path $root $f.Json)).Length
    $recorded = @()
    for ($r = 0; $r -lt $Runs; $r++) {
        $m = Measure-Bench @($f.Scarpa)
        if ($m.Code -ne 0) { throw "bench failed for $($f.Scarpa): $($m.Stderr)" }
        $line = ($m.Stdout -split "`n")[0].Trim()
        if ($line -notmatch '^(\S+) bytes=(\d+) decode_p50_ms=([\d.]+) encode_p50_ms=([\d.]+) decode_min_ms=([\d.]+) encode_min_ms=([\d.]+)$') {
            throw "unexpected bench output for $($f.Scarpa): $line"
        }
        $recorded += @{
            Bytes = [int64]$Matches[2]
            DecodeP50 = [double]$Matches[3]
            EncodeP50 = [double]$Matches[4]
            WallMs = $m.WallMs
            PeakMb = $m.PeakMb
        }
    }
    $dec = ($recorded | ForEach-Object { $_.DecodeP50 } | Sort-Object)
    $enc = ($recorded | ForEach-Object { $_.EncodeP50 } | Sort-Object)
    $peak = ($recorded | ForEach-Object { $_.PeakMb } | Measure-Object -Maximum).Maximum
    $wall = ($recorded | ForEach-Object { $_.WallMs } | Sort-Object)
    $rows += [pscustomobject]@{
        Fixture = ($f.Scarpa -replace '\\', '/')
        JsonBytes = $jsonBytes
        ScmbBytes = $recorded[0].Bytes
        Ratio = [math]::Round($jsonBytes / $recorded[0].Bytes, 2)
        EncodeP50Ms = [math]::Round($enc[[int]($Runs / 2)], 3)
        DecodeP50Ms = [math]::Round($dec[[int]($Runs / 2)], 3)
        WallP50Ms = [math]::Round($wall[[int]($Runs / 2)], 1)
        PeakWsMb = [math]::Round($peak, 1)
        Runs = $Runs
    }
}

$rows | Export-Csv -NoTypeInformation -Encoding UTF8 -Path $OutCsv
Write-Output "label=$Label exe=$exePath runs=$Runs csv=$OutCsv"
$rows | Format-Table -AutoSize | Out-String -Width 200 | Write-Output
if ($Markdown -ne "") {
    $md = @()
    $md += "| Fixture | JSON bytes | SCMB bytes | Ratio | encode p50 ms | decode p50 ms | process wall p50 ms | peak WS MB |"
    $md += "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"
    foreach ($row in $rows) {
        $md += "| ``$($row.Fixture)`` | $($row.JsonBytes) | $($row.ScmbBytes) | $($row.Ratio)x | $($row.EncodeP50Ms) | $($row.DecodeP50Ms) | $($row.WallP50Ms) | $($row.PeakWsMb) |"
    }
    Set-Content -Encoding UTF8 -Path $Markdown -Value ($md -join "`n")
    Write-Output "markdown=$Markdown"
}
