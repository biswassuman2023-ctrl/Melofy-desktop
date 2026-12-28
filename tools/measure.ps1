# Measures one run of a desktop player: start-up time, then memory, CPU, threads, handles
# and GPU memory once a second. Stops only the process it started.
#
#   measure.ps1 -Exe <player.exe> -Label idle -Out <folder> [-Seconds 60] [-Env @{NAME='value'}]
#
# Reported per run: value just before any working-set trim can happen (t = 12 s) and the
# median of the last 20 s. "Private bytes" is committed memory: trimming cannot lower it.
param(
    [Parameter(Mandatory)][string]$Exe,
    [Parameter(Mandatory)][string]$Label,
    [Parameter(Mandatory)][string]$Out,
    [int]$Seconds = 60,
    [string]$EnvJson = '{}',
    [string]$Arguments = '',
    [switch]$Minimize
)
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices; using System.Text;
public static class Probe {
  [StructLayout(LayoutKind.Sequential)] public struct Mem { public uint cb; public uint Faults; public UIntPtr PeakWS, WS, a, b, c, d, Pagefile, PeakPagefile, Private, PrivateWS; public ulong Shared; }
  [DllImport("psapi.dll", SetLastError=true)] static extern bool GetProcessMemoryInfo(IntPtr h, out Mem m, uint cb);
  public static Mem Read(IntPtr h) { Mem m; if (!GetProcessMemoryInfo(h, out m, (uint)Marshal.SizeOf(typeof(Mem)))) throw new System.ComponentModel.Win32Exception(); return m; }
  delegate bool Cb(IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr w, int how);
  public static void Minimize(uint pid) { EnumWindows((w, l) => { uint p; GetWindowThreadProcessId(w, out p); if (p == pid && IsWindowVisible(w) && GetWindowTextLength(w) > 0) ShowWindow(w, 7); return true; }, IntPtr.Zero); }
  [DllImport("user32.dll")] static extern bool EnumWindows(Cb cb, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint pid);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr w);
  [DllImport("user32.dll")] static extern int GetWindowTextLength(IntPtr w);
  public static bool Shown(uint pid) { bool f = false; EnumWindows((w, l) => { uint p; GetWindowThreadProcessId(w, out p); if (p == pid && IsWindowVisible(w) && GetWindowTextLength(w) > 0) { f = true; return false; } return true; }, IntPtr.Zero); return f; }
}
'@
function Get-Median($v) { $s = @($v | Sort-Object); if (-not $s.Count) { return $null }; $s[[int][math]::Floor(($s.Count - 1) / 2)] }

$info = New-Object System.Diagnostics.ProcessStartInfo $Exe, $Arguments
$info.UseShellExecute = $false
($EnvJson | ConvertFrom-Json).PSObject.Properties | ForEach-Object { $info.EnvironmentVariables[$_.Name] = [string]$_.Value }
$cores = [Environment]::ProcessorCount
$clock = [Diagnostics.Stopwatch]::StartNew()
$p = [Diagnostics.Process]::Start($info)
$handle = $p.Handle
try {
    while (-not [Probe]::Shown([uint32]$p.Id)) {
        if ($p.HasExited) { throw "exited with code $($p.ExitCode) before showing a window" }
        if ($clock.Elapsed.TotalSeconds -gt 30) { throw 'no window within 30 s' }
        Start-Sleep -Milliseconds 5
    }
    $startup = $clock.ElapsedMilliseconds
    if ($Minimize) { Start-Sleep -Seconds 8; [Probe]::Minimize([uint32]$p.Id) }
    $rows = New-Object System.Collections.Generic.List[object]
    $lastCpu = $p.TotalProcessorTime.TotalMilliseconds; $lastAt = $clock.ElapsedMilliseconds
    while ($clock.Elapsed.TotalSeconds -lt $Seconds) {
        Start-Sleep -Milliseconds 1000
        $p.Refresh()
        if ($p.HasExited) { throw "exited with code $($p.ExitCode)" }
        $m = [Probe]::Read($handle); $cpu = $p.TotalProcessorTime.TotalMilliseconds; $at = $clock.ElapsedMilliseconds
        $rows.Add([pscustomobject]@{
            t = [math]::Round($at / 1000, 1)
            private_mb = [math]::Round($m.Private.ToUInt64() / 1MB, 1); ws_mb = [math]::Round($m.WS.ToUInt64() / 1MB, 1)
            private_ws_mb = [math]::Round($m.PrivateWS.ToUInt64() / 1MB, 1)
            cpu_core_pct = [math]::Round(100 * ($cpu - $lastCpu) / ($at - $lastAt), 2)
            threads = $p.Threads.Count; handles = $p.HandleCount })
        $lastCpu = $cpu; $lastAt = $at
    }
    $gpu = 0; $shared = 0
    try {
        foreach ($s in (Get-Counter "\GPU Process Memory(pid_$($p.Id)_*)\Dedicated Usage", "\GPU Process Memory(pid_$($p.Id)_*)\Shared Usage").CounterSamples) {
            if ($s.Path -like '*dedicated*') { $gpu += $s.CookedValue } else { $shared += $s.CookedValue }
        }
    } catch { $gpu = $null; $shared = $null }
    $kids = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($p.Id)").Count
    $end = @($rows | Where-Object { $_.t -ge $Seconds - 20 })
    $early = @($rows | Where-Object { $_.t -ge 12 })[0]
    $result = [pscustomobject]@{
        label = $Label; startup_ms = $startup
        early_private_mb = $early.private_mb; early_ws_mb = $early.ws_mb; early_private_ws_mb = $early.private_ws_mb
        private_mb = Get-Median $end.private_mb; ws_mb = Get-Median $end.ws_mb; private_ws_mb = Get-Median $end.private_ws_mb
        peak_ws_mb = [math]::Round([Probe]::Read($handle).PeakWS.ToUInt64() / 1MB, 1)
        cpu_core_pct = [math]::Round(($end.cpu_core_pct | Measure-Object -Average).Average, 2)
        cpu_total_pct = [math]::Round(($end.cpu_core_pct | Measure-Object -Average).Average / $cores, 2)
        threads = Get-Median $end.threads; handles = Get-Median $end.handles; child_processes = $kids
        gpu_dedicated_mb = if ($null -ne $gpu) { [math]::Round($gpu / 1MB, 1) }; gpu_shared_mb = if ($null -ne $shared) { [math]::Round($shared / 1MB, 1) }
    }
    New-Item -ItemType Directory -Force $Out | Out-Null
    $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
    $rows | Export-Csv (Join-Path $Out "$Label-$stamp-samples.csv") -NoTypeInformation -Encoding UTF8
    $all = Join-Path $Out 'summary.csv'
    $result | Export-Csv $all -NoTypeInformation -Encoding UTF8 -Append
    $result
} finally {
    if (-not $p.HasExited) { $null = $p.CloseMainWindow(); if (-not $p.WaitForExit(4000)) { $p.Kill(); $p.WaitForExit() } }
}
