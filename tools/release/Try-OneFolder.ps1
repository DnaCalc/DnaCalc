<#
DNA Calc's installer puts DNA Calc, its IDE, CalcVBA and CalcDb into one folder (docs/plan/ONE_FOLDER.md). Here it meets what can be
installed before it. For a Windows machine without DNA Calc, such as one of GitHub's: it removes the installed one.

  .\Try-OneFolder.ps1 -StandIns folder -Before published.msi

-StandIns is what stand-ins/make.sh made: small programs that say their version, in installers with the real folders and identities.
The IDE alone has newer files than DNA Calc's. Where Windows Installer passed over a file that is newer on the disk, and the removal
of the old installation then took it away, files of DNA Calc would be missing.
#>
param(
    [Parameter(Mandatory = $true)][string]$StandIns,
    [Parameter(Mandatory = $true)][string]$Before
)
. (Join-Path $PSScriptRoot 'Installer-Tools.ps1')
$old = $folder
$folder = Join-Path $env:LOCALAPPDATA 'Programs\DnaCalc'
$StandIns = (Resolve-Path $StandIns).Path
$Before = (Resolve-Path $Before).Path
$calc, $compares, $alone = 'dna-calc', 'dna-calc-compares', 'ide-alone' | ForEach-Object { Join-Path $StandIns "$_.msi" }
$menu = [Environment]::GetFolderPath('Programs')

function Get-Key([string]$name) { (Get-ItemProperty "HKCU:\Software\DNA Calc\$name" -ErrorAction SilentlyContinue).InstallDir }
function Get-Target([string]$name) {
    $link = Join-Path $menu "$name.lnk"
    if (Test-Path $link) { (New-Object -ComObject WScript.Shell).CreateShortcut($link).TargetPath }
}
function Get-All {
    @(Get-ChildItem $folder -Recurse -File -ErrorAction SilentlyContinue | Sort-Object FullName | ForEach-Object { "$($_.FullName) $((Get-FileHash $_.FullName).Hash)" }) +
    "DNA Calc: $(Get-Installed)" + "IDE: $(Get-Installed 'DNA Calc IDE')" + "keys: $(Get-Key 'DNA Calc') $(Get-Key 'IDE')" +
    "menu: $(Get-Target 'DNA Calc') $(Get-Target 'DNA Calc IDE')"
}
function Assert-Same([string]$what, $is, $wanted) {
    if ("$is" -ne "$wanted") { throw "$what`: '$is', not '$wanted'" }
}

# All of DNA Calc's installer is there, and nothing else.
function Assert-Calc {
    Assert-Same 'the files' (Get-Hashes $folder) $held
    Assert-Same 'DNA Calc in the list' @(Get-Installed).Count 1
    Assert-Same 'the IDE in the list' @(Get-Installed 'DNA Calc IDE').Count 0
    Assert-Same "DNA Calc's key" (Get-Key 'DNA Calc') "$folder\"
    Assert-Same "the IDE's key" (Get-Key 'IDE') "$folder\IDE\"
    Assert-Same 'DNA Calc in the Start menu' (Get-Target 'DNA Calc') "$folder\dna-calc-desktop.exe"
    Assert-Same 'the IDE in the Start menu' (Get-Target 'DNA Calc IDE') "$folder\IDE\CalcIDE.Loader.exe"
    foreach ($program in 'IDE\CalcIDE.exe', 'IDE\CalcIDE.Loader.exe', 'CalcVBA\calcvba-service.exe', 'CalcVBA\calcvba-cli.exe') {
        $name = Split-Path $program -Leaf
        Assert-Same $program (& (Join-Path $folder $program)) "$name 1.0.0.0"
    }
}
# Nothing of either is left.
function Assert-Nothing {
    Assert-Same 'the files' (Get-ChildItem $folder -Recurse -ErrorAction SilentlyContinue) ''
    Assert-Same 'the folder' (Test-Path $folder) $false
    Assert-Same 'the keys' "$(Get-Key 'DNA Calc')$(Get-Key 'IDE')" ''
    Assert-Same 'the Start menu' "$(Get-Target 'DNA Calc')$(Get-Target 'DNA Calc IDE')" ''
}
function Remove-All {
    if (@(Get-Installed).Count) { Invoke-Installer '/x' $calc }
    if (@(Get-Installed 'DNA Calc IDE').Count) { Invoke-Installer '/x' $alone }
}

