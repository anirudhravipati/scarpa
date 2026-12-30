param(
    [Parameter(Mandatory=$true)][string]$Example,
    [string]$View = 'axonometric',
    [string]$OutRoot = 'build\qa\session',
    [string]$Exe = 'build\scarpa-phase10.exe',
    [string]$Size = '640x400',
    [switch]$NoRun
)
# Viewer-tester human session: one long, curious sequence of real interactions
# (hover, click, orbit a full turn, pitch to both stops, wheel to the stops,
# fit, reset, projection, legend, keyboard focus, resize, escape) with a shot
# at every interesting moment. Every step observes state+layout so the
# artefacts say what the handler did, not only what the picture shows.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)))
Set-Location $root

$exePath = Join-Path $root $Exe
$name = [IO.Path]::GetFileNameWithoutExtension($Example)
$dir = Join-Path $OutRoot ($name + '-' + ($View -replace '[:+]', '_'))
$out = Join-Path $dir 'out'
New-Item -ItemType Directory -Force $out | Out-Null

$W = [int]($Size.Split('x')[0]); $H = [int]($Size.Split('x')[1])
$cy = [double]$H / 2.0
$vcx = [double]$W / 2.0

$steps = New-Object System.Collections.ArrayList
function S([string]$json) { [void]$steps.Add($json) }
function Tick([int]$frames, [string]$id, [string]$obs = '') {
    $o = if ($obs) { ', "observe": [' + $obs + ']' } else { '' }
    S ('    { "op": "tick", "frames": ' + $frames + ', "id": "' + $id + '"' + $o + ' }')
}
function Shot([string]$id) { S ('    { "op": "shot", "id": "' + $id + '" }') }
function EMove([double]$x, [double]$y, [string]$id) { S ('    { "op": "event", "kind": "pointer_move", "x_px": ' + $x + ', "y_px": ' + $y + ', "id": "' + $id + '" }') }
function Down([double]$x, [double]$y, [string]$id) { S ('    { "op": "event", "kind": "pointer_down", "button": "left", "x_px": ' + $x + ', "y_px": ' + $y + ', "id": "' + $id + '" }') }
function Up([double]$x, [double]$y, [string]$id) { S ('    { "op": "event", "kind": "pointer_up", "button": "left", "x_px": ' + $x + ', "y_px": ' + $y + ', "id": "' + $id + '" }') }
function Key([string]$k, [string]$id) { S ('    { "op": "event", "kind": "key", "key": "' + $k + '", "pressed": true, "repeat": false, "id": "' + $id + '" }') }
function Wheel([double]$d, [double]$x, [double]$y, [string]$id) { S ('    { "op": "event", "kind": "wheel", "delta_y": ' + $d + ', "x_px": ' + $x + ', "y_px": ' + $y + ', "id": "' + $id + '" }') }
function Drag([double]$x0, [double]$y0, [double]$x1, [double]$y1, [string]$id) {
    Down $x0 $y0 ($id + '-down'); EMove $x1 $y1 ($id + '-EMove'); Up $x1 $y1 ($id + '-up')
}

