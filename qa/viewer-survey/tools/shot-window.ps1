param(
    [Parameter(Mandatory=$true)][string]$Out,
    [string]$Example = 'examples\ordinary-house.scarpa',
    [string]$View = 'axonometric',
    [string]$ExtraArgs = '',
    [int]$WaitSeconds = 6,
    [switch]$FullDesktop
)
# Viewer-tester real-window capture: starts `scarpa view` (the real interactive
# window), makes this process DPI-aware so the coordinates and the capture are
# the physical pixels a person sees, saves a screenshot of the window (or of the
# whole desktop with -FullDesktop), prints the window and screen rects, and
# closes the viewer.
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
Add-Type @'
using System; using System.Runtime.InteropServices;
public class QaWin {
    [StructLayout(LayoutKind.Sequential)] public struct R { public int L,T,Ri,B; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v);
}
'@
[void][QaWin]::SetProcessDpiAwarenessContext([IntPtr](-4))
$root = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)))
Set-Location $root
$exe = Join-Path $root 'build\scarpa-phase10.exe'
$argsList = @('view', $Example)
if ($View) { $argsList += $View }
if ($ExtraArgs) { $argsList += ($ExtraArgs -split ' ') }
$p = Start-Process -FilePath $exe -ArgumentList $argsList -PassThru
Start-Sleep -Seconds $WaitSeconds
$p.Refresh()
Write-Host ("pid={0} exited={1} title={2}" -f $p.Id, $p.HasExited, $p.MainWindowTitle)
if ($p.HasExited) { Write-Host "exited code=$($p.ExitCode)"; exit 1 }
$h = [IntPtr]$p.MainWindowHandle
if ($h -eq 0) { Write-Host 'no window handle'; Stop-Process -Id $p.Id -Force; exit 1 }
[void][QaWin]::SetForegroundWindow($h)
Start-Sleep -Milliseconds 800
$r = New-Object QaWin+R
[void][QaWin]::GetWindowRect($h, [ref]$r)
$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
Write-Host ("window: L={0} T={1} R={2} B={3} ({4}x{5})   screen: {6}x{7}" -f $r.L, $r.T, $r.Ri, $r.B, ($r.Ri - $r.L), ($r.B - $r.T), $screen.Width, $screen.Height)
$sx = 0; $sy = 0; $sw = $screen.Width; $sh = $screen.Height
if (-not $FullDesktop) {
    $sx = [Math]::Max(0, $r.L); $sy = [Math]::Max(0, $r.T)
    $sw = [Math]::Min($screen.Width, $r.Ri) - $sx; $sh = [Math]::Min($screen.Height, $r.B) - $sy
}
$bmp = New-Object System.Drawing.Bitmap $sw, $sh
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($sx, $sy, 0, 0, $bmp.Size)
$g.Dispose()
$outPath = [IO.Path]::GetFullPath($Out)
$bmp.Save($outPath, [System.Drawing.Imaging.ImageFormat]::Png)
$bmp.Dispose()
Write-Host "saved $outPath (${sw}x${sh})"
Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
