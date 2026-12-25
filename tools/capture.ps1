<#
.SYNOPSIS
  Capture a screenshot of the running NovaMind window.

.DESCRIPTION
  Uses PrintWindow with PW_RENDERFULLCONTENT so WebView2 content is included.
  The window is captured at its current size, including the custom title bar.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File tools/capture.ps1 -Out docs/screenshots/01-home.png
#>
param(
  [string]$Out = "docs/screenshots/capture.png",
  [string]$Match = "NovaMind"
)

Add-Type -AssemblyName System.Drawing

Add-Type @"
using System;
using System.Runtime.InteropServices;
public class Win32Capture {
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);
  public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr hWnd, System.Text.StringBuilder text, int count);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
  [DllImport("user32.dll")] public static extern IntPtr GetWindowDC(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern int ReleaseDC(IntPtr hWnd, IntPtr hDC);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdcBlt, uint flags);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left; public int Top; public int Right; public int Bottom; }
}
"@

Add-Type @"
using System;
using System.Runtime.InteropServices;
public class GdiCapture {
  [DllImport("gdi32.dll")] public static extern IntPtr CreateCompatibleDC(IntPtr hDC);
  [DllImport("gdi32.dll")] public static extern IntPtr CreateCompatibleBitmap(IntPtr hDC, int width, int height);
  [DllImport("gdi32.dll")] public static extern IntPtr SelectObject(IntPtr hDC, IntPtr hObject);
  [DllImport("gdi32.dll")] public static extern bool DeleteObject(IntPtr hObject);
  [DllImport("gdi32.dll")] public static extern bool DeleteDC(IntPtr hDC);
}
"@

$script:found = [IntPtr]::Zero
$callback = [Win32Capture+EnumWindowsProc]{
  param($hWnd, $lParam)
  if (-not [Win32Capture]::IsWindowVisible($hWnd)) { return $true }
  $builder = New-Object System.Text.StringBuilder 512
  [void][Win32Capture]::GetWindowText($hWnd, $builder, $builder.Capacity)
  if ($builder.ToString() -like "*$Match*") {
    $script:found = $hWnd
    return $false
  }
  return $true
}
[void][Win32Capture]::EnumWindows($callback, [IntPtr]::Zero)

if ($script:found -eq [IntPtr]::Zero) {
  Write-Error "No visible window matching '$Match'. Start NovaMind first."
  exit 1
}

$rect = New-Object Win32Capture+RECT
[void][Win32Capture]::GetWindowRect($script:found, [ref]$rect)
$width = $rect.Right - $rect.Left
$height = $rect.Bottom - $rect.Top

$hdc = [Win32Capture]::GetWindowDC($script:found)
$memDc = [GdiCapture]::CreateCompatibleDC($hdc)
$bitmap = [GdiCapture]::CreateCompatibleBitmap($hdc, $width, $height)
[void][GdiCapture]::SelectObject($memDc, $bitmap)

$ok = [Win32Capture]::PrintWindow($script:found, $memDc, 2)
if (-not $ok) { Write-Warning "PrintWindow reported failure; the image may be blank." }

$image = [System.Drawing.Image]::FromHbitmap($bitmap)
$target = Join-Path (Get-Location) $Out
$dir = Split-Path -Parent $target
if ($dir -and -not (Test-Path $dir)) { New-Item -ItemType Directory -Path $dir | Out-Null }
$image.Save($target, [System.Drawing.Imaging.ImageFormat]::Png)
$image.Dispose()

[void][GdiCapture]::DeleteObject($bitmap)
[void][GdiCapture]::DeleteDC($memDc)
[void][Win32Capture]::ReleaseDC($script:found, $hdc)

Write-Output "Saved $target ($width x $height)"
