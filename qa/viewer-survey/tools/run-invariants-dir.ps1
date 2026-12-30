param(
    [Parameter(Mandatory=$true)][string]$LayoutDir,
    [string]$Filter = '*.layout.json',
    [string]$Out
)
# Runs layout-invariants.ps1 over every layout in a directory and prints one
# line per file: "<name> CLEAN" or "<name> FINDINGS (n): ...".
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)))
Set-Location $root
$inv = Join-Path $root 'qa\viewer-survey\tools\layout-invariants.ps1'
$lines = @()
foreach ($f in (Get-ChildItem -LiteralPath $LayoutDir -Filter $Filter | Sort-Object Name)) {
    $r = & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $inv -LayoutJson $f.FullName 2>&1 | Out-String
    $r = ($r -replace [regex]::Escape($f.FullName), $f.Name).Trim()
    $lines += ("### " + $f.Name)
    $lines += $r
}
if ($Out) { $lines | Set-Content -Path $Out -Encoding utf8 }
$lines | ForEach-Object { Write-Host $_ }
