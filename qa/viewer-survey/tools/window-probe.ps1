param(
    [Parameter(Mandatory=$true)][string]$OutDir,
    [string]$Example = 'examples\ordinary-house.scarpa',
    [string]$View = 'axonometric',
    [int]$WheelNotches = -3,     # negative = wheel in (WM_MOUSEWHEEL delta is signed)
    [int]$WheelSteps = 4,
    [switch]$ResizeTest,
    [int]$ResizeW = 900,
    [int]$ResizeH = 600,
    [int]$WaitFirstSeconds = 7,
    [switch]$SendMessageDelivery   # SendMessageW (synchronous) instead of PostMessageW
)
# Viewer-tester real-window probe: starts the real interactive viewer window,
# then delivers real Win32 messages to its HWND the way the OS would (wheel
# notches at the client centre, a P keystroke = WM_KEYDOWN + WM_CHAR +
# WM_KEYUP), optionally resizes the window with SetWindowPos, and saves a
# DPI-aware screenshot at each stage. Closes the viewer with WM_CLOSE.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
Add-Type @'
using System; using System.Runtime.InteropServices;
public class QaInput {
    [StructLayout(LayoutKind.Sequential)] public struct R { public int L,T,Ri,B; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint msg, IntPtr wp, IntPtr lp);
    [DllImport("user32.dll")] public static extern IntPtr SendMessageW(IntPtr h, uint msg, IntPtr wp, IntPtr lp);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] public static extern uint MapVirtualKeyW(uint code, uint mapType);
    [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr h);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int n);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
    [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint a, uint b, bool attach);
    [DllImport("user32.dll")] public static extern void SwitchToThisWindow(IntPtr h, bool altTab);
    [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, IntPtr extra);
    public static IntPtr LP(int x, int y) { return (IntPtr)(((y & 0xFFFF) << 16) | (x & 0xFFFF)); }
    public static IntPtr WP(int hi16, int lo16) { return (IntPtr)(((hi16 & 0xFFFF) << 16) | (lo16 & 0xFFFF)); }
}
'@
[void][QaInput]::SetProcessDpiAwarenessContext([IntPtr](-4))
$root = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)))
Set-Location $root
New-Item -ItemType Directory -Force $OutDir | Out-Null
$outDirAbs = (Resolve-Path -LiteralPath $OutDir).Path
$exe = Join-Path $root 'build\scarpa-phase10.exe'
$p = Start-Process -FilePath $exe -ArgumentList @('view', $Example, $View) -PassThru
Start-Sleep -Seconds $WaitFirstSeconds
$p.Refresh()
if ($p.HasExited) { Write-Host "viewer exited early code=$($p.ExitCode)"; exit 1 }
$h = [IntPtr]$p.MainWindowHandle
if ($h -eq 0) { Write-Host 'no window handle'; Stop-Process -Id $p.Id -Force; exit 1 }
$fg = [QaInput]::GetForegroundWindow()
$okfg = [QaInput]::SetForegroundWindow($h)
if (-not $okfg) {
    [uint32]$fgPid = 0
    $fgTid = [QaInput]::GetWindowThreadProcessId($fg, [ref]$fgPid)
    $myTid = [QaInput]::GetCurrentThreadId()
    [void][QaInput]::AttachThreadInput($myTid, $fgTid, $true)
    $okfg = [QaInput]::SetForegroundWindow($h)
    [void][QaInput]::AttachThreadInput($myTid, $fgTid, $false)
}
if (-not $okfg) {
    # a synthetic Alt tap unlocks the foreground lock for this process
    [QaInput]::keybd_event(0x12, 0, 0, [IntPtr]::Zero)
    [QaInput]::keybd_event(0x12, 0, 2, [IntPtr]::Zero)
    $okfg = [QaInput]::SetForegroundWindow($h)
}
if (-not $okfg) { [QaInput]::SwitchToThisWindow($h, $true); Start-Sleep -Milliseconds 300; $okfg = ([QaInput]::GetForegroundWindow() -eq $h) }
[void][QaInput]::ShowWindow($h, 9)
[void][QaInput]::BringWindowToTop($h)
Write-Host ("SetForegroundWindow={0} foreground_is_viewer={1}" -f $okfg, ([QaInput]::GetForegroundWindow() -eq $h))
Start-Sleep -Milliseconds 700
function Deliver([uint32]$msg, [IntPtr]$wp, [IntPtr]$lp) {
    if ($SendMessageDelivery) { [void][QaInput]::SendMessageW($h, $msg, $wp, $lp) } else { [void][QaInput]::PostMessageW($h, $msg, $wp, $lp) }
}
function Shot([string]$name) {
    $r = New-Object QaInput+R
    [void][QaInput]::GetWindowRect($h, [ref]$r)
    $screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $sx = [Math]::Max(0, $r.L); $sy = [Math]::Max(0, $r.T)
    $sw = [Math]::Min($screen.Width, $r.Ri) - $sx; $sh = [Math]::Min($screen.Height, $r.B) - $sy
    if ($sw -lt 1 -or $sh -lt 1) { $sx = 0; $sy = 0; $sw = $screen.Width; $sh = $screen.Height }
    $bmp = New-Object System.Drawing.Bitmap $sw, $sh
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($sx, $sy, 0, 0, $bmp.Size)
    $g.Dispose()
    $path = Join-Path $outDirAbs $name
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
    Write-Host ("shot {0} window L={1} T={2} R={3} B={4} ({5}x{6})" -f $name, $r.L, $r.T, $r.Ri, $r.B, ($r.Ri - $r.L), ($r.B - $r.T))
}
Shot '01-open.png'
# a move into the viewport centre first: the translator attributes a wheel
# notch to the last pointer position (as a real mouse would have moved it there)
$mx = 800; $my = 500
Deliver 0x0200 ([IntPtr]::Zero) ([QaInput]::LP($mx, $my))
Start-Sleep -Milliseconds 500
$r = New-Object QaInput+R
[void][QaInput]::GetWindowRect($h, [ref]$r)
$cx = [int](($r.Ri - $r.L) * 0.5); $cy = [int](($r.B - $r.T) * 0.5)
$delta = [int]($WheelNotches * 120)
$hi = ($delta -band 0xFFFF)
for ($i = 0; $i -lt $WheelSteps; $i++) {
    Deliver 0x020A ([QaInput]::WP($hi, 0)) ([QaInput]::LP($cx, $cy))
    Start-Sleep -Milliseconds 400
}
Start-Sleep -Seconds 3
Shot '02-after-wheel.png'
$vk = 0x50; $scan = [QaInput]::MapVirtualKeyW($vk, 0) -band 0xFF
# real OS keyboard events to the foreground window (the WM_KEYDOWN/WM_CHAR/
# WM_KEYUP path a person's keystroke takes through the queue)
[QaInput]::keybd_event($vk, $scan, 0, [IntPtr]::Zero)
Start-Sleep -Milliseconds 60
[QaInput]::keybd_event($vk, $scan, 2, [IntPtr]::Zero)
Start-Sleep -Seconds 3
Shot '03-after-P.png'
if ($ResizeTest) {
    [void][QaInput]::SetWindowPos($h, [IntPtr]::Zero, 0, 0, $ResizeW, $ResizeH, 0x0006)
    Start-Sleep -Seconds 3
    Shot '04-after-resize.png'
}
[void][QaInput]::PostMessageW($h, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
Start-Sleep -Seconds 2
$p.Refresh()
if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue; Write-Host 'killed after WM_CLOSE timeout' } else { Write-Host "closed cleanly exit=$($p.ExitCode)" }