# 1. open
Tick 2 'h01-open' '"state", "layout"'
Shot 'h01-home'
# 2. hover near the middle of the viewport, settle, shot with tooltip
EMove ($vcx - 40) ($cy - 10) 'h02-EMove'
Tick 2 'h02-hover-settled' '"state", "layout", "pick"'
Shot 'h02-hover'
# 3. click to select
Down ($vcx - 40) ($cy - 10) 'h03-down'; Up ($vcx - 40) ($cy - 10) 'h03-up'
Tick 2 'h03-selected' '"state", "layout"'
Shot 'h03-selected'
# 4. yaw all the way round: four 360 px drags = 90 deg each (0.25 deg/px)
$yb = $cy - 40
Drag 200 $yb 560 $yb 'h04-orbit-a'; Tick 1 'h04-orbit-a-state' '"state"'; Shot 'h04-orbit-a'
Drag 200 $yb 560 $yb 'h05-orbit-b'; Tick 1 'h05-orbit-b-state' '"state"'; Shot 'h05-orbit-b'
Drag 200 $yb 560 $yb 'h06-orbit-c'; Tick 1 'h06-orbit-c-state' '"state"'; Shot 'h06-orbit-c'
Drag 200 $yb 560 $yb 'h07-orbit-d'; Tick 1 'h07-orbit-d-state' '"state"'; Shot 'h07-orbit-d'
# 5. pitch to the top stop: drag down-to-up in steps of 300 px (75 deg)
Drag 300 ($cy + 120) 300 ($cy - 117) 'h08-pitch-top'
Tick 1 'h08-pitch-top-state' '"state"'; Shot 'h08-pitch-top'
# extra upward drag to be sure of the clamp
Drag 300 ($cy + 120) 300 ($cy - 117) 'h08b-pitch-top2'
Tick 1 'h08b-pitch-top2-state' '"state"'; Shot 'h08b-pitch-top2'
# 6. pitch to the bottom stop
Drag 300 ($cy - 117) 300 ($cy + 120) 'h09-pitch-down'
Drag 300 ($cy - 117) 300 ($cy + 120) 'h09b-pitch-down2'
Drag 300 ($cy - 117) 300 ($cy + 120) 'h09c-pitch-down3'
Tick 1 'h09-pitch-bottom-state' '"state"'; Shot 'h09-pitch-bottom'
# back to a readable pose
Drag 300 ($cy + 120) 300 ($cy - 117) 'h09d-pitch-mid'
Tick 1 'h09d-pitch-mid-state' '"state"'
# 7. wheel in at the viewport centre, to the stop
Wheel 3 $vcx $cy 'h10-wheel-in-a'; Tick 1 'h10-wheel-in-a-state' '"state"'; Shot 'h10-wheel-in-a'
Wheel 10 $vcx $cy 'h10b-wheel-in-b'; Tick 1 'h10b-wheel-in-b-state' '"state"'; Shot 'h10b-wheel-in-b'
Wheel 30 $vcx $cy 'h10c-wheel-in-c'; Tick 1 'h10c-wheel-in-c-state' '"state"'; Shot 'h10c-wheel-in-c'
Wheel 60 $vcx $cy 'h10d-wheel-in-d'; Tick 1 'h10d-wheel-in-d-state' '"state"'; Shot 'h10d-wheel-in-d'
Wheel 120 $vcx $cy 'h10e-wheel-in-e'; Tick 1 'h10e-wheel-in-e-state' '"state"'; Shot 'h10e-wheel-in-e'
# 8. wheel out far
Wheel -40 $vcx $cy 'h11-wheel-out-a'; Tick 1 'h11-wheel-out-a-state' '"state"'; Shot 'h11-wheel-out-a'
Wheel -120 $vcx $cy 'h11b-wheel-out-b'; Tick 1 'h11b-wheel-out-b-state' '"state"'; Shot 'h11b-wheel-out-b'
# 9. fit, reset
Key 'F' 'h12-f'; Tick 12 'h12-fitted' '"state"'; Shot 'h12-fitted'
Key 'R' 'h13-r'; Tick 12 'h13-reset' '"state"'; Shot 'h13-reset'
# 10. perspective and wheel in
Key 'P' 'h14-p'; Tick 1 'h14-persp' '"state"'; Shot 'h14-persp'
Wheel 3 $vcx $cy 'h15-persp-wheel-a'; Tick 1 'h15-persp-wheel-a-state' '"state"'; Shot 'h15-persp-wheel-a'
Wheel 10 $vcx $cy 'h15b-persp-wheel-b'; Tick 1 'h15b-persp-wheel-b-state' '"state"'; Shot 'h15b-persp-wheel-b'
Wheel 30 $vcx $cy 'h15c-persp-wheel-c'; Tick 1 'h15c-persp-wheel-c-state' '"state"'; Shot 'h15c-persp-wheel-c'
Wheel 60 $vcx $cy 'h15d-persp-wheel-d'; Tick 1 'h15d-persp-wheel-d-state' '"state"'; Shot 'h15d-persp-wheel-d'
# perspective wheel out far, then back to ortho
Wheel -60 $vcx $cy 'h15e-persp-wheel-out'; Tick 1 'h15e-persp-wheel-out-state' '"state"'; Shot 'h15e-persp-wheel-out'
Key 'P' 'h16-p2'; Tick 1 'h16-ortho-again' '"state"'
Key 'R' 'h16b-r'; Tick 12 'h16b-reset' '"state"'
# 11. legend collapse, keyboard focus, enter
Key 'L' 'h17-l'; Tick 1 'h17-legend-collapsed' '"state", "layout"'; Shot 'h17-legend-collapsed'
Key 'Tab' 'h18-tab'; Tick 1 'h18-focus' '"layout"'; Shot 'h18-focus'
Key 'Enter' 'h19-enter'; Tick 1 'h19-enter-toggled' '"state", "layout"'; Shot 'h19-enter-toggled'
Key 'Tab' 'h19b-tab-away'; Tick 1 'h19b-unfocused' '"layout"'
# 12. resize: tiny, tall, wide, back
S ('    { "op": "event", "kind": "resize", "width": 320, "height": 200, "dpr": 1, "id": "h20-resize-tiny" }')
Tick 1 'h20-tiny' '"state", "layout"'; Shot 'h20-tiny'
S ('    { "op": "event", "kind": "resize", "width": 400, "height": 900, "dpr": 1, "id": "h21-resize-tall" }')
Tick 1 'h21-tall' '"state", "layout"'; Shot 'h21-tall'
S ('    { "op": "event", "kind": "resize", "width": 1400, "height": 500, "dpr": 1, "id": "h22-resize-wide" }')
Tick 1 'h22-wide' '"state", "layout"'; Shot 'h22-wide'
S ('    { "op": "event", "kind": "resize", "width": 640, "height": 400, "dpr": 1, "id": "h23-resize-back" }')
Tick 1 'h23-back' '"state", "layout"'
# 13. hover near the legend edge (open legend) to see the tooltip shield
Key 'L' 'h24-l-open'; Tick 1 'h24-legend-open' '"state"'
EMove ($vcx + 130) ($cy - 40) 'h25-EMove-near-legend'
Tick 2 'h25-near-legend' '"state", "layout", "pick"'; Shot 'h25-near-legend'
# 14. Escape clears selection, Escape closes
Key 'Escape' 'h26-esc1'; Tick 1 'h26-esc1-state' '"state"'
Key 'Escape' 'h27-esc2'; Tick 1 'h27-closed' '"state"'

