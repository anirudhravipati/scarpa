param(
    [Parameter(Mandatory=$true)][string[]]$LayoutJson,
    [switch]$Quiet
)
# Viewer-tester layout invariant check (qa/viewer-survey).
# Reads one or more scarpa.view.layout/1 documents and reports what a person
# would call a broken chrome layout:
#   1. a text run that lies outside the window (0..logical w, 0..logical h);
#   2. a text run of a chrome region (top.*, status.*, clip.*, legend.*,
#      tooltip.*) that lies outside the region it belongs to;
#   2b. two text runs that overprint each other (pairwise overlap > 0.5 px);
#   3. the tooltip region overlapping the top strip or the status bar;
#   4. the legend region overlapping the status bar;
#   5. two chrome regions overlapping each other (top-strip / status-bar /
#      legend / tooltip). The collapsed legend chip deliberately sits inside
#      the top strip and the clip-control region sits inside the status bar by
#      design (docs/phase10-viewer.md: "a clip-control region sits at the right
#      of the bar"), so those two containments are not findings; text drawn
#      over other text is caught by rule 2b.
# Exit 1 when any finding is present, 0 when clean. Prints one line per finding.
$ErrorActionPreference = 'Stop'
$total = 0
foreach ($path in $LayoutJson) {
    if (-not (Test-Path -LiteralPath $path)) { Write-Host "MISSING $path"; continue }
    $l = Get-Content -LiteralPath $path -Raw | ConvertFrom-Json
    $w = [double]$l.viewport.logical[0]; $h = [double]$l.viewport.logical[1]
    $regions = @{}
    foreach ($r in $l.regions) { $regions[$r.id] = $r.rect_px }
    $findings = New-Object System.Collections.ArrayList
    function RectOf($id) { if ($regions.ContainsKey($id)) { return $regions[$id] } else { return $null } }
    function Overlap($a, $b) {
        $x = [Math]::Min($a[0] + $a[2], $b[0] + $b[2]) - [Math]::Max($a[0], $b[0])
        $y = [Math]::Min($a[1] + $a[3], $b[1] + $b[3]) - [Math]::Max($a[1], $b[1])
        if ($x -gt 0.5 -and $y -gt 0.5) { return @($x, $y) } else { return $null }
    }
    function Contains($outer, $inner) {
        return ($inner[0] -ge $outer[0] - 0.5) -and ($inner[1] -ge $outer[1] - 0.5) -and (($inner[0] + $inner[2]) -le ($outer[0] + $outer[2]) + 0.5) -and (($inner[1] + $inner[3]) -le ($outer[1] + $outer[3]) + 0.5)
    }
    # 1. text outside the window
    foreach ($t in $l.texts) {
        $r = $t.rect_px
        if ($r[0] -lt -0.5 -or $r[1] -lt -0.5 -or ($r[0] + $r[2]) -gt ($w + 0.5) -or ($r[1] + $r[3]) -gt ($h + 0.5)) {
            [void]$findings.Add("text outside window: $($t.id) '$(($t.text -replace '\s+',' '))' rect=$($r -join ',') window=${w}x${h}")
        }
    }
    # 2. text outside its own region
    $map = @{ 'top.' = 'top-strip'; 'status.' = 'status-bar'; 'clip.' = 'status-bar'; 'legend.' = 'legend'; 'tooltip.' = 'tooltip' }
    foreach ($t in $l.texts) {
        $own = $null
        foreach ($k in $map.Keys) { if ($t.id.StartsWith($k)) { $own = $map[$k] } }
        if ($own -and $regions.ContainsKey($own)) {
            if (-not (Contains $regions[$own] $t.rect_px)) {
                [void]$findings.Add("text outside its region: $($t.id) '$(($t.text -replace '\s+',' '))' rect=$($t.rect_px -join ',') region $own=$($regions[$own] -join ',')")
            }
        }
    }
    # 2b. two text runs overprinting each other
    $texts = @($l.texts)
    for ($i = 0; $i -lt $texts.Count; $i++) {
        for ($j = $i + 1; $j -lt $texts.Count; $j++) {
            $ov = Overlap $texts[$i].rect_px $texts[$j].rect_px
            if ($ov) {
                [void]$findings.Add("text overlap: $($texts[$i].id) '$($texts[$i].text -replace '\s+',' ')' x $($texts[$j].id) '$($texts[$j].text -replace '\s+',' ')' by $([int]$ov[0])x$([int]$ov[1]) px")
            }
        }
    }
    # 3/4/5. region overlaps among chrome regions (containment by design excluded)
    $pairs = @(
        @('tooltip', 'top-strip'), @('tooltip', 'status-bar'),
        @('legend', 'status-bar'),
        @('tooltip', 'legend'),
        @('top-strip', 'status-bar')
    )
    foreach ($p in $pairs) {
        $a = RectOf $p[0]; $b = RectOf $p[1]
        if ($null -ne $a -and $null -ne $b) {
            $ov = Overlap $a $b
            if ($ov) { [void]$findings.Add("regions overlap: $($p[0]) $($a -join ',') x $($p[1]) $($b -join ',') by $($ov[0])x$($ov[1]) px") }
        }
    }
    if ($findings.Count -eq 0) {
        if (-not $Quiet) { Write-Host "CLEAN $path" }
    } else {
        Write-Host "FINDINGS $path ($($findings.Count))"
        foreach ($f in $findings) { Write-Host "  - $f" }
        $total += $findings.Count
    }
}
if ($total -gt 0) { exit 1 }