if (@(Get-Installed).Count) { throw 'DNA Calc is installed here already.' }
$held = Get-Held $calc
Check 'DNA Calc alone' { Invoke-Installer '/i' $calc; Assert-Calc }
Check 'it can be removed' { Invoke-Installer '/x' $calc; Assert-Nothing }
Check 'the IDE alone, with newer files' {
    Invoke-Installer '/i' $alone
    Assert-Same 'its program' (& (Join-Path $folder 'IDE\CalcIDE.exe')) 'CalcIDE.exe 9.9.9.9'
    Assert-Same "the IDE's key" (Get-Key 'IDE') "$folder\IDE\"
}
# Somebody changed a file without a version, which Windows Installer then keeps too.
Set-Content (Join-Path $folder 'IDE\text.txt') 'changed by hand'
$was = Get-All
Check 'DNA Calc over it, which fails near its end: the IDE is as it was' {
    $code = 0
    try { Invoke-Installer '/i' (New-Failing $calc) } catch { $code = [int]([regex]::Match("$_", 'ended with (\d+)').Groups[1].Value) }
    Assert-Same 'msiexec' $code 1603
    if ((Get-Content (Join-Path $work 'msi.log') -Raw) -notmatch 'FailsHere') { throw 'it failed before it had begun' }
    $changed = Compare-Object $was (Get-All)
    if ($changed) { throw ($changed | Out-String -Width 300) }
}
Check 'DNA Calc over it: every file, the key and the Start menu are DNA Calc''s' { Invoke-Installer '/i' $calc; Assert-Calc }
Check 'the published 0.3.0 over that is refused' {
    $code = 0
    try { Invoke-Installer '/i' $Before } catch { $code = [int]([regex]::Match("$_", 'ended with (\d+)').Groups[1].Value) }
    Assert-Same 'msiexec' $code 1603
    Assert-Calc
}
Check 'it can be removed' { Invoke-Installer '/x' $calc; Assert-Nothing }
Check 'DNA Calc over the published 0.3.0: nothing is left in the old folder' {
    Invoke-Installer '/i' $Before
    Invoke-Installer '/i' $calc
    Assert-Calc
    Assert-Same 'the old folder' (Test-Path $old) $false
    $open = (Get-ItemProperty 'HKCU:\Software\Classes\DnaCalc.Workbook\shell\open\command').'(default)'
    Assert-Same 'what opens workbooks' $open "`"$folder\dna-calc-desktop.exe`" --open `"%1`""
}
try { Remove-All } catch { Write-Host "$_" }
Check 'DNA Calc over the published 0.3.0 and the IDE alone, both there: it takes the place of both' {
    Invoke-Installer '/i' $Before
    Invoke-Installer '/i' $alone
    Assert-Same 'both in the list' "$(@(Get-Installed).Count) $(@(Get-Installed 'DNA Calc IDE').Count)" '1 1'
    Invoke-Installer '/i' $calc
    Assert-Calc
    Assert-Same 'the old folder' (Test-Path $old) $false
}
try { Remove-All } catch { Write-Host "$_" }
# CalcVBA's service runs on for 15 minutes after the IDE is closed. Another program without a window stands in for it.
foreach ($ui in '/qn', '/qb!') {
    Check "DNA Calc over the IDE alone while CalcVBA's service runs ($ui)" {
        Invoke-Installer '/i' $alone
        $service = Join-Path $folder 'CalcVBA\calcvba-service.exe'
        Copy-Item (Join-Path $env:SystemRoot 'System32\PING.EXE') $service -Force
        $run = Start-Process $service '-n 600 127.0.0.1' -WindowStyle Hidden -PassThru
        try {
            Start-Sleep 2
            if ($run.HasExited) { throw 'the stand-in for the service ended by itself' }
            $log = Join-Path $work 'busy.log'
            $msi = Start-Process msiexec "/i `"$calc`" $ui /norestart /l*v `"$log`"" -PassThru
            $ended = $msi.WaitForExit(120000)
            if (-not $ended) { Stop-Process -Id $msi.Id -Force }
            Write-Host "INSTALLER note    $ui ended: $ended, code $($msi.ExitCode), the service still runs: $(-not $run.HasExited)"
            Get-Content $log | Select-String 'in use|RESTART|Restart Manager|reboot|PendingFile|calcvba-service' | Select-Object -First 25 | ForEach-Object { Write-Host "    $_" }
            Get-ChildItem (Join-Path $folder 'CalcVBA') | ForEach-Object { Write-Host "    $($_.Name) $($_.Length)" }
            # With a window Windows Installer asks: close the program, or start the computer again later. Nobody is here to answer.
            if ($ui -ne '/qn') { Assert-Same 'it asks' $ended $false; return }
            if (-not $ended) { throw 'the installer waits' }
            Assert-Calc
        } finally { if (-not $run.HasExited) { Stop-Process -Id $run.Id -Force } }
    }
    try { Remove-All } catch { Write-Host "$_" }
}

# Not a check: whether the installer needs REINSTALLMODE for this. On 1 January 2027 it did not.
try {
    Invoke-Installer '/i' $alone
    Invoke-Installer '/i' $compares
    $lost = Compare-Object ($held -split "`n") ((Get-Hashes $folder) -split "`n") | ForEach-Object { "$($_.SideIndicator) $($_.InputObject)" }
    Write-Host "INSTALLER note    without REINSTALLMODE $(@($lost).Count) lines differ: $($lost -join "`n")"
    Write-Host "INSTALLER note    and the IDE's key would be '$(Get-Key 'IDE')'"
    Remove-All
} catch { Write-Host "INSTALLER note    the trial without REINSTALLMODE: $_" }
Write-Host "INSTALLER RESULT $(if ($script:failed) { "failed: $script:failed" } else { 'passed' })"
exit $script:failed
