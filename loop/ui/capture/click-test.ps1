param(
    [Parameter(Mandatory=$true)][string]$Exe,
    [string]$Plan = "",
    [Parameter(Mandatory=$true)][string]$OutPng,
    [Parameter(Mandatory=$true)][string]$Clicks,   # semicolon-separated x,y pairs in window-image pixels
    [string]$ExtraArgs = "",
    [int]$WaitBeforeClick = 2400,
    [int]$WaitBetweenClicks = 650,
    [int]$WaitAfterClick = 700,
    [int]$SmokeMs = 12000
)
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class Win32Click {
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT lpRect);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int X, int Y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint dwFlags, uint dx, uint dy, uint dwData, UIntPtr dwExtraInfo);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
}
"@
[void][Win32Click]::SetProcessDPIAware()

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
[void][Win32Click]::SetForegroundWindow($hwnd)
Start-Sleep -Milliseconds $WaitBeforeClick
$rect = New-Object Win32Click+RECT
[void][Win32Click]::GetWindowRect($hwnd, [ref]$rect)
foreach ($pair in ($Clicks -split ';')) {
    $parts = $pair.Trim() -split ','
    if ($parts.Length -ne 2) { continue }
    $x = $rect.Left + [int]$parts[0]
    $y = $rect.Top + [int]$parts[1]
    [void][Win32Click]::SetCursorPos($x, $y)
    Start-Sleep -Milliseconds 120
    [Win32Click]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 60
    [Win32Click]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
    Write-Output "clicked window($($parts[0]),$($parts[1])) -> screen($x,$y)"
    Start-Sleep -Milliseconds $WaitBetweenClicks
}
Start-Sleep -Milliseconds $WaitAfterClick
$w = $rect.Right - $rect.Left
$h = $rect.Bottom - $rect.Top
$bmp = New-Object System.Drawing.Bitmap $w, $h
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($rect.Left, $rect.Top, 0, 0, (New-Object System.Drawing.Size $w, $h))
$bmp.Save($OutPng, [System.Drawing.Imaging.ImageFormat]::Png)
$g.Dispose(); $bmp.Dispose()
Write-Output "saved=$OutPng bytes=$((Get-Item $OutPng).Length)"
if (-not $p.WaitForExit(20000)) { Write-Output "KILLED_AFTER_CAPTURE"; $p.Kill() }
$p.Refresh()
Write-Output "exit=$($p.ExitCode)"
