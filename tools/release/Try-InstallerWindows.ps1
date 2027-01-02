<#
Presses through the windows of DNA Calc's installer (deploy/windows/screens/screens.wxs) as a person would, and takes a picture of each.
For a Windows machine without DNA Calc, such as one of GitHub's: it installs and removes stand-ins.

  .\Try-InstallerWindows.ps1 -StandIns folder -Before published.msi -Pictures folder
#>
param(
    [Parameter(Mandatory = $true)][string]$StandIns,
    [Parameter(Mandatory = $true)][string]$Before,
    [Parameter(Mandatory = $true)][string]$Pictures
)
. (Join-Path $PSScriptRoot 'Installer-Tools.ps1')
. (Join-Path $PSScriptRoot 'Screen-Tools.ps1')
Add-Type -Namespace Seen -Name Place -MemberDefinition @'
public struct Box { public int Left, Top, Right, Bottom; }
[DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr window, int what, out Box box, int size);
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
'@
$folder = Join-Path $env:LOCALAPPDATA 'Programs\DnaCalc'
$Pictures = (Resolve-Path $Pictures).Path
$Before = (Resolve-Path $Before).Path
$calc, $alone = 'dna-calc', 'ide-alone' | ForEach-Object { Join-Path (Resolve-Path $StandIns).Path "$_.msi" }

function Start-Calc([string]$file = $calc) {
    Start-Process msiexec "/i `"$file`" /norestart /l*v `"$(Join-Path $work 'msi.log')`"" -PassThru
}
# Waits for the window that shows this text, and takes its picture.
function Wait-Window([string]$text, [string]$name) {
    for ($until = (Get-Date).AddSeconds(60); (Get-Date) -lt $until; Start-Sleep -Milliseconds 100) {
        foreach ($top in [Seen.Native]::Top() | Where-Object Class -match '^MsiDialog|^#32770') {
            $inside = [Seen.Native]::Inside($top.Handle)
            if (-not ($inside | Where-Object Text -eq $text)) { continue }
            if ($name) {
                [void][Seen.Place]::SetForegroundWindow($top.Handle)
                Start-Sleep -Milliseconds 400
                $box = New-Object Seen.Place+Box
                [void][Seen.Place]::DwmGetWindowAttribute($top.Handle, 9, [ref]$box, 16)
                $picture = New-Object Drawing.Bitmap ($box.Right - $box.Left), ($box.Bottom - $box.Top)
                $draw = [Drawing.Graphics]::FromImage($picture)
                $draw.CopyFromScreen($box.Left, $box.Top, 0, 0, $picture.Size)
                $picture.Save((Join-Path $Pictures "$name.png"))
                $draw.Dispose(); $picture.Dispose()
            }
            return $top
        }
    }
    Save-Picture "missing-$([DateTime]::Now.ToString('HHmmss'))"
    throw "no window says '$text'. There are: $(([Seen.Native]::Top() | ForEach-Object { "$($_.Class) '$($_.Text)': $(([Seen.Native]::Inside($_.Handle)).Text -join ' | ')" }) -join "`n")`n$(Get-Content (Join-Path $work 'msi.log') -Tail 30 | Out-String)"
}
function Push($window, [string]$button) {
    $one = [Seen.Native]::Inside($window.Handle) | Where-Object { $_.Class -eq 'Button' -and $_.Text -eq $button } | Select-Object -First 1
    if (-not $one) { throw "no button $button" }
    [Seen.Native]::Press($one.Handle)
}
function Assert-Shows($window, [string]$like) {
    if (-not ([Seen.Native]::Inside($window.Handle) | Where-Object Text -like $like)) { throw "it does not say '$like': $(([Seen.Native]::Inside($window.Handle)).Text -join ' | ')" }
}
function Assert-Code($run, [int]$wanted) {
    Wait-End $run 'msiexec'
    if ($run.ExitCode -ne $wanted) { throw "msiexec ended with $($run.ExitCode), not $wanted`n$(Get-Failure (Join-Path $work 'msi.log'))" }
}
function Clear-Up {
    Get-Process msiexec -ErrorAction SilentlyContinue | Where-Object MainWindowHandle -ne 0 | Stop-Process -Force
    try {
        if (@(Get-Installed).Count) { Invoke-Installer '/x' $(if (Test-Path $folder\dna-calc-desktop.exe) { $calc } else { $Before }) }
        if (@(Get-Installed 'DNA Calc IDE').Count) { Invoke-Installer '/x' $alone }
    } catch { Write-Host "$_" }
}

