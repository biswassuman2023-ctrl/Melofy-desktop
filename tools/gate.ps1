# Measures the numbers of the framework gate, five runs each, and writes one line per run.
# Needs a computer that does nothing else. Silent. About 20 minutes.
#
#   gate.ps1 -Exe <melofy-window.exe> -Songs <folder> -Out <folder> [-Runs 5] [-Only idle,frames,...]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Songs, [Parameter(Mandatory)][string]$Out,
    [int]$Runs = 5, [string]$Only = '')
$ErrorActionPreference = 'Stop'
$measure = Join-Path $PSScriptRoot 'measure.ps1'
$base = "--songs `"$Songs`" --volume 0"
$names = @($Only -split ',' | Where-Object { $_ })
New-Item -ItemType Directory -Force $Out | Out-Null
$file = Join-Path $Out 'gate.csv'
function Wanted($name) { -not $names.Count -or $names -contains $name }
function Note($name, $run, $text) {
    $line = "$name,$run,$text"
    Write-Output $line
    Add-Content -Path $file -Value $line -Encoding UTF8
}
# Processor time of the whole computer, to tell how busy other programs were during a run.
Add-Type -Namespace Melofy -Name Computer -MemberDefinition '[DllImport("kernel32.dll")] public static extern bool GetSystemTimes(out long idle, out long kernel, out long user);'
function Busy { $i = 0L; $k = 0L; $u = 0L; [void][Melofy.Computer]::GetSystemTimes([ref]$i, [ref]$k, [ref]$u); , @(($k + $u - $i), ($k + $u)) }
# Share of all cores that others used, in per cent. Kernel time includes idle time.
function Others($before, $ownMs) {
    $after = Busy
    '{0:n1}' -f (100 * ($after[0] - $before[0] - $ownMs * 10000) / ($after[1] - $before[1]))
}
# The window reports about itself and ends.
function Ask($name, $run, $arguments) {
    $answer = Join-Path $Out "$name-$run.txt"
    $busy = Busy
    $p = Start-Process -FilePath $Exe -ArgumentList "$base $arguments" -PassThru -RedirectStandardOutput $answer
    $null = $p.Handle # keeps the times readable after the end
    if (-not $p.WaitForExit(180000)) { $p.Kill(); throw "$name did not end" }
    Note $name $run (((Get-Content $answer) -join ' ') + " others_pct=$(Others $busy $p.TotalProcessorTime.TotalMilliseconds)")
}
# Another program looks at the window from outside.
function Watch($name, $run, $seconds, $arguments) {
    $busy = Busy
    $r = & $measure -Exe $Exe -Label "$name-$run" -Out $Out -Seconds $seconds -Arguments "$base $arguments"
    $samples = Import-Csv (Get-ChildItem $Out -Filter "$name-$run-*-samples.csv" | Sort-Object Name | Select-Object -Last 1).FullName
    # The first seconds belong to the start.
    $cpu = ($samples | Where-Object { [double]$_.t -ge 6 } | ForEach-Object { [double]$_.cpu_core_pct } | Measure-Object -Average).Average
    Note $name $run ("shown_ms={0} private_mb={1} ws_mb={2} cpu_core_pct={3:n2} threads={4} gpu_dedicated_mb={5} others_pct={6}" -f `
        $r.startup_ms, $r.private_mb, $r.ws_mb, $cpu, $r.threads, $r.gpu_dedicated_mb, (Others $busy ($cpu * 10 * $seconds)))
}
foreach ($run in 1..$Runs) {
    if (Wanted 'start') { Ask 'start' $run "--frames `"$Out\start-$run.csv`" --seconds 0.1" }
    if (Wanted 'idle') { Watch 'idle' $run 66 '--scene songs --cover-side 1000' }
    if (Wanted 'still') { Ask 'still' $run "--scene songs --frames `"$Out\still-$run.csv`" --seconds 30" }
    if (Wanted 'playing') { Watch 'playing' $run 36 '--scene albums --play' }
    if (Wanted 'atmosphere') { Watch 'atmosphere' $run 36 '--scene lyrics-line --play --atmosphere-fps 30' }
    if (Wanted 'lyrics') { Watch 'lyrics' $run 36 '--scene lyrics --play' }
    if (Wanted 'scroll') { Ask 'scroll' $run "--scroll --frames `"$Out\scroll-$run.csv`" --seconds 15" }
    if (Wanted 'words') { Ask 'words' $run "--scene lyrics --play --frames `"$Out\words-$run.csv`" --seconds 15" }
}
if (Wanted 'cycles') { foreach ($run in 1..$Runs) { Ask 'cycles' $run '--cycles 100' } }
