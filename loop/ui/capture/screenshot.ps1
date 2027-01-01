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
    [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hWnd, IntPtr hWndAfter, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
    [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
    [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint idAttach, uint idAttachTo, bool fAttach);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdc, uint flags);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    public static void BringToFront(IntPtr hwnd) {
        ShowWindow(hwnd, 9);
        uint pid;
        uint fgThread = GetWindowThreadProcessId(GetForegroundWindow(), out pid);
        uint targetThread = GetWindowThreadProcessId(hwnd, out pid);
        uint cur = GetCurrentThreadId();
        AttachThreadInput(cur, fgThread, true);
        AttachThreadInput(cur, targetThread, true);
        SetWindowPos(hwnd, new IntPtr(-1), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0040);
        SetWindowPos(hwnd, new IntPtr(-2), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0040);
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
        AttachThreadInput(cur, fgThread, false);
        AttachThreadInput(cur, targetThread, false);
    }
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
    if ($p.MainWindowHandle -ne [IntPtr]::Zero) {
        $cand = $p.MainWindowHandle
        $probe = New-Object Win32Cap+RECT
        [void][Win32Cap]::GetWindowRect($cand, [ref]$probe)
        # Ignore transient hidden/minimized helper windows (e.g. 199x34 at -32000,-32000).
        if (($probe.Right - $probe.Left) -ge 400 -and ($probe.Bottom - $probe.Top) -ge 300) { $hwnd = $cand; break }
    }
    Start-Sleep -Milliseconds 100
}
if ($hwnd -eq [IntPtr]::Zero) { Write-Output "NO_WINDOW_HANDLE"; if (-not $p.HasExited) { $p.Kill() }; exit 1 }
[Win32Cap]::BringToFront($hwnd)
Start-Sleep -Milliseconds $WaitMs
$rect = New-Object Win32Cap+RECT
[void][Win32Cap]::GetWindowRect($hwnd, [ref]$rect)
$w = $rect.Right - $rect.Left
$h = $rect.Bottom - $rect.Top
Write-Output "hwnd=$hwnd rect=($($rect.Left),$($rect.Top))..($($rect.Right),$($rect.Bottom)) size=${w}x${h}"
$bmp = New-Object System.Drawing.Bitmap $w, $h
$g = [System.Drawing.Graphics]::FromImage($bmp)
$hdc = $g.GetHdc()
$printed = [Win32Cap]::PrintWindow($hwnd, $hdc, 2)
$g.ReleaseHdc($hdc)
if (-not $printed) {
    $g.CopyFromScreen($rect.Left, $rect.Top, 0, 0, (New-Object System.Drawing.Size $w, $h))
}
$bmp.Save($OutPng, [System.Drawing.Imaging.ImageFormat]::Png)
$g.Dispose(); $bmp.Dispose()
Write-Output "saved=$OutPng bytes=$((Get-Item $OutPng).Length)"
if (-not $p.WaitForExit(20000)) { Write-Output "KILLED_AFTER_CAPTURE"; $p.Kill() }
$p.Refresh()
Write-Output "exit=$($p.ExitCode)"
