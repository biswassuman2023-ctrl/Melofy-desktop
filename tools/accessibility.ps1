# Reads the window through Windows UI Automation, the interface Narrator uses. It does not run
# Narrator itself. Silent; the window is open for a few seconds.
#
#   accessibility.ps1 -Exe <melofy-window.exe> -Songs <folder> [-Scene songs] [-Tree]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Songs, [string]$Scene = 'songs', [switch]$Tree)
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$A = [System.Windows.Automation.AutomationElement]
$p = Start-Process -FilePath $Exe -ArgumentList "--songs `"$Songs`" --volume 0 --play --scene $Scene" -PassThru
try {
    $window = $null
    $by = New-Object System.Windows.Automation.PropertyCondition($A::ProcessIdProperty, $p.Id)
    foreach ($i in 1..50) {
        Start-Sleep -Milliseconds 200
        # The program also owns invisible helper windows, which have no name.
        $window = $A::RootElement.FindAll('Children', $by) | Where-Object { $_.Current.Name } | Select-Object -First 1
        if ($window) { break }
    }
    if (-not $window) { Write-Output 'no window'; return }
    Start-Sleep -Milliseconds 1500
    # The first question switches the tree on; ask again until it is there.
    foreach ($i in 1..20) {
        $all = $window.FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition)
        if ($all.Count -gt 12) { break }
        Start-Sleep -Milliseconds 250
    }
    Write-Output "window '$($window.Current.Name)', $($all.Count) elements"
    $nameless = 0
    foreach ($e in $all) {
        $c = $e.Current
        $type = $c.ControlType.ProgrammaticName -replace 'ControlType\.', ''
        $more = ''
        $v = $null
        if ($e.TryGetCurrentPattern([System.Windows.Automation.RangeValuePattern]::Pattern, [ref]$v)) { $more += " value=$($v.Current.Value) of $($v.Current.Minimum)-$($v.Current.Maximum)" }
        if ($e.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern, [ref]$v)) { $more += " text='$($v.Current.Value)'" }
        if ($e.TryGetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern, [ref]$v)) { $more += " toggle=$($v.Current.ToggleState)" }
        if ($e.TryGetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern, [ref]$v)) { $more += " selected=$($v.Current.IsSelected)" }
        if ($e.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern, [ref]$v)) { $more += ' can-press' }
        # Position and size of a set: added to UI Automation later, so the .NET names are missing.
        foreach ($pair in @(@(30152, 'position'), @(30153, 'size'))) {
            $property = [System.Windows.Automation.AutomationProperty]::LookupById($pair[0])
            if ($property) { $value = $e.GetCurrentPropertyValue($property, $true); if ($value -is [int]) { $more += " $($pair[1])=$value" } }
        }
        if (-not $c.Name -and $type -in 'Button', 'Slider', 'ListItem', 'TabItem', 'CheckBox', 'Edit') { $nameless++; $more += ' NO NAME' }
        if ($c.HasKeyboardFocus) { $more += ' focus' }
        if ($Tree -or $type -ne 'Text') { Write-Output ("  {0,-10} {1}{2}" -f $type, $c.Name, $more) }
    }
    Write-Output "controls without a name: $nameless"
} finally {
    if (-not $p.HasExited) { [void]$p.CloseMainWindow(); if (-not $p.WaitForExit(3000)) { $p.Kill() } }
}
