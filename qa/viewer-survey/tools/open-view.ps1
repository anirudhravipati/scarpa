param(
    [Parameter(Mandatory=$true)][string]$Example,
    [Parameter(Mandatory=$true)][string]$View,
    [string]$OutRoot = 'build\qa\views',
    [string]$Exe = 'build\scarpa-phase10.exe',
    [string]$Size = '640x400',
    [int]$Frames = 2,
    [switch]$WithSweep
)
# Viewer-tester named-view open: opens an example in one named VIEW token
# (top, elevation:..., plan:<level>:<cut>, section:<axis>:<off>:<look>),
# ticks the opening frames (so home fit settles), takes an offscreen shot
# and copies the state + layout next to it.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)))
Set-Location $root
$exePath = Join-Path $root $Exe
$name = [IO.Path]::GetFileNameWithoutExtension($Example)
$vtag = ($View -replace '[:+]', '_')
$dir = Join-Path $OutRoot ($name + '-' + $vtag)
$out = Join-Path $dir 'out'
New-Item -ItemType Directory -Force $out | Out-Null
$scen = Join-Path $dir 'open.scenario.json'
@"
{
  "schema": "scarpa.view.scenario/1",
  "name": "$name-$vtag-open",
  "frame_ms": 16,
  "frame_budget": 32,
  "steps": [
    { "op": "tick", "frames": $Frames, "id": "v01-open", "observe": ["state", "layout"] },
    { "op": "shot", "id": "v01-home" }
  ]
}
"@ | Set-Content -Encoding utf8 $scen
Get-ChildItem $out -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
& $exePath view $Example $View --script $scen --out $out --size $Size --dpr 1 --adapter cpu 2>&1 | Out-Null
$rc = $LASTEXITCODE
$state = Join-Path $out 'state.json'
$line = "VIEW $name $View exit=$rc"
if (Test-Path $state) {
    $j = Get-Content $state -Raw | ConvertFrom-Json
    $line += " proj=$($j.projection) yaw=$($j.camera.yaw_deg) pitch=$($j.camera.pitch_deg) h=$($j.camera.ortho_height_m) dist=$($j.camera.distance_m) clip=$($j.clip)"
    $lay = Join-Path $out 'v01-open.layout.json'
    if (Test-Path $lay) {
        $l = Get-Content $lay -Raw | ConvertFrom-Json
        $vp = ($l.regions | Where-Object { $_.id -eq 'viewport' }).rect_px -join ','
        $line += " viewport=$vp"
        $clip = $l.texts | Where-Object { $_.id -like 'clip*' -or $_.id -like 'status.clip*' }
        if ($clip) { $line += " clipText=" + ($clip | ForEach-Object { $_.text }) -join ';' }
    }
} else {
    $err = Join-Path $out 'event-log.json'
    $line += " (no state.json)"
}
Write-Host $line
