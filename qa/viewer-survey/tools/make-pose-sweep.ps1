param(
    [Parameter(Mandatory=$true)][string]$Example,      # path to a .scarpa model
    [string]$View = 'axonometric',
    [string]$OutRoot = 'build\qa\sweep',
    [string]$Exe = 'build\scarpa-phase10.exe',
    [string]$Size = '640x400',
    [switch]$NoRun,
    [switch]$Quick
)
# Viewer-tester pose sweep generator.
# Reads the opening (home) pose from a two-frame run, then writes one injected
# state per pose in the grid (yaw ring, pitch stops, ortho zoom in/out,
# perspective zoom in/out, inside-the-building) and runs the scenario, writing
# one offscreen PNG per pose.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)))
Set-Location $root

$exePath = Join-Path $root $Exe
$name = [IO.Path]::GetFileNameWithoutExtension($Example)
$dir = Join-Path $OutRoot ($name + '-' + ($View -replace '[:+]', '_'))
$states = Join-Path $dir 'states'
$out = Join-Path $dir 'out'
New-Item -ItemType Directory -Force $states, $out | Out-Null

function Run-View([string]$scriptPath, [string]$outDir) {
    & $exePath view $Example $View --script $scriptPath --out $outDir --size $Size --dpr 1 --adapter cpu 2>&1 | Out-Null
    return $LASTEXITCODE
}

# --- pass 1: home pose -------------------------------------------------------
$probe = Join-Path $dir 'probe.scenario.json'
@'
{
  "schema": "scarpa.view.scenario/1",
  "name": "pose-probe",
  "frame_ms": 16,
  "frame_budget": 16,
  "steps": [
    { "op": "tick", "frames": 2, "id": "p01-open", "observe": ["state", "layout"] }
  ]
}
'@ | Set-Content -Encoding utf8 $probe
$po = Join-Path $dir 'probe-out'
New-Item -ItemType Directory -Force $po | Out-Null
$rc = Run-View $probe $po
if ($rc -ne 0) { Write-Host "PROBE_FAIL exit=$rc for $Example view=$View"; exit 1 }
$homeState = Get-Content (Join-Path $po 'state.json') -Raw | ConvertFrom-Json
$tx = [double]$homeState.camera.target_m[0]; $ty = [double]$homeState.camera.target_m[1]; $tz = [double]$homeState.camera.target_m[2]
$hyaw = [double]$homeState.camera.yaw_deg; $hpitch = [double]$homeState.camera.pitch_deg
$hdist = [double]$homeState.camera.distance_m; $hh = [double]$homeState.camera.ortho_height_m
Write-Host ("HOME {0} {1}: target=({2},{3},{4}) yaw={5} pitch={6} dist={7} ortho_h={8}" -f $name, $View, $tx, $ty, $tz, $hyaw, $hpitch, $hdist, $hh)

# --- pose list ---------------------------------------------------------------
# each pose: @{ id; proj; yaw; pitch; dist; ortho; target }
$poses = New-Object System.Collections.ArrayList
function Add-Pose($id, $proj, $yaw, $pitch, $hh2, $target) {
    # for perspective the distance is taken so the pixel scale at the target
    # matches the ortho height hh2: d = hh / (2 tan(fov/2)), fov 45
    $fov = 45.0
    $d = if ($proj -eq 'perspective') { $hh2 / (2.0 * [Math]::Tan($fov * [Math]::PI / 360.0)) } else { [Math]::Max(1.0, 4.0 * $hh2) }
    if ($proj -eq 'perspective' -and $hh2 -gt 5000) { $d = $hh2 }   # keep distance sane for extreme zoom-out
    [void]$poses.Add([pscustomobject]@{ id = $id; proj = $proj; yaw = $yaw; pitch = $pitch; height = $hh2; dist = $d; target = $target })
}
$centre = @($tx, $ty, $tz)

if ($Quick) {
    $ring = @(0, 90, 180, 270)
    $pitches = @(-60, 0, 60)
    $zooms = @(0.25, 4.0)
} else {
    $ring = @(0, 45, 90, 135, 180, 225, 270, 315)
    $pitches = @(-89, -60, -25, 0, 25, 60, 89)
    $zooms = @(0.5, 0.125, 0.02, 0.005, 0.001)
}

