param(
    [string]$Exe,
    [string]$OutPng
)
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class Win32Z {
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT lpRect);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr hWnd, out RECT lpRect);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr hWnd, ref POINT lpPoint);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hWnd, uint Msg, IntPtr wParam, IntPtr lParam);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
}
"@
[void][Win32Z]::SetProcessDPIAware()
function MakeLParam([int]$lo, [int]$hi) { return [IntPtr](($hi -shl 16) -bor ($lo -band 0xFFFF)) }

$p = Start-Process -FilePath $Exe -ArgumentList '--smoke','8500','--demo' -PassThru
$deadline = (Get-Date).AddSeconds(10)
$hwnd = [IntPtr]::Zero
while ((Get-Date) -lt $deadline) {
    $p.Refresh()
    if ($p.MainWindowHandle -ne [IntPtr]::Zero) { $hwnd = $p.MainWindowHandle; break }
    Start-Sleep -Milliseconds 100
}
if ($hwnd -eq [IntPtr]::Zero) { Write-Output "NO_WINDOW_HANDLE"; if (-not $p.HasExited) { $p.Kill() }; exit 1 }
Start-Sleep -Milliseconds 2400

$dpi = [Win32Z]::GetDpiForWindow($hwnd)
$scale = $dpi / 96.0
$origin = New-Object Win32Z+POINT
[void][Win32Z]::ClientToScreen($hwnd, [ref]$origin)
Write-Output "hwnd=$hwnd dpi=$dpi scale=$scale client_origin=($($origin.X),$($origin.Y))"

# Wheel zoom in at logical client (620, 400): 2 notches, delta +120 each.
$wx = $origin.X + [int](620 * $scale); $wy = $origin.Y + [int](400 * $scale)
for ($i = 0; $i -lt 2; $i++) {
    $wparam = [IntPtr](120 -shl 16)
    [void][Win32Z]::PostMessage($hwnd, 0x020A, $wparam, (MakeLParam $wx $wy))
    Start-Sleep -Milliseconds 120
}
Start-Sleep -Milliseconds 350

# Middle-drag from logical client (620, 400) to (760, 450): pan content by (+140, +50) logical px.
$ax = [int](620 * $scale); $ay = [int](400 * $scale)
[void][Win32Z]::PostMessage($hwnd, 0x0207, [IntPtr]0x10, (MakeLParam $ax $ay))
Start-Sleep -Milliseconds 80
for ($s = 1; $s -le 10; $s++) {
    $mx = [int]($ax + 140 * $scale * $s / 10.0); $my = [int]($ay + 50 * $scale * $s / 10.0)
    [void][Win32Z]::PostMessage($hwnd, 0x0200, [IntPtr]0x10, (MakeLParam $mx $my))
    Start-Sleep -Milliseconds 35
}
[void][Win32Z]::PostMessage($hwnd, 0x0208, [IntPtr]0, (MakeLParam ([int]($ax + 140 * $scale)) ([int]($ay + 50 * $scale))))
Start-Sleep -Milliseconds 600

$rect = New-Object Win32Z+RECT
[void][Win32Z]::GetWindowRect($hwnd, [ref]$rect)
$w = $rect.Right - $rect.Left; $h = $rect.Bottom - $rect.Top
$bmp = New-Object System.Drawing.Bitmap $w, $h
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($rect.Left, $rect.Top, 0, 0, (New-Object System.Drawing.Size $w, $h))
$bmp.Save($OutPng, [System.Drawing.Imaging.ImageFormat]::Png)
$g.Dispose(); $bmp.Dispose()
Write-Output "saved=$OutPng bytes=$((Get-Item $OutPng).Length)"
if (-not $p.WaitForExit(15000)) { Write-Output "KILLED"; $p.Kill() }
$p.Refresh()
Write-Output "exit=$($p.ExitCode)"
