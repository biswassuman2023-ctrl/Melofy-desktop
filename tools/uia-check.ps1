<#
Fails unless a program offers the given controls to screen readers.

  powershell -File tools\uia-check.ps1 -Pid 1234 -Expect "Button:Play|Slider:Position|TabItem:Albums"

Each part is Role:Name, with * and ? allowed in both. Exit code 0: all found.
1: something is missing, or a control that takes the focus has no name. 2: no window.
#>
param(
    [Parameter(Mandatory)][Alias('Pid')][int]$ProcessId,
    # One text with | between the parts, because -File cannot pass lists.
    [Parameter(Mandatory)][string]$Expect,
    [switch]$AllowNameless
)
try {
    $nodes = @(& "$PSScriptRoot\uia-tree.ps1" -ProcessId $ProcessId -PassThru)
} catch {
    Write-Output "ERROR  $_"
    exit 2
}
$failed = 0
foreach ($part in $Expect.Split('|')) {
    $role, $name = $part.Trim().Split([char[]]':', 2)
    $found = @($nodes | Where-Object { $_.Role -like $role -and $_.Name -like $name })
    if ($found.Count) { Write-Output "ok       $part ($($found.Count))" }
    else { Write-Output "MISSING  $part"; $failed++ }
}
if (-not $AllowNameless) {
    foreach ($node in $nodes | Where-Object { $_.Focusable -and -not $_.Name -and $_.Depth -gt 0 }) {
        Write-Output "NAMELESS $($node.Role) at $($node.Box)"
        $failed++
    }
}
Write-Output "$($nodes.Count) elements, $failed problems"
exit [int]($failed -gt 0)