$scen = '{
  "schema": "scarpa.view.scenario/1",
  "name": "' + $name + '-human-session",
  "description": "human session generated by qa/viewer-survey/tools/make-session.ps1",
  "frame_ms": 16,
  "frame_budget": 400,
  "steps": [
' + ($steps -join ",`n") + '
  ]
}'
$scenPath = Join-Path $dir 'session.scenario.json'
Set-Content -Encoding utf8 -Path $scenPath -Value $scen
if ($NoRun) { Write-Host "wrote $scenPath"; exit 0 }
Get-ChildItem $out -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
$t0 = Get-Date
& $exePath view $Example $View --script $scenPath --out $out --size $Size --dpr 1 --adapter cpu 2>&1 | Out-Null
$rc = $LASTEXITCODE
$dt = [int]((Get-Date) - $t0).TotalSeconds
$pngs = @(Get-ChildItem $out -Filter '*.png' -ErrorAction SilentlyContinue).Count
Write-Host ("SESSION {0} view={1}: exit={2} pngs={3} secs={4}" -f $name, $View, $rc, $pngs, $dt)
if ($rc -ne 0 -and (Test-Path (Join-Path $out 'event-log.json'))) {
    $log = Get-Content (Join-Path $out 'event-log.json') -Raw
    Write-Host $log.Substring([Math]::Max(0, $log.Length - 900))
}

