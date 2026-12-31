param(
    [Parameter(Mandatory=$true)][string]$OutDir,
    [string]$Example = 'examples\office-archetype.scarpa',
    [string]$View = 'section:x:19000:-x',
    [int]$OrbitDx = 360,          # total drag dx in client px (0.25 deg/px -> 360 = +90 deg)
    [int]$DragSteps = 6,
    [int]$WaitFirstSeconds = 7
)
# Viewer-tester pin #8 real-window probe: starts the real interactive viewer on a
# cut view token, then delivers a real left-drag orbit to the HWND (WM_LBUTTONDOWN
# at the client centre, WM_MOUSEMOVEs with MK_LBUTTON, WM_LBUTTONUP) the way a
# person's mouse drag arrives, and takes a window screenshot after each orbit.
# Two orbits of +90 deg each are delivered (home yaw -> +90 -> +180 from home).
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
Add-Type @'
using System; using System.Runtime.InteropServices;
public class QaOrbit {
    [StructLayout(LayoutKind.Sequential)] public struct R { public int L,T,Ri,B; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint msg, IntPtr wp, IntPtr lp);
    [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr h);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
    public static IntPtr LP(int x, int y) { return (IntPtr)(((y & 0xFFFF) << 16) | (x & 0xFFFF)); }
}
'@
[void][QaOrbit]::SetProcessDpiAwarenessContext([IntPtr](-4))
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
function Front() {
    [void][QaOrbit]::SetForegroundWindow($h)
    [void][QaOrbit]::BringWindowToTop($h)
    Start-Sleep -Milliseconds 500
}
function Shot([string]$name) {
    Front
    [void][QaOrbit]::SetWindowPos($h, [IntPtr](-1), 0, 0, 0, 0, 0x0003)   # HWND_TOPMOST, NOSIZE|NOMOVE
    Start-Sleep -Milliseconds 600
    $r = New-Object QaOrbit+R
    [void][QaOrbit]::GetWindowRect($h, [ref]$r)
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
function Orbit([int]$dx) {
    $r = New-Object QaOrbit+R
    [void][QaOrbit]::GetWindowRect($h, [ref]$r)
    $cx = [int](($r.Ri - $r.L) * 0.5); $cy = [int](($r.B - $r.T) * 0.5)
    [void][QaOrbit]::PostMessageW($h, 0x0200, [IntPtr]::Zero, [QaOrbit]::LP($cx, $cy))   # WM_MOUSEMOVE
    Start-Sleep -Milliseconds 300
    [void][QaOrbit]::PostMessageW($h, 0x0201, [IntPtr]1, [QaOrbit]::LP($cx, $cy))          # WM_LBUTTONDOWN (MK_LBUTTON)
    Start-Sleep -Milliseconds 200
    for ($i = 1; $i -le $DragSteps; $i++) {
        $x = $cx + [int]($dx * $i / $DragSteps)
        [void][QaOrbit]::PostMessageW($h, 0x0200, [IntPtr]1, [QaOrbit]::LP($x, $cy))      # WM_MOUSEMOVE w/ MK_LBUTTON
        Start-Sleep -Milliseconds 200
    }
    $x = $cx + $dx
    [void][QaOrbit]::PostMessageW($h, 0x0202, [IntPtr]0, [QaOrbit]::LP($x, $cy))          # WM_LBUTTONUP
    Start-Sleep -Seconds 2
}
Front
Shot '01-open.png'
Orbit $OrbitDx
Shot '02-after-orbit90.png'
Orbit $OrbitDx
Shot '03-after-orbit180.png'
[void][QaOrbit]::PostMessageW($h, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
Start-Sleep -Seconds 2
$p.Refresh()
if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue; Write-Host 'killed after WM_CLOSE timeout' } else { Write-Host "closed cleanly exit=$($p.ExitCode)" }

