# Compares two builds of the window: lyrics, processor time, memory. Both take turns, so that they
# meet the same conditions. Waits for a quiet computer and repeats a run that was disturbed.
#
#   compare.ps1 -Before <exe> -After <exe> -Songs <folder> -Out <folder> [-Runs 5] [-Only words,lyrics]
#
# A run counts only if nobody touched mouse or keyboard and other programs used less than -Busy
# per cent of the computer. The window stays above others meanwhile, without the focus: a covered
# window stops its lyrics on purpose.
param([Parameter(Mandatory)][string]$Before, [Parameter(Mandatory)][string]$After, [Parameter(Mandatory)][string]$Songs,
    [Parameter(Mandatory)][string]$Out, [int]$Runs = 5, [string]$Only = 'words,lyrics,playing,still,idle',
    [double]$Busy = 20, [int]$Quiet = 30, [int]$Minutes = 60, [int]$X = [int]::MinValue, [int]$Y = 0)
$ErrorActionPreference = 'Stop'
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Watch {
  [DllImport("kernel32.dll")] static extern bool GetSystemTimes(out long idle, out long kernel, out long user);
  struct Input { public uint Size, Time; }
  [DllImport("user32.dll")] static extern bool GetLastInputInfo(ref Input i);
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr w, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [DllImport("kernel32.dll")] static extern uint GetTickCount();
  public static long[] Times() { long i, k, u; GetSystemTimes(out i, out k, out u); return new long[] { k + u - i, k + u }; }
  public static uint LastInput() { var i = new Input(); i.Size = 8; GetLastInputInfo(ref i); return i.Time; }
  public static double Untouched() { return unchecked(GetTickCount() - LastInput()) / 1000.0; }
  // Above others (-1), size kept, focus kept.
  public static void Raise(IntPtr w, bool move, int x, int y) { SetWindowPos(w, new IntPtr(-1), x, y, 0, 0, move ? 0x11u : 0x13u); }
}
'@
$kinds = @{
    words = '--scene lyrics --play --frames "{0}.csv" --seconds 15'; lyrics = '--scene lyrics --play --passive'
    playing = '--scene albums --play --passive'; still = '--scene songs --frames "{0}.csv" --seconds 30'
    idle = '--scene songs --cover-side 1000 --passive' }
$length = @{ words = 0; still = 0; lyrics = 36; playing = 36; idle = 66 }
New-Item -ItemType Directory -Force $Out | Out-Null
$end = (Get-Date).AddMinutes($Minutes)
function Load($a, $b, $ownMs) { 100 * ($b[0] - $a[0] - $ownMs * 10000) / [math]::Max(1L, $b[1] - $a[1]) }
function Wait-Quiet {
    while ((Get-Date) -lt $end) {
        $a = [Watch]::Times(); Start-Sleep 3; $b = [Watch]::Times()
        if ([Watch]::Untouched() -ge $Quiet -and (Load $a $b 0) -lt $Busy) { return }
    }
    throw 'the computer did not become quiet in time'
}
function Measure-Run($exe, $kind, $name) {
    $path = Join-Path $Out $name
    $arguments = "--songs `"$Songs`" --volume 0 " + ($kinds[$kind] -f $path)
    $touched = [Watch]::LastInput(); $begin = [Watch]::Times()
    $p = Start-Process $exe -ArgumentList $arguments -PassThru -RedirectStandardOutput "$path.txt"
    $null = $p.Handle; $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($clock.ElapsedMilliseconds -lt 5000) {
        $p.Refresh(); if ($p.MainWindowTitle) { [Watch]::Raise($p.MainWindowHandle, ($X -ne [int]::MinValue), $X, $Y); break }
        Start-Sleep -Milliseconds 50
    }
    if ($length[$kind]) {
        while ($clock.ElapsedMilliseconds -lt 6000) { Start-Sleep -Milliseconds 20 }
        $cpu = $p.TotalProcessorTime.TotalMilliseconds; $from = $clock.Elapsed.TotalMilliseconds
        while ($clock.Elapsed.TotalSeconds -lt $length[$kind]) { Start-Sleep -Milliseconds 100 }
        $p.Refresh(); $used = ($p.TotalProcessorTime.TotalMilliseconds - $cpu) / ($clock.Elapsed.TotalMilliseconds - $from) * 100
        $text = 'cpu_core_pct={0:n2} private_mb={1:n1} threads={2}' -f $used, ($p.PrivateMemorySize64 / 1MB), $p.Threads.Count
        $total = $p.TotalProcessorTime.TotalMilliseconds; $stop = [Watch]::Times(); $p.Kill(); $p.WaitForExit()
    } else {
        if (-not $p.WaitForExit(60000)) { $p.Kill(); throw "$name did not end" }
        $stop = [Watch]::Times(); $total = $p.TotalProcessorTime.TotalMilliseconds; $text = (Get-Content "$path.txt") -join ' '
    }
    $others = Load $begin $stop $total
    $valid = $touched -eq [Watch]::LastInput() -and $others -lt $Busy
    [pscustomobject]@{ valid = $valid; text = "$text others_pct=$('{0:n1}' -f $others)" }
}
foreach ($kind in $Only -split ',') {
    foreach ($run in 1..$Runs) {
        # The order changes each time, so neither build always comes first.
        $order = @(@('before', $Before), @('after', $After)); if ($run % 2 -eq 0) { $order = $order[1], $order[0] }
        foreach ($build in $order) {
            do {
                Wait-Quiet
                $r = Measure-Run $build[1] $kind "$($build[0])-$kind-$run"
                $state = if ($r.valid) { 'ok' } else { 'disturbed' }
                Add-Content (Join-Path $Out 'compare.csv') "$($build[0]),$kind,$run,$state,$($r.text)" -Encoding ascii
            } until ($r.valid)
        }
    }
}