if (@(Get-Installed).Count) { throw 'DNA Calc is installed here already.' }
Check 'the first window, and Cancel changes nothing' {
    $run = Start-Calc
    $window = Wait-Window 'Install' '1-first'
    Assert-Shows $window '*DNA Calc IDE comes with it*'
    Assert-Shows $window '*AppData\Local\Programs\DnaCalc*'
    Push $window 'Cancel'
    Push (Wait-Window 'Stopped' '7-stopped') 'Close'
    Assert-Code $run 1602
    if (Test-Path $folder) { throw 'it left a folder' }
}
Check 'Install, and the program starts at the end' {
    $run = Start-Calc
    Push (Wait-Window 'Install') 'Install'
    try { [void](Wait-Window 'Installing' '2-installing') } catch { Write-Host 'INSTALLER note    it was too fast for a picture' }
    Push (Wait-Window 'Installed' '3-done') 'Finish'
    Assert-Code $run 0
    if (-not (Test-Path $folder\dna-calc-desktop.exe)) { throw 'not installed' }
    $log = Get-Content (Join-Path $work 'msi.log') -Raw
    if ($log -notmatch 'Doing action: StartProgram') { throw 'it did not start the program' }
}
Check 'started again: Repair, and no second start when the box is cleared' {
    Remove-Item $folder\README.txt
    $run = Start-Calc
    Push (Wait-Window 'Repair' '4-installed-already') 'Repair'
    $window = Wait-Window 'Installed'
    Push $window 'Start DNA Calc now'
    Start-Sleep 1
    Push $window 'Finish'
    Assert-Code $run 0
    if (-not (Test-Path $folder\README.txt)) { throw 'the file is not back' }
    if ((Get-Content (Join-Path $work 'msi.log') -Raw) -match 'Doing action: StartProgram') { throw 'it started the program' }
}
Check 'started again: Uninstall' {
    $run = Start-Calc
    Push (Wait-Window 'Repair') 'Uninstall'
    Push (Wait-Window 'Uninstalled' '8-uninstalled') 'Finish'
    Assert-Code $run 0
    if (Test-Path $folder) { throw 'the folder is still there' }
}
Clear-Up
Check "over the published 0.3.0 and the IDE alone, while CalcVBA's service runs" {
    Invoke-Installer '/i' $Before
    Invoke-Installer '/i' $alone
    $service = Join-Path $folder 'CalcVBA\calcvba-service.exe'
    Copy-Item (Join-Path $env:SystemRoot 'System32\PING.EXE') $service -Force
    $busy = Start-Process $service '-n 600 127.0.0.1' -WindowStyle Hidden -PassThru
    try {
        $run = Start-Calc
        $window = Wait-Window 'Install' '5-takes-the-place'
        Assert-Shows $window '*and of the DNA Calc IDE that was installed by itself*'
        Push $window 'Install'
        Push (Wait-Window 'Still open' '6-still-open') 'Close them'
        Push (Wait-Window 'Installed') 'Finish'
        Assert-Code $run 0
        if (-not $busy.HasExited) { throw 'the service still runs' }
        $left = "$(@(Get-Installed).Count) $(@(Get-Installed 'DNA Calc IDE').Count)"
        if ($left -ne '1 0') { throw "installed: $left" }
        $said = & $service
        if ($said -ne 'calcvba-service.exe 1.0.0.0') { throw "the service is '$said'" }
    } finally { if (-not $busy.HasExited) { Stop-Process -Id $busy.Id -Force } }
}
Clear-Up
Check 'an installation that fails says so' {
    $run = Start-Calc (New-Failing $calc)
    Push (Wait-Window 'Install') 'Install'
    for ($until = (Get-Date).AddSeconds(60); (Get-Date) -lt $until; Start-Sleep -Milliseconds 300) {
        # Windows Installer first says what failed, in a box of its own.
        $box = [Seen.Native]::Top() | Where-Object { [Seen.Native]::Inside($_.Handle).Text -contains 'OK' } | Select-Object -First 1
        if ($box) { Save-Picture 'failed-box'; Push $box 'OK' }
        if ([Seen.Native]::Top() | Where-Object { [Seen.Native]::Inside($_.Handle).Text -contains 'Not installed' }) { break }
    }
    Push (Wait-Window 'Not installed' '9-not-installed') 'Close'
    Assert-Code $run 1603
}
Clear-Up
Write-Host "INSTALLER RESULT $(if ($script:failed) { "failed: $script:failed" } else { 'passed' })"
exit $script:failed
