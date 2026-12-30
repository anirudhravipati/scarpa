param(
    [Parameter(Mandatory=$true)][string]$Dir,
    [string]$Pattern = '*.png',
    [Parameter(Mandatory=$true)][string]$Out,
    [int]$Cols = 4,
    [int]$ThumbW = 320,
    [switch]$NoLabels
)
# Builds a contact sheet from the PNGs in -Dir (sorted by name), one caption
# per thumbnail, so a whole camera sweep can be looked at in one picture.
Add-Type -AssemblyName System.Drawing
$files = @(Get-ChildItem -Path $Dir -Filter $Pattern | Sort-Object Name)
if ($files.Count -eq 0) { Write-Host "no files in $Dir"; exit 1 }
$first = [System.Drawing.Image]::FromFile($files[0].FullName)
$scale = $ThumbW / [double]$first.Width
$thumbH = [int][Math]::Round($first.Height * $scale)
$first.Dispose()
$capH = 18
$rows = [int][Math]::Ceiling($files.Count / [double]$Cols)
$W = $Cols * $ThumbW
$H = $rows * ($thumbH + $capH)
$bmp = New-Object System.Drawing.Bitmap $W, $H
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.Clear([System.Drawing.Color]::FromArgb(40,40,40))
$g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
$font = New-Object System.Drawing.Font 'Consolas', 9
$brush = [System.Drawing.Brushes]::White
for ($i = 0; $i -lt $files.Count; $i++) {
    $img = [System.Drawing.Image]::FromFile($files[$i].FullName)
    $x = ($i % $Cols) * $ThumbW
    $y = [Math]::Floor($i / $Cols) * ($thumbH + $capH)
    $g.DrawImage($img, $x, $y, $ThumbW, $thumbH)
    $img.Dispose()
    if (-not $NoLabels) {
        $label = $files[$i].BaseName
        if ($label.Length -gt 52) { $label = $label.Substring(0, 52) }
        $g.DrawString($label, $font, $brush, $x + 2, $y + $thumbH + 1)
    }
}
$g.Dispose()
$outDir = (Resolve-Path -LiteralPath (Split-Path -Parent $Out)).Path
$outPath = Join-Path $outDir ([IO.Path]::GetFileName($Out))
$bmp.Save($outPath, [System.Drawing.Imaging.ImageFormat]::Png)
$bmp.Dispose()
Write-Host "contact sheet: $outPath ($($files.Count) shots, ${Cols}x${rows})"