# yaw ring at the home pitch and home height
foreach ($y in $ring) { Add-Pose ("ring-yaw{0}" -f $y) 'ortho' $y $hpitch $hh $centre }
# pitch sweep at the home yaw
foreach ($p in $pitches) { Add-Pose ("pitch-{0}" -f $p) 'ortho' $hyaw $p $hh $centre }
# ortho zoom in / out from the home pose
foreach ($z in $zooms) { Add-Pose ("ortho-in-x{0}" -f $z) 'ortho' $hyaw $hpitch ($hh * $z) $centre }
foreach ($z in @(2.0, 8.0, 32.0, 128.0)) { Add-Pose ("ortho-out-x{0}" -f $z) 'ortho' $hyaw $hpitch ($hh * $z) $centre }
# perspective: home-like pose, zoom in/out
foreach ($z in @(1.0, 0.25, 0.03125, 0.002, 0.0001)) { Add-Pose ("persp-in-x{0}" -f $z) 'perspective' $hyaw $hpitch ($hh * $z) $centre }
foreach ($z in @(4.0, 16.0)) { Add-Pose ("persp-out-x{0}" -f $z) 'perspective' $hyaw $hpitch ($hh * $z) $centre }
# looking from below at the home zoom, and from straight under
Add-Pose 'persp-pitch-minus60' 'perspective' $hyaw -60 $hh $centre
Add-Pose 'persp-pitch89' 'perspective' $hyaw 89 $hh $centre

# --- write states + scenario -------------------------------------------------
$steps = New-Object System.Collections.ArrayList
[void]$steps.Add('    { "op": "tick", "frames": 2, "id": "p01-open" }')
[void]$steps.Add('    { "op": "shot", "id": "p01-home" }')
$n = 2
foreach ($p in $poses) {
    $n++
    $sid = "pose{0:00}-{1}" -f $n, $p.id
    $sf = Join-Path $states ($sid + '.json')
    $cam = '{0}' -f ('"target_m": [{0}, {1}, {2}], "yaw_deg": {3}, "pitch_deg": {4}, "distance_m": {5}' -f $p.target[0], $p.target[1], $p.target[2], $p.yaw, $p.pitch, $p.dist)
    if ($p.proj -eq 'ortho') { $cam += ',"ortho_height_m": ' + $p.height } else { $cam += ',"fov_deg": 45.0' }
    $st = '{
  "id": "pose",
  "view": "' + $View + '",
  "projection": "' + $p.proj + '",
  "camera": { ' + $cam + ' },
  "clip": null,
  "hover": null,
  "selected": [],
  "legend": "collapsed",
  "phase": "ready",
  "loading_progress": 0,
  "error_message": "",
  "motion": null,
  "ui_scale": 1.0
}'
    Set-Content -Encoding utf8 -Path $sf -Value $st
    $rel = ($sf -replace '\\','/')
    [void]$steps.Add(('    {{ "op": "state", "inject": "{0}", "id": "{1}-inject" }}' -f $rel, $sid))
    [void]$steps.Add(('    {{ "op": "tick", "frames": 1, "id": "{0}" }}' -f $sid))
    [void]$steps.Add(('    {{ "op": "shot", "id": "{0}-shot" }}' -f $sid))
}
$scen = '{
  "schema": "scarpa.view.scenario/1",
  "name": "' + $name + '-pose-sweep",
  "description": "pose sweep generated by qa/viewer-survey/tools/make-pose-sweep.ps1",
  "frame_ms": 16,
  "frame_budget": ' + (($poses.Count * 2) + 20) + ',
  "steps": [
' + ($steps -join ",`n") + '
  ]
}'
$scenPath = Join-Path $dir 'poses.scenario.json'
Set-Content -Encoding utf8 -Path $scenPath -Value $scen

if ($NoRun) { Write-Host "wrote $scenPath ($($poses.Count) poses)"; exit 0 }
Get-ChildItem $out -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
$t0 = Get-Date
$rc = Run-View $scenPath $out
$dt = [int]((Get-Date) - $t0).TotalSeconds
$pngs = @(Get-ChildItem $out -Filter '*.png' -ErrorAction SilentlyContinue).Count
Write-Host ("RUN {0} view={1}: exit={2} pngs={3} secs={4}" -f $name, $View, $rc, $pngs, $dt)
if ($rc -ne 0) {
    if (Test-Path (Join-Path $out 'event-log.json')) {
        $log = Get-Content (Join-Path $out 'event-log.json') -Raw
        Write-Host $log.Substring([Math]::Max(0, $log.Length - 700))
    }
}
