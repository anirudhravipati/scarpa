param(
    [Parameter(Mandatory=$true)][string]$Png,
    [string]$Layout = '',
    [double]$Tol = 8.0,
    [switch]$Summary
)
# Viewer-tester pin #8 metric: share of the viewport pixels that are not the
# field colour (#F1EEE7). The viewport rect comes from the run's layout.json
# (regions[id=viewport].rect_px); without -Layout the whole image is used at
# dpr 1 640x400 with the known rect 0,56,640,296.
Add-Type -AssemblyName System.Drawing
$b = New-Object System.Drawing.Bitmap((Join-Path (Get-Location) $Png))
if ($Layout -ne '' -and (Test-Path -LiteralPath $Layout)) {
    $l = Get-Content -LiteralPath $Layout -Raw | ConvertFrom-Json
    $r = ($l.regions | Where-Object { $_.id -eq 'viewport' }).rect_px
    $x0 = [int]$r[0]; $y0 = [int]$r[1]; $w = [int]$r[2]; $h = [int]$r[3]
} else {
    $x0 = 0; $y0 = 56; $w = $b.Width; $h = $b.Height - 56 - 48
}
$total = 0; $nonfield = 0; $cols = @{}
for ($y = $y0; $y -lt [Math]::Min($y0 + $h, $b.Height); $y++) {
    for ($x = $x0; $x -lt [Math]::Min($x0 + $w, $b.Width); $x++) {
        $c = $b.GetPixel($x, $y)
        $total++
        $isField = ([Math]::Abs($c.R - 0xF1) -le $Tol) -and ([Math]::Abs($c.G - 0xEE) -le $Tol) -and ([Math]::Abs($c.B - 0xE7) -le $Tol)
        if (-not $isField) {
            $nonfield++
            $k = '{0:X2}{1:X2}{2:X2}' -f $c.R, $c.G, $c.B
            if ($cols.ContainsKey($k)) { $cols[$k]++ } else { $cols[$k] = 1 }
        }
    }
}
$b.Dispose()
$pct = if ($total -gt 0) { 100.0 * $nonfield / $total } else { 0.0 }
if ($Summary) {
    Write-Host ("{0}: viewport {1},{2} {3}x{4}  non-field {5}/{6} = {7:N2} %" -f $Png, $x0, $y0, $w, $h, $nonfield, $total, $pct)
} else {
    Write-Host ("{0}: viewport {1},{2} {3}x{4}  non-field {5}/{6} = {7:N2} %" -f $Png, $x0, $y0, $w, $h, $nonfield, $total, $pct)
    $top = $cols.GetEnumerator() | Sort-Object Value -Descending | Select-Object -First 6
    Write-Host ("  top non-field colours: " + (($top | ForEach-Object { "#$($_.Key) x$($_.Value)" }) -join ' '))
}
