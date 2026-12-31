param(
    [string]$Png = 'build\qa\pin6\big\b00-open.png',
    [int]$X0 = 876,
    [int]$X1 = 1000,
    [double]$Slope = -0.57735,
    [double]$YAtX0 = 494.0,
    [double]$BgLum = 133.0,
    [double]$InkLum = 37.0
)
# Per-column total ink of one edge line in a viewer capture (viewer tester, pin #7).
# Follows the line y = YAtX0 + Slope*(x - X0) and sums the ink weight of the rows
# in a +/-3 px vertical band: weight = clamp((BgLum - lum) / (BgLum - InkLum), 0, 1).
# For a 0.9 px pen at slope tan(30 deg) the analytic box-filter coverage
# (clamp(half_px + 0.5 - d, 0, 1)) predicts the SAME total ink in every column:
# 0.95 - d + 0.95 - (0.866 - d) = 1.034.
Add-Type -AssemblyName System.Drawing
$b = New-Object System.Drawing.Bitmap((Join-Path (Get-Location) $Png))
$rows = @()
for ($x = $X0; $x -le $X1; $x++) {
    $ly = $YAtX0 + $Slope * ($x - $X0)
    $ink = 0.0
    for ($y = [int][math]::Floor($ly) - 3; $y -le [int][math]::Ceiling($ly) + 3; $y++) {
        if ($y -lt 0 -or $y -ge $b.Height) { continue }
        $c = $b.GetPixel($x, $y)
        $lum = 0.3 * $c.R + 0.6 * $c.G + 0.1 * $c.B
        $w = ($BgLum - $lum) / ($BgLum - $InkLum)
        if ($w -gt 1.0) { $w = 1.0 }
        if ($w -gt 0.0) { $ink += $w }
    }
    $rows += [pscustomobject]@{ x = $x; ink = [math]::Round($ink, 2) }
}
$b.Dispose()
$full = @($rows | Where-Object { $_.ink -ge 0.9 }).Count
$part = @($rows | Where-Object { $_.ink -lt 0.9 }).Count
Write-Host ("{0}: {1} columns x={2}..{3}; full-ink columns (>=0.9) = {4}; weak columns (<0.9) = {5}" -f $Png, $rows.Count, $X0, $X1, $full, $part)
Write-Host ("ink per column: " + (($rows | ForEach-Object { $_.ink }) -join ' '))
