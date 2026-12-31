param(
    [Parameter(Mandatory=$true)][string]$Exe,
    [string]$Plan = "",
    [Parameter(Mandatory=$true)][string]$OutPng,
    [string]$ExtraArgs = "--demo",
    [int]$WaitMs = 2600,
    [int]$SmokeMs = 7000
)
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class Win32Cap {
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT lpRect);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
}
"@
[void][Win32Cap]::SetProcessDPIAware()

$argList = @()
if ($Plan -ne "") { $argList += "`"$Plan`"" }
$argList += @('--smoke', "$SmokeMs") + ($ExtraArgs -split ' ' | Where-Object { $_ -ne '' })
$p = Start-Process -FilePath $Exe -ArgumentList $argList -PassThru
$deadline = (Get-Date).AddSeconds(12)
$hwnd = [IntPtr]::Zero
while ((Get-Date) -lt $deadline) {
    $p.Refresh()
    if ($p.MainWindowHandle -ne [IntPtr]::Zero) { $hwnd = $p.MainWindowHandle; break }
    Start-Sleep -Milliseconds 100
}
if ($hwnd -eq [IntPtr]::Zero) { Write-Output "NO_WINDOW_HANDLE"; if (-not $p.HasExited) { $p.Kill() }; exit 1 }
[void][Win32Cap]::SetForegroundWindow($hwnd)
Start-Sleep -Milliseconds $WaitMs
$rect = New-Object Win32Cap+RECT
[void][Win32Cap]::GetWindowRect($hwnd, [ref]$rect)
$w = $rect.Right - $rect.Left
$h = $rect.Bottom - $rect.Top
Write-Output "hwnd=$hwnd rect=($($rect.Left),$($rect.Top))..($($rect.Right),$($rect.Bottom)) size=${w}x${h}"
$bmp = New-Object System.Drawing.Bitmap $w, $h
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($rect.Left, $rect.Top, 0, 0, (New-Object System.Drawing.Size $w, $h))
$bmp.Save($OutPng, [System.Drawing.Imaging.ImageFormat]::Png)
$g.Dispose(); $bmp.Dispose()
Write-Output "saved=$OutPng bytes=$((Get-Item $OutPng).Length)"
if (-not $p.WaitForExit(20000)) { Write-Output "KILLED_AFTER_CAPTURE"; $p.Kill() }
$p.Refresh()
Write-Output "exit=$($p.ExitCode)"
