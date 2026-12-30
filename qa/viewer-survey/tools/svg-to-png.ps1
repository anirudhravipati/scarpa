param(
    [Parameter(Mandatory=$true)][string]$Svg,
    [Parameter(Mandatory=$true)][string]$Out,
    [int]$Width = 1400,
    [int]$Height = 1000
)
# Rasterise an SVG with headless Chrome so it can be looked at.
Add-Type -AssemblyName System.Drawing
$svgPath = [IO.Path]::GetFullPath($Svg)
$outPath = [IO.Path]::GetFullPath($Out)
$tmp = Join-Path ([IO.Path]::GetTempPath()) ("qa-svg-" + [Guid]::NewGuid().ToString('N') + '.html')
# wrap in an <img> at the top-left of a white page so the viewport is the image box
$uri = ([Uri]$svgPath).AbsoluteUri
$html = "<!DOCTYPE html><html><body style='margin:0;background:#fff'><img src='$uri' style='display:block;width:${Width}px;height:auto'></body></html>"
Set-Content -Path $tmp -Value $html -Encoding utf8
$chrome = 'C:\Program Files\Google\Chrome\Application\chrome.exe'
if (-not (Test-Path $chrome)) { $chrome = 'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe' }
$uriHtml = ([Uri]$tmp).AbsoluteUri
& $chrome --headless=new --disable-gpu --hide-scrollbars --window-size=$Width,$Height --screenshot="$outPath" "$uriHtml" 2>&1 | Out-Null
Start-Sleep -Milliseconds 500
Remove-Item $tmp -ErrorAction SilentlyContinue
if (Test-Path $outPath) { $i = [System.Drawing.Image]::FromFile($outPath); Write-Host "rasterised $Out ($($i.Width)x$($i.Height))"; $i.Dispose() } else { Write-Host "FAILED to rasterise $Svg" }
