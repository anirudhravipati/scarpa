# Package a staged Windows x64 payload into:
#   - scarpa-<ver>-windows-x64.zip            (portable, flat binaries + examples/)
#   - Scarpa-<ver>-windows-x64-setup.exe      (NSIS per-user installer, when makensis is available)
#
# Optional Authenticode signing hook (environment only; unsigned dev builds otherwise):
#   SCARPA_WINDOWS_CERT_PFX_BASE64  base64 of a .pfx code-signing certificate
#   SCARPA_WINDOWS_CERT_PASSWORD    its password
#   SCARPA_WINDOWS_TIMESTAMP_URL    optional RFC 3161 timestamp URL
#                                  (default http://timestamp.digicert.com)
param(
    [Parameter(Mandatory = $true)][string]$Version,
    [Parameter(Mandatory = $true)][string]$PayloadDir,
    [Parameter(Mandatory = $true)][string]$DistDir
)
$ErrorActionPreference = 'Stop'

$PayloadDir = (Resolve-Path -LiteralPath $PayloadDir).Path.TrimEnd('\', '/')
$DistDir = (Resolve-Path -LiteralPath $DistDir).Path.TrimEnd('\', '/')
$ScriptDir = $PSScriptRoot

foreach ($required in @('scarpa-ui.exe', 'scarpa-loop.exe', 'examples\gallery.json')) {
    if (-not (Test-Path (Join-Path $PayloadDir $required))) {
        throw "payload is missing required file: $required"
    }
}

$certB64 = $env:SCARPA_WINDOWS_CERT_PFX_BASE64
$certPassword = $env:SCARPA_WINDOWS_CERT_PASSWORD
$timestampUrl = if ($env:SCARPA_WINDOWS_TIMESTAMP_URL) { $env:SCARPA_WINDOWS_TIMESTAMP_URL } else { 'http://timestamp.digicert.com' }
$pfxPath = $null

function Find-SignTool {
    $cmd = Get-Command signtool.exe -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    $kits = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
    if (Test-Path $kits) {
        $found = Get-ChildItem -Path $kits -Recurse -Filter signtool.exe -ErrorAction SilentlyContinue |
            Where-Object { $_.FullName -match '\\x64\\' } |
            Sort-Object FullName -Descending |
            Select-Object -First 1
        if ($found) { return $found.FullName }
    }
    return $null
}

function Invoke-AuthenticodeSign([string]$Path) {
    if (-not $pfxPath) { return }
    $signtool = Find-SignTool
    if (-not $signtool) {
        throw "SCARPA_WINDOWS_CERT_PFX_BASE64 is set but signtool.exe was not found (install the Windows SDK)"
    }
    & $signtool sign /fd SHA256 /f $pfxPath /p $certPassword /tr $timestampUrl /td SHA256 $Path
    if ($LASTEXITCODE -ne 0) { throw "signtool sign failed for $Path (exit $LASTEXITCODE)" }
}

if ($certB64) {
    if (-not $certPassword) { throw 'SCARPA_WINDOWS_CERT_PASSWORD must be set with SCARPA_WINDOWS_CERT_PFX_BASE64' }
    $tempRoot = if ($env:RUNNER_TEMP) { $env:RUNNER_TEMP } else { [System.IO.Path]::GetTempPath() }
    $pfxPath = Join-Path $tempRoot ("scarpa-sign-" + [Guid]::NewGuid().ToString('N') + '.pfx')
    [System.IO.File]::WriteAllBytes($pfxPath, [Convert]::FromBase64String($certB64))
    try {
        Get-ChildItem -LiteralPath $PayloadDir -File | ForEach-Object { Invoke-AuthenticodeSign $_.FullName }
    } catch {
        Remove-Item -LiteralPath $pfxPath -Force -ErrorAction SilentlyContinue
        throw
    }
} else {
    Write-Host 'windows signing: unsigned dev build (set SCARPA_WINDOWS_CERT_PFX_BASE64 + SCARPA_WINDOWS_CERT_PASSWORD to sign)'
}

# --- Portable zip: binaries flat at the archive root, examples/ beside them ---
$zipPath = Join-Path $DistDir "scarpa-$Version-windows-x64.zip"
if (Test-Path -LiteralPath $zipPath) { Remove-Item -LiteralPath $zipPath -Force }
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [System.IO.Compression.ZipFile]::Open($zipPath, [System.IO.Compression.ZipArchiveMode]::Create)
try {
    $files = Get-ChildItem -LiteralPath $PayloadDir -Recurse -File | Sort-Object FullName
    foreach ($file in $files) {
        $relative = $file.FullName.Substring($PayloadDir.Length).TrimStart('\', '/').Replace('\', '/')
        [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
            $zip, $file.FullName, $relative, [System.IO.Compression.CompressionLevel]::Optimal) | Out-Null
    }
} finally {
    $zip.Dispose()
}
# Verify the portable zip is a flat update payload (binaries + examples/ at root, no bin/ prefix).
$zipCheck = [System.IO.Compression.ZipFile]::OpenRead($zipPath)
try {
    $entryNames = @($zipCheck.Entries | ForEach-Object { $_.FullName })
    foreach ($required in @('scarpa-ui.exe', 'scarpa-loop.exe', 'examples/gallery.json')) {
        if ($entryNames -notcontains $required) {
            throw "zip layout check failed: missing '$required' at the archive root"
        }
    }
    if ($entryNames | Where-Object { $_ -like 'bin/*' -or $_ -like 'bin\*' }) {
        throw 'zip layout check failed: zip must stay a flat update payload without a bin/ prefix'
    }
} finally {
    $zipCheck.Dispose()
}
Write-Host "wrote $zipPath"

# --- NSIS per-user installer (Start Menu shortcut, optional .scarpa association) ---
$setupPath = Join-Path $DistDir "Scarpa-$Version-windows-x64-setup.exe"
$makensis = Get-Command makensis.exe -ErrorAction SilentlyContinue
if (-not $makensis) { $makensis = Get-Command makensis -ErrorAction SilentlyContinue }
if ($makensis) {
    $nsi = Join-Path $ScriptDir 'installer.nsi'
    if (Test-Path -LiteralPath $setupPath) { Remove-Item -LiteralPath $setupPath -Force }
    & $makensis.Source "/DVERSION=$Version" "/DPAYLOAD=$PayloadDir" "/DOUTFILE=$setupPath" $nsi
    if ($LASTEXITCODE -ne 0) { throw "makensis failed (exit $LASTEXITCODE)" }
    if (-not (Test-Path -LiteralPath $setupPath)) { throw "makensis did not produce $setupPath" }
    if ($pfxPath) { Invoke-AuthenticodeSign $setupPath }
    Write-Host "wrote $setupPath"
} elseif ($env:SCARPA_REQUIRE_NSIS -eq '1') {
    throw 'makensis is required (SCARPA_REQUIRE_NSIS=1) but was not found on PATH'
} else {
    Write-Host 'makensis not found: skipped NSIS installer (portable zip built)'
}

if ($pfxPath) {
    Remove-Item -LiteralPath $pfxPath -Force -ErrorAction SilentlyContinue
}
exit 0
