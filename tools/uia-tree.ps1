<#
Prints the UI Automation tree of a program's windows, in the "control view" that
Narrator walks through. Reads only; takes no focus and presses nothing.

  powershell -File tools\uia-tree.ps1 -Pid 1234 [-MaxDepth 30] [-MaxNodes 2000] [-PassThru]

-PassThru returns objects instead of text, for uia-check.ps1.
#>
param(
    # $Pid itself is reserved by PowerShell, hence the alias.
    [Parameter(Mandatory)][Alias('Pid')][int]$ProcessId,
    [int]$MaxDepth = 30,
    [int]$MaxNodes = 2000,
    [switch]$PassThru
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, WindowsBase

$Element = [System.Windows.Automation.AutomationElement]
$Walker = [System.Windows.Automation.TreeWalker]::ControlViewWalker
$script:count = 0

function Get-Prop($node, $property) {
    if ($null -eq $property) { return $null }
    $value = $node.GetCurrentPropertyValue($property, $true)
    if ($value -eq $Element::NotSupported) { return $null }
    $value
}

function Get-PatternOrNull($node, $pattern) {
    $found = $null
    if ($node.TryGetCurrentPattern($pattern, [ref]$found)) { $found } else { $null }
}

function Read-Node($node, [int]$depth) {
    $script:count++
    $info = $node.Current
    $value = Get-PatternOrNull $node ([System.Windows.Automation.ValuePattern]::Pattern)
    $range = Get-PatternOrNull $node ([System.Windows.Automation.RangeValuePattern]::Pattern)
    $toggle = Get-PatternOrNull $node ([System.Windows.Automation.TogglePattern]::Pattern)
    $selection = Get-PatternOrNull $node ([System.Windows.Automation.SelectionItemPattern]::Pattern)
    $expand = Get-PatternOrNull $node ([System.Windows.Automation.ExpandCollapsePattern]::Pattern)
    $content = $null
    if ($value) { $content = $value.Current.Value } elseif ($range) { $content = $range.Current.Value }
    $box = $info.BoundingRectangle
    [pscustomobject]@{
        Depth     = $depth
        Role      = $info.ControlType.ProgrammaticName -replace '^ControlType\.', ''
        Name      = $info.Name
        Help      = $info.HelpText
        Value     = $content
        Toggle    = $(if ($toggle) { "$($toggle.Current.ToggleState)" })
        Selected  = $(if ($selection) { $selection.Current.IsSelected })
        Expanded  = $(if ($expand) { "$($expand.Current.ExpandCollapseState)" })
        # Known to .NET since 4.8; empty on older versions.
        Position  = Get-Prop $node $Element::PositionInSetProperty
        SetSize   = Get-Prop $node $Element::SizeOfSetProperty
        Enabled   = $info.IsEnabled
        Focusable = $info.IsKeyboardFocusable
        Focused   = $info.HasKeyboardFocus
        Offscreen = $info.IsOffscreen
        Box       = if ($box.IsEmpty) { '' } else { '{0:0},{1:0} {2:0}x{3:0}' -f $box.X, $box.Y, $box.Width, $box.Height }
    }
    if ($depth -ge $MaxDepth) { return }
    $child = $Walker.GetFirstChild($node)
    while ($null -ne $child -and $script:count -lt $MaxNodes) {
        # Elements may vanish while we read them.
        try { Read-Node $child ($depth + 1) } catch [System.Windows.Automation.ElementNotAvailableException] { }
        try { $child = $Walker.GetNextSibling($child) } catch [System.Windows.Automation.ElementNotAvailableException] { $child = $null }
    }
}

function Format-Node($n) {
    $parts = @(('  ' * $n.Depth) + $n.Role, "`"$($n.Name)`"")
    if ($null -ne $n.Value -and "$($n.Value)" -ne '') { $parts += "value=`"$($n.Value)`"" }
    if ($n.Help) { $parts += "help=`"$($n.Help)`"" }
    if ($n.Toggle) { $parts += "toggle=$($n.Toggle)" }
    if ($null -ne $n.Selected) { $parts += "selected=$($n.Selected)" }
    if ($n.Expanded) { $parts += "expand=$($n.Expanded)" }
    if ($n.Position -gt 0 -or $n.SetSize -gt 0) { $parts += "position=$($n.Position)/$($n.SetSize)" }
    if (-not $n.Enabled) { $parts += 'disabled' }
    if ($n.Focusable) { $parts += 'focusable' }
    if ($n.Focused) { $parts += 'FOCUS' }
    if ($n.Offscreen) { $parts += 'offscreen' }
    ($parts + "[$($n.Box)]") -join ' '
}

$byProcess = New-Object System.Windows.Automation.PropertyCondition($Element::ProcessIdProperty, $ProcessId)
$children = [System.Windows.Automation.TreeScope]::Children
$windows = $Element::RootElement.FindAll($children, $byProcess)
if ($windows.Count -eq 0) { Write-Error "Process $ProcessId has no window." }
# Programs build their tree on the first question, so ask once and wait a moment.
foreach ($window in $windows) { [void]$Walker.GetFirstChild($window) }
Start-Sleep -Milliseconds 400
$nodes = foreach ($window in $windows) { Read-Node $window 0 }
if ($PassThru) { $nodes } else {
    $nodes | ForEach-Object { Format-Node $_ }
    if ($script:count -ge $MaxNodes) { "... stopped after $MaxNodes elements" }
}
