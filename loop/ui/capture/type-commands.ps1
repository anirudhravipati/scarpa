param(
    [Parameter(Mandatory=$true)][string]$Exe,
    [string]$Plan = "",
    [Parameter(Mandatory=$true)][string]$OutPng,
    [Parameter(Mandatory=$true)][string[]]$Commands,
    [string]$ExtraArgs = "--demo",
    [int]$WaitBeforeType = 2400,
    [int]$WaitAfterType = 700,
    [int]$SmokeMs = 12000
)
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class Win32Type {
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
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int X, int Y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint dwFlags, int dx, int dy, int dwData, UIntPtr dwExtraInfo);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern bool PostMessage(IntPtr hWnd, uint Msg, IntPtr wParam, IntPtr lParam);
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
[void][Win32Type]::SetProcessDPIAware()
$WM_CHAR = 0x0102; $WM_KEYDOWN = 0x0100; $WM_KEYUP = 0x0101

function Send-Text([IntPtr]$h, [string]$text) {
    foreach ($ch in $text.ToCharArray()) {
        [void][Win32Type]::PostMessage($h, $WM_CHAR, [IntPtr][int]$ch, [IntPtr]1)
        Start-Sleep -Milliseconds 12
    }
}
function Send-Enter([IntPtr]$h) {
    [void][Win32Type]::PostMessage($h, $WM_KEYDOWN, [IntPtr]0x0D, [IntPtr]0x001C0001)
    Start-Sleep -Milliseconds 30
    [void][Win32Type]::PostMessage($h, $WM_KEYUP, [IntPtr]0x0D, [IntPtr]0xC01C0001)
}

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
        $probe = New-Object Win32Type+RECT
        [void][Win32Type]::GetWindowRect($cand, [ref]$probe)
        # Ignore transient hidden/minimized helper windows (e.g. 199x34 at -32000,-32000).
        if (($probe.Right - $probe.Left) -ge 400 -and ($probe.Bottom - $probe.Top) -ge 300) { $hwnd = $cand; break }
    }
    Start-Sleep -Milliseconds 100
}
if ($hwnd -eq [IntPtr]::Zero) { Write-Output "NO_WINDOW_HANDLE"; if (-not $p.HasExited) { $p.Kill() }; exit 1 }
[Win32Type]::BringToFront($hwnd)
Start-Sleep -Milliseconds $WaitBeforeType
foreach ($cmd in $Commands) {
    if ($cmd -match '^<(WHEELUP|WHEELDOWN)>$') {
        # Wheel over the right-hand Preferences panel (80% width, 50% height of the window).
        $wr = New-Object Win32Type+RECT
        [void][Win32Type]::GetWindowRect($hwnd, [ref]$wr)
        $sx = $wr.Left + [int](($wr.Right - $wr.Left) * 0.8)
        $sy = $wr.Top + [int](($wr.Bottom - $wr.Top) * 0.5)
        [void][Win32Type]::SetCursorPos($sx, $sy)
        Start-Sleep -Milliseconds 60
        $delta = if ($Matches[1] -eq 'WHEELDOWN') { -120 } else { 120 }
        [Win32Type]::mouse_event(0x0800, 0, 0, $delta, [UIntPtr]::Zero)
        Start-Sleep -Milliseconds 350
        continue
    }
    if ($cmd -match '^<(TAB|ESC|F7|F8|F9|F10|F11|F12|F2|ENTER)>$') {
        $name = $Matches[1]
        $vk = switch ($name) { 'TAB' { 0x09 } 'ESC' { 0x1B } 'ENTER' { 0x0D } 'F2' { 0x71 } 'F7' { 0x76 } 'F8' { 0x77 } 'F9' { 0x78 } 'F10' { 0x79 } 'F11' { 0x7A } 'F12' { 0x7B } }
        [void][Win32Type]::PostMessage($hwnd, $WM_KEYDOWN, [IntPtr]$vk, [IntPtr]0x00000001)
        Start-Sleep -Milliseconds 30
        [void][Win32Type]::PostMessage($hwnd, $WM_KEYUP, [IntPtr]$vk, [IntPtr]0xC0000001)
        Start-Sleep -Milliseconds 380
        continue
    }
    Send-Text $hwnd $cmd
    Start-Sleep -Milliseconds 120
    Send-Enter $hwnd
    Start-Sleep -Milliseconds 420
}
Start-Sleep -Milliseconds $WaitAfterType
$rect = New-Object Win32Type+RECT
[void][Win32Type]::GetWindowRect($hwnd, [ref]$rect)
$w = $rect.Right - $rect.Left
$h = $rect.Bottom - $rect.Top
$bmp = New-Object System.Drawing.Bitmap $w, $h
$g = [System.Drawing.Graphics]::FromImage($bmp)
$hdc = $g.GetHdc()
$printed = [Win32Type]::PrintWindow($hwnd, $hdc, 2)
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
