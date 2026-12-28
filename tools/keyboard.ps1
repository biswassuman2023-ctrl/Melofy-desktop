# Uses the window with keys only and photographs it after chosen keys, to see where the focus is.
# The keys are posted to our own window, never to the system, so no other program can receive
# them, and the user's focus stays where it is. Silent.
#
#   keyboard.ps1 -Exe <melofy-window.exe> -Songs <folder> -Out <folder> [-Keys 'Down Down *list End *end']
#
# A word that starts with * takes a picture with that name.
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Songs, [Parameter(Mandatory)][string]$Out,
    [string]$Scene = 'songs', [string]$Keys = 'Down Down *list End *end Tab *tab-1 Tab *tab-2 Tab *tab-3 Tab *tab-4')
Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class Win {
  [StructLayout(LayoutKind.Sequential)] public struct Rect { public int L, T, R, B; }
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr w, uint m, IntPtr a, IntPtr b);
  [DllImport("user32.dll")] static extern uint MapVirtualKey(uint code, uint how);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w, out Rect r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr w, IntPtr dc, uint how);
  // Only tells this window that it has the focus.
  public static void Pretend(IntPtr w) { PostMessage(w, 7, IntPtr.Zero, IntPtr.Zero); }
  public static void Press(IntPtr w, int key) {
    uint scan = MapVirtualKey((uint)key, 0); long extended = key >= 0x21 && key <= 0x2E ? 1L << 24 : 0;
    PostMessage(w, 0x100, (IntPtr)key, (IntPtr)(1 | (long)scan << 16 | extended));
    PostMessage(w, 0x101, (IntPtr)key, (IntPtr)(1 | (long)scan << 16 | extended | 3L << 30));
  }
}
'@
$code = @{ Tab = 9; Enter = 13; Escape = 27; Space = 32; PageUp = 33; PageDown = 34; End = 35; Home = 36; Left = 37; Up = 38; Right = 39; Down = 40; F11 = 122 }
New-Item -ItemType Directory -Force $Out | Out-Null
$p = Start-Process -FilePath $Exe -ArgumentList "--songs `"$Songs`" --volume 0 --scene $Scene --passive" -PassThru
try {
    foreach ($i in 1..50) { Start-Sleep -Milliseconds 200; $p.Refresh(); if ($p.MainWindowHandle -ne 0) { break } }
    Start-Sleep -Milliseconds 1800
    $p.Refresh()   # the first handle may be a helper window
    $w = $p.MainWindowHandle
    [Win]::Pretend($w)
    foreach ($word in $Keys -split ' ') {
        if ($word[0] -ne '*') { [Win]::Press($w, $code[$word]); Start-Sleep -Milliseconds 350; continue }
        $r = New-Object Win+Rect
        [void][Win]::GetWindowRect($w, [ref]$r)
        $picture = New-Object System.Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T)
        $g = [System.Drawing.Graphics]::FromImage($picture)
        $dc = $g.GetHdc(); $ok = [Win]::PrintWindow($w, $dc, 2); $g.ReleaseHdc($dc); $g.Dispose()
        $picture.Save((Join-Path $Out "$($word.Substring(1)).png")); $picture.Dispose()
        $p.Refresh(); Write-Output "$($word.Substring(1)): $ok, window '$($p.MainWindowTitle)'"
    }
} finally {
    if (-not $p.HasExited) { [void]$p.CloseMainWindow(); if (-not $p.WaitForExit(3000)) { $p.Kill() } }
}
