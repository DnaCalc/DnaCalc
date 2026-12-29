<#
Installs a published DNA Calc for this user, tries it and takes it off again. For a Windows machine without DNA Calc, such as
one of GitHub's: it removes the installed one.

  .\Try-Installer.ps1 -Msi new.msi [-Before old.msi] -Script loan.vbs -Book book.xlsx

-Before is installed first and then replaced: by an update that fails near its end, by one that fails while DNA Calc is open, by
one while it is open, and by the ordinary one. Each check prints a line; the exit code is the number of those that failed.
#>
param(
    [Parameter(Mandatory = $true)][string]$Msi,
    [string]$Before,
    [Parameter(Mandatory = $true)][string]$Script,
    [Parameter(Mandatory = $true)][string]$Book
)
. (Join-Path $PSScriptRoot 'Installer-Tools.ps1')

function Start-Open {
    $run = Start-Process $exe -ArgumentList '--app', '--open', "`"$Book`"", '--hidden' -PassThru
    Start-Sleep 10
    if ($run.HasExited) { throw "DNA Calc ended with $($run.ExitCode)" }
    $run
}

$Msi = (Resolve-Path $Msi).Path
$Script = (Resolve-Path $Script).Path
$Book = (Resolve-Path $Book).Path
if (@(Get-Installed).Count) { throw 'DNA Calc is installed here already.' }

if ($Before) {
    $Before = (Resolve-Path $Before).Path
    Check 'the older version installs' { Invoke-Installer '/i' $Before; (Get-Item $exe).VersionInfo.FileVersion }
    $was = Get-State
    $Msi = Get-Changed $Msi
    # Fails as one of its last steps, when the old files are gone and the new ones are there.
    $fails = Join-Path $work 'fails.msi'
    Copy-Item $Msi $fails
    Invoke-Sql $fails "INSERT INTO ``CustomAction`` (``Action``,``Type``,``Source``,``Target``) VALUES ('FailsHere',1058,'TARGETDIR','cmd.exe /c exit 1')",
        "INSERT INTO ``InstallExecuteSequence`` (``Action``,``Sequence``) VALUES ('FailsHere',6590)"
    $held = Get-Held $Msi
    function Assert-Fails {
        $code = 0
        try { Invoke-Installer '/i' $fails } catch { $code = [int]([regex]::Match("$_", 'ended with (\d+)').Groups[1].Value) }
        if ($code -ne 1603) { throw "the update ended with $code" }
        $log = Get-Content (Join-Path $work 'msi.log') -Raw
        if ($log -notmatch 'InstallFiles' -or $log -notmatch 'FailsHere') { throw 'it failed before it had begun' }
        $now = Get-State
        $changed = Compare-Object $was $now
        if ($changed) { throw "not as before:`n$($changed | Out-String -Width 300)" }
    }
    Check 'an update that fails leaves the older version' { Assert-Fails; "$(Invoke-Program '--version')" }
    Check 'and so with DNA Calc open' {
        $run = Start-Open
        try { Assert-Fails; "(it is $(if ($run.HasExited) { 'closed' } else { 'still open' }))" } finally { Stop-Process -Id $run.Id -Force -ErrorAction SilentlyContinue; $run.WaitForExit(20000) | Out-Null }
        "$(Invoke-Program '--version')"
    }
    Check 'an update with DNA Calc open' {
        $run = Start-Open
        $said = ''
        try { Invoke-Installer '/i' $Msi } catch { if ("$_" -notmatch 'ended with 3010') { throw }; $said = 'Windows asks for a restart' }
        $said += "(it is $(if ($run.HasExited) { 'closed' } else { 'still open' }))"
        Stop-Process -Id $run.Id -Force -ErrorAction SilentlyContinue
        $run.WaitForExit(20000) | Out-Null
        if ((Get-Hashes $folder) -ne $held) { throw "its files are not those of the new version $said`n$(Get-Hashes $folder)`n--`n$held" }
        $said
    }
    Check 'the older version is there again' {
        Invoke-Installer '/x' $Msi
        if (Test-Path $folder) { throw "left: $(Get-ChildItem $folder -Recurse)" }
        Invoke-Installer '/i' $Before
        $changed = Compare-Object $was (Get-State)
        if ($changed) { throw ($changed | Out-String -Width 300) }
    }
}
Check 'the version installs, for this user' { Invoke-Installer '/i' $Msi; (Get-Item $exe).VersionInfo.FileVersion }
if ($Before) {
    Check 'its files are those of the new version' {
        if ((Get-Hashes $folder) -ne $held) { throw "$(Get-Hashes $folder)`n--`n$held" }
    }
}
Check 'one DNA Calc is installed' {
    $all = @(Get-Installed)
    if ($all.Count -ne 1) { throw "$($all.Count) are" }
    $all[0]
}
Check 'workbooks can be opened with it' {
    foreach ($ending in '.xlsx', '.xlsm', '.xlsb') {
        $names = (Get-Item "HKCU:\Software\Classes\$ending\OpenWithProgids").Property
        if ($names -notcontains 'DnaCalc.Workbook') { throw "$ending does not name it" }
    }
}
Check 'it opens a workbook in its window' {
    $port = 9333
    $run = Start-Process $exe -ArgumentList '--app', '--open', "`"$Book`"", '--hidden', '--debug-port', $port -PassThru
    try {
        $name = [IO.Path]::GetFileName($Book)
        $shown = ''
        foreach ($second in 1..90) {
            Start-Sleep 1
            if ($run.HasExited) { throw "it ended with $($run.ExitCode)" }
            try {
                $page = @(Invoke-RestMethod "http://127.0.0.1:$port/json" -TimeoutSec 5 | ForEach-Object { $_ }) | Where-Object type -eq 'page'
                $shown = Get-FromPage $page[0].webSocketDebuggerUrl 'document.body.innerText'
            } catch { continue }
            if ($shown -like "*$name*") { break }
        }
        if ($shown -notlike "*$name*") { throw "its page shows no ${name}:`n$shown" }
        "(after $second s)"
    } finally {
        Stop-Process -Id $run.Id -Force -ErrorAction SilentlyContinue
        $run.WaitForExit(20000) | Out-Null
    }
}
Check 'it registers its COM server' { Invoke-Program '--register-com' | Out-Null }
Check 'a script calculates and saves with it' {
    Push-Location $work
    try { $said = @(cscript.exe //nologo $Script 2>&1 | ForEach-Object { "$_".Trim() }) } finally { Pop-Location }
    if ($said -notcontains 'Payment over 240 months: 2,330.33') { throw ($said -join "`n") }
    if (-not (Test-Path (Join-Path $work 'loan.xlsx'))) { throw 'no loan.xlsx' }
}
Check 'the registration goes again' {
    Invoke-Program '--unregister-com' | Out-Null
    if (Test-Path 'HKCU:\Software\Classes\DnaCalc.Application') { throw 'DnaCalc.Application is still there' }
}
Check 'it can be removed' {
    Get-Process dna-calc-desktop -ErrorAction SilentlyContinue | Stop-Process -Force
    Invoke-Installer '/x' $Msi
    if (@(Get-Installed).Count) { throw 'it is still listed' }
    if (Test-Path $exe) { throw 'its program is still there' }
}
Write-Host "INSTALLER RESULT $(if ($script:failed) { "failed: $script:failed" } else { 'passed' })"
exit $script:failed
