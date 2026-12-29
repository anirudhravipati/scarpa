#requires -Version 5.1
<#
.SYNOPSIS
    Scarpa kernel spike — build OCCT 8.0.2 + Manifold, build the Blood probe, run it.

.DESCRIPTION
    Steps (each timed and printed):
      1. Download + extract the official OCCT 8.0.2 Windows/MSVC prebuilt
         (opencascade-release-no-pch.zip -> inner opencascade-8.0.2-vc14-64.zip)
         and the matching 3rdparty-vc14-64.zip (tbb12.dll, jemalloc.dll) into
         spikes/kernel/build/deps (gitignored), unless already extracted.
      2. cargo build --release on spikes/kernel/wrapper
         (compiles cpp/occt_shim.cpp against the OCCT headers, links the OCCT
         import libs, and builds the vendored Manifold 4.0.0 C++ via manifold3d-sys).
      3. Stage spikes/kernel/build/probe-run: the Blood probe sources
         (*.blood.txt renamed to *.blood), the wrapper DLL + import library and
         the OCCT/TBB/jemalloc DLLs the wrapper imports.
      4. blood build kernel_probe.main -o kernel_probe.exe, then run it.
         Exit code 0 = every check matched its closed-form oracle.

    Nothing in the repository outside spikes/kernel/build (gitignored) is written.
#>

[CmdletBinding()]
param(
    [string]$OcctVersion = '8.0.2',
    [switch]$SkipRun
)

$ErrorActionPreference = 'Stop'
$SpikeRoot = $PSScriptRoot
$WorkDir = Join-Path $SpikeRoot 'build'
$DepsDir = Join-Path $WorkDir 'deps'
$OcctRoot = Join-Path $WorkDir "occt/opencascade-$OcctVersion-vc14-64"
$ProbeRunDir = Join-Path $WorkDir 'probe-run'

$OcctTag = 'V' + $OcctVersion.Replace('.', '_')
$OcctZipUrl = "https://github.com/Open-Cascade-SAS/OCCT/releases/download/$OcctTag/opencascade-release-no-pch.zip"
$ThirdPartyZipUrl = "https://github.com/Open-Cascade-SAS/OCCT/releases/download/$OcctTag/3rdparty-vc14-64.zip"

# The exact OCCT toolkits scarpa_kernel_spike.dll needs at run time: the 8 it
# imports directly (TKernel TKMath TKGeomBase TKBRep TKTopAlgo TKPrim TKBO
# TKOffset, from wrapper/build.rs) plus their transitive closure in the
# prebuilt (TKG2d TKG3d TKGeomAlgo TKBool TKFillet TKShHealing).
$OcctRuntimeDlls = @(
    'TKernel', 'TKMath', 'TKG2d', 'TKG3d', 'TKGeomBase', 'TKBRep',
    'TKGeomAlgo', 'TKTopAlgo', 'TKPrim', 'TKBO', 'TKBool', 'TKOffset',
    'TKFillet', 'TKShHealing'
)

function Write-Step([string]$Text) {
    Write-Host "[scarpa-kernel] $Text" -ForegroundColor Cyan
}

function Expand-Zip([string]$Zip, [string]$Dest) {
    New-Item -ItemType Directory -Force -Path $Dest | Out-Null
    & tar.exe -xf $Zip -C $Dest
    if ($LASTEXITCODE -ne 0) { throw "tar.exe failed extracting $Zip" }
}

function Get-File([string]$Url, [string]$Path) {
    if (Test-Path $Path) { return }
    Write-Step "download $Url"
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    & curl.exe -sSL --fail --retry 3 -o $Path $Url
    if ($LASTEXITCODE -ne 0) { throw "curl failed for $Url" }
    $sw.Stop()
    $mb = [math]::Round((Get-Item $Path).Length / 1MB, 1)
    Write-Host ("[scarpa-kernel]   {0} MB in {1:N1} s" -f $mb, $sw.Elapsed.TotalSeconds)
}

# ---------------------------------------------------------------- 1. deps ---
New-Item -ItemType Directory -Force -Path $DepsDir | Out-Null
if (-not (Test-Path (Join-Path $OcctRoot 'inc/BRepPrimAPI_MakeBox.hxx'))) {
    $outerZip = Join-Path $DepsDir 'opencascade-release-no-pch.zip'
    Get-File $OcctZipUrl $outerZip
    $outer = Join-Path $DepsDir 'occt-outer'
    if (-not (Test-Path (Join-Path $outer 'opencascade-8.0.2-vc14-64.zip'))) {
        Write-Step "extract outer zip"
        $sw = [System.Diagnostics.Stopwatch]::StartNew()
        Expand-Zip $outerZip $outer
        $sw.Stop(); Write-Host ("[scarpa-kernel]   {0:N1} s" -f $sw.Elapsed.TotalSeconds)
    }
    Write-Step "extract inner opencascade-8.0.2-vc14-64.zip into build/occt"
    $innerZip = Join-Path $outer "opencascade-$OcctVersion-vc14-64.zip"
    if (-not (Test-Path $innerZip)) {
        # Fallback: the outer zip may nest differently; find it.
        $innerZip = (Get-ChildItem $outer -Recurse -Filter "opencascade-$OcctVersion-*.zip" | Select-Object -First 1).FullName
    }
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    Expand-Zip $innerZip (Join-Path $WorkDir 'occt')
    $sw.Stop(); Write-Host ("[scarpa-kernel]   {0:N1} s" -f $sw.Elapsed.TotalSeconds)
}

