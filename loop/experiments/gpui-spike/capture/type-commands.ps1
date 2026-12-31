param(
    [string]$Exe,
    [string]$OutPng
)
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class Win32Post {
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT lpRect);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern bool PostMessage(IntPtr hWnd, uint Msg, IntPtr wParam, IntPtr lParam);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
}
"@
[void][Win32Post]::SetProcessDPIAware()
$WM_CHAR = 0x0102; $WM_KEYDOWN = 0x0100; $WM_KEYUP = 0x0101

function Send-Text([IntPtr]$h, [string]$text) {
    foreach ($ch in $text.ToCharArray()) {
        [void][Win32Post]::PostMessage($h, $WM_CHAR, [IntPtr][int]$ch, [IntPtr]1)
        Start-Sleep -Milliseconds 25
    }
}
function Send-Enter([IntPtr]$h) {
    [void][Win32Post]::PostMessage($h, $WM_KEYDOWN, [IntPtr]0x0D, [IntPtr]0x001C0001)
    Start-Sleep -Milliseconds 30
    [void][Win32Post]::PostMessage($h, $WM_KEYUP, [IntPtr]0x0D, [IntPtr]0xC01C0001)
}

$p = Start-Process -FilePath $Exe -ArgumentList '--smoke','8500','--demo' -PassThru
$deadline = (Get-Date).AddSeconds(10)
$hwnd = [IntPtr]::Zero
while ((Get-Date) -lt $deadline) {
    $p.Refresh()
    if ($p.MainWindowHandle -ne [IntPtr]::Zero) { $hwnd = $p.MainWindowHandle; break }
    Start-Sleep -Milliseconds 100
}
if ($hwnd -eq [IntPtr]::Zero) { Write-Output "NO_WINDOW_HANDLE"; if (-not $p.HasExited) { $p.Kill() }; exit 1 }
Start-Sleep -Milliseconds 2300
Send-Text $hwnd "LINE 4000,500 7600,500"; Start-Sleep -Milliseconds 250; Send-Enter $hwnd
Start-Sleep -Milliseconds 450
Send-Text $hwnd "SELECT walls"; Start-Sleep -Milliseconds 250; Send-Enter $hwnd
Start-Sleep -Milliseconds 450
Send-Text $hwnd "CIRCLE 4600,3500 350"; Start-Sleep -Milliseconds 250; Send-Enter $hwnd
Start-Sleep -Milliseconds 500
Send-Text $hwnd "HELP"; Start-Sleep -Milliseconds 250; Send-Enter $hwnd
Start-Sleep -Milliseconds 700
$rect = New-Object Win32Post+RECT
[void][Win32Post]::GetWindowRect($hwnd, [ref]$rect)
$w = $rect.Right - $rect.Left
$h = $rect.Bottom - $rect.Top
$bmp = New-Object System.Drawing.Bitmap $w, $h
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($rect.Left, $rect.Top, 0, 0, (New-Object System.Drawing.Size $w, $h))
$bmp.Save($OutPng, [System.Drawing.Imaging.ImageFormat]::Png)
$g.Dispose(); $bmp.Dispose()
Write-Output "saved=$OutPng bytes=$((Get-Item $OutPng).Length)"
if (-not $p.WaitForExit(15000)) { Write-Output "KILLED"; $p.Kill() }
$p.Refresh()
Write-Output "exit=$($p.ExitCode)"