$ThirdPartyDir = Join-Path $DepsDir '3rdparty/3rdparty-vc14-64'
function Find-ThirdPartyDll([string]$Name) {
    if (-not (Test-Path $ThirdPartyDir)) { return $null }
    $hit = Get-ChildItem $ThirdPartyDir -Recurse -Filter $Name -ErrorAction SilentlyContinue |
        Where-Object { $_.FullName -notmatch '\\debug\\' } | Select-Object -First 1
    if ($hit) { return $hit.FullName } else { return $null }
}
$TbbDll = Find-ThirdPartyDll 'tbb12.dll'
$JemallocDll = Find-ThirdPartyDll 'jemalloc.dll'
if (-not $TbbDll -or -not $JemallocDll) {
    $tpZip = Join-Path $DepsDir '3rdparty-vc14-64.zip'
    Get-File $ThirdPartyZipUrl $tpZip
    Write-Step "extract 3rdparty zip"
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    Expand-Zip $tpZip (Join-Path $DepsDir '3rdparty')
    # The release asset is a zip that holds 3rdparty-vc14-64.zip; unpack that too.
    $tpInner = Join-Path $DepsDir '3rdparty/3rdparty-vc14-64.zip'
    if (Test-Path $tpInner) { Expand-Zip $tpInner (Join-Path $DepsDir '3rdparty') }
    $sw.Stop(); Write-Host ("[scarpa-kernel]   {0:N1} s" -f $sw.Elapsed.TotalSeconds)
    $TbbDll = Find-ThirdPartyDll 'tbb12.dll'
    $JemallocDll = Find-ThirdPartyDll 'jemalloc.dll'
}
if (-not $TbbDll -or -not $JemallocDll) { throw 'tbb12.dll / jemalloc.dll not found in 3rdparty-vc14-64.zip' }

# ------------------------------------------------------------- 2. wrapper ---
# manifold3d-sys runs `git clone` (Manifold v4.0.0 from GitHub) and cmake
# configure/build in its build script; cmake ships inside Visual Studio on
# this host but is not on the default PATH, so add it when needed.
$env:Path = "$env:USERPROFILE\.cargo\bin;" + $env:Path
if (-not (Get-Command cmake -ErrorAction SilentlyContinue)) {
    $cmake = Get-ChildItem 'C:\Program Files\Microsoft Visual Studio\*\*\Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin\cmake.exe', 'C:\Program Files (x86)\Microsoft Visual Studio\*\*\Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin\cmake.exe' -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not $cmake) { throw 'cmake not found on PATH or under Visual Studio (needed by manifold3d-sys)' }
    $env:Path = $cmake.DirectoryName + ';' + $env:Path
}
if (-not (Get-Command git -ErrorAction SilentlyContinue)) { throw 'git not found on PATH (needed by manifold3d-sys to clone Manifold v4.0.0)' }
Write-Step "cargo build --release (wrapper)"
$sw = [System.Diagnostics.Stopwatch]::StartNew()
Push-Location (Join-Path $SpikeRoot 'wrapper')
try {
    & cargo build --release
    if ($LASTEXITCODE -ne 0) { throw 'cargo build --release failed' }
} finally {
    Pop-Location
}
$sw.Stop()
$WrapperDll = Join-Path $SpikeRoot 'wrapper/target/release/scarpa_kernel_spike.dll'
$WrapperLib = Join-Path $SpikeRoot 'wrapper/target/release/scarpa_kernel_spike.dll.lib'
Write-Host ("[scarpa-kernel]   {0:N1} s; scarpa_kernel_spike.dll = {1:N0} bytes" -f $sw.Elapsed.TotalSeconds, (Get-Item $WrapperDll).Length)

# --------------------------------------------------------- 3. stage probe ---
Write-Step "stage probe-run"
New-Item -ItemType Directory -Force -Path $ProbeRunDir, (Join-Path $ProbeRunDir 'lib') | Out-Null
Copy-Item (Join-Path $SpikeRoot 'blood/kernel_probe.blood.txt') (Join-Path $ProbeRunDir 'kernel_probe.blood') -Force
Copy-Item (Join-Path $SpikeRoot 'blood/package.blood.txt') (Join-Path $ProbeRunDir 'package.blood') -Force
Copy-Item $WrapperLib (Join-Path $ProbeRunDir 'lib/scarpa_kernel_spike.lib') -Force
Copy-Item $WrapperDll $ProbeRunDir -Force
$OcctBin = Join-Path $OcctRoot 'win64/vc14/bin'
foreach ($tk in $OcctRuntimeDlls) {
    Copy-Item (Join-Path $OcctBin "$tk.dll") $ProbeRunDir -Force
}
Copy-Item $TbbDll, $JemallocDll $ProbeRunDir -Force

# ------------------------------------------------------------ 4. blood run ---
$blood = Join-Path $env:LOCALAPPDATA 'Programs/Blood/bin/blood.exe'
if (-not (Test-Path $blood)) { throw "blood.exe not found at $blood" }
$env:Path = "$(Split-Path $blood);C:\Program Files\LLVM\bin;" + $env:Path

Push-Location $ProbeRunDir
try {
    Write-Step "blood build kernel_probe.main -o kernel_probe.exe"
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    & $blood build kernel_probe.main -o kernel_probe.exe
    if ($LASTEXITCODE -ne 0) { throw 'blood build failed' }
    $sw.Stop()
    Write-Host ("[scarpa-kernel]   {0:N1} s" -f $sw.Elapsed.TotalSeconds)

    if (-not $SkipRun) {
        Write-Step "run kernel_probe.exe"
        & .\kernel_probe.exe
        $probeExit = $LASTEXITCODE
        Write-Host "[scarpa-kernel] probe exit code $probeExit"
        exit $probeExit
    }
} finally {
    Pop-Location
}
