<#
Updates a DNA Calc that is open with unsaved changes, and looks whether the new version offers them back. For a Windows machine
without DNA Calc, such as one of GitHub's: it removes the installed one.

  .\Try-OpenUpdate.ps1 -Msi new.msi -Before old.msi -Book book.xlsx -Pictures folder -Way silent|windows

Two DNA Calcs are open, each with a change of its own. The update is silent, or has the installer's own windows, where the script
presses what a person would. Windows Installer waits half a minute for an answer to DNA Calc's question whether to save, and goes on
without one. The DNA Calc stays open then: with the installer's own windows the script presses Save there after the update. It says each window that came, and keeps a picture of the screen.
#>
param(
    [Parameter(Mandatory = $true)][string]$Msi,
    [Parameter(Mandatory = $true)][string]$Before,
    [Parameter(Mandatory = $true)][string]$Book,
    [Parameter(Mandatory = $true)][string]$Pictures,
    [Parameter(Mandatory = $true)][ValidateSet('silent', 'windows')][string]$Way
)
. (Join-Path $PSScriptRoot 'Installer-Tools.ps1')
. (Join-Path $PSScriptRoot 'Screen-Tools.ps1')

function Start-Calc([string[]]$more) {
    Start-Process $exe -ArgumentList (@('--app', '--debug-port', $port) + $more) -PassThru
}

# Installs, and says which windows came meanwhile. In a window of the installer it presses `$press`, else nothing.
function Install-Watched([string]$name, [string[]]$more, [string[]]$press) {
    $log = Join-Path $Pictures "$name.msi.log"
    $run = Start-Process msiexec.exe -ArgumentList (@('/i', "`"$Msi`"", '/norestart', '/l*v', "`"$log`"") + $more) -PassThru
    [void]$run.Handle
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $seen = @{}
    $pressed = @{}
    while (-not $run.HasExited -and $clock.Elapsed.TotalSeconds -lt 120) {
        $ours = @{}
        Get-Process msiexec, dna-calc-desktop -ErrorAction SilentlyContinue | ForEach-Object { $ours[[uint32]$_.Id] = $_.ProcessName }
        foreach ($top in [Seen.Native]::Top() | Where-Object { $ours.ContainsKey($_.Process) }) {
            $inside = @([Seen.Native]::Inside($top.Handle) | Where-Object { $_.Class -in 'Button', 'Static', 'ListBox', 'RichEdit20W' })
            $says = "$($ours[$top.Process]) $($top.Class) '$($top.Text)'" + $(if ($top.Class -ne 'XLMAIN') { " [$(($inside | ForEach-Object Text) -join ' | ')]" })
            if (-not $seen[$says]) {
                $seen[$says] = $true
                Write-Host "INSTALLER window  $([int]$clock.Elapsed.TotalSeconds) s: $says"
                Start-Sleep -Milliseconds 400
                Save-Picture "$name-$($seen.Count)"
            }
            if ($ours[$top.Process] -ne 'msiexec' -or $pressed["$($top.Handle)"]) { continue }
            $button = $inside | Where-Object { $_.Class -eq 'Button' -and ($_.Text -replace '&') -in $press } | Select-Object -First 1
            if ($button) {
                $pressed["$($top.Handle)"] = $true
                Write-Host "INSTALLER window  pressed $($button.Text)"
                [Seen.Native]::Press($button.Handle)
            }
        }
        Start-Sleep -Milliseconds 250
    }
    if (-not $run.HasExited) { Save-Picture "$name-late"; Stop-Process -Id $run.Id -Force; throw 'the installer did not end' }
    if ($run.ExitCode -notin 0, 3010) { throw "msiexec ended with $($run.ExitCode)`n$((Get-Content $log -Tail 40) -join "`n")" }
    "($($run.ExitCode), $([int]$clock.Elapsed.TotalSeconds) s)"
}

function Test-Update([string]$name, [string[]]$more, [string[]]$press) {
    if (@(Get-Installed).Count) { Invoke-Installer '/x' $Msi }
    Invoke-Installer '/i' $Before
    Write-Host 'INSTALLER note    the older version is installed'
    $env:DNACALC_WEBVIEW2_DATA = Join-Path $work "data-$name"
    $books = foreach ($title in 'first', 'second') { Copy-Item $Book (Join-Path $work "$title.xlsx") -PassThru }
    $first = Start-Calc '--open', "`"$($books[0])`""
    Set-Change '4711'
    $second = Start-Calc '--open', "`"$($books[1])`""
    Set-Change '8322'
    Write-Host 'INSTALLER note    two DNA Calcs are open with changes'
    Check "$name`: the update goes through" { Install-Watched $name $more $press }
    $offers = '4711', '8322'
    if ($press) {
        Check "$name`: the first still saves after the update" {
            $question = [Seen.Native]::Top() | Where-Object { $_.Process -eq $first.Id -and $_.Class -eq '#32770' }
            if (-not $question) { throw "it asks nothing, and is $(if ($first.HasExited) { 'closed' } else { 'open' })" }
            [Seen.Native]::Press(([Seen.Native]::Inside($question.Handle) | Where-Object Text -eq '&Save').Handle)
            if (-not $first.WaitForExit(30000)) { throw 'it did not close' }
            $sheet = Expand-Archive $books[0] (Join-Path $work 'saved') -PassThru -Force | Where-Object Name -eq 'sheet1.xml'
            if ((Get-Content $sheet -Raw) -notmatch '<v>4711</v>') { throw 'the file has no 4711' }
        }
        $offers = @('8322')
    }
    foreach ($run in $first, $second) {
        Write-Host "INSTALLER note    a DNA Calc is $(if ($run.HasExited) { "closed, $($run.ExitCode)" } else { 'still open' })"
        if (-not $run.HasExited) { Stop-Process -Id $run.Id -Force; [void]$run.WaitForExit(20000) }
    }
    if ((@(Get-Installed)) -join ' ' -ne $new) { throw "installed is $(Get-Installed), not $new" }
    Start-Sleep 2
    $again = Start-Calc @()
    try {
        foreach ($number in $offers) {
            Check "$name`: the new version gives $number back" {
                $offered = "!!document.querySelector(`"[data-command='recovery.restore']`")"
                $page = Wait-Page $offered 'an offer to restore'
                $summary = Get-FromPage $page "document.querySelector(`"[data-dnacalc='recovery-summary']`").textContent"
                Set-Click $page "document.querySelector(`"[data-command='recovery.restore']`")"
                Wait-Page "!!$cell && $cell.textContent.includes('$number')" "$number in H3" 20 | Out-Null
                # The change is in its workbook, not in an empty one.
                Wait-Page "$cell.textContent.includes('$number') && document.querySelector('[data-cell=C3]').textContent.includes('GAP')" "$number in its file" 10 | Out-Null
                "'$summary'"
            }
        }
        Save-Picture "$name-restored"
    } finally { Stop-Process -Id $again.Id -Force -ErrorAction SilentlyContinue; [void]$again.WaitForExit(20000) }
}

New-Item -ItemType Directory -Force $Pictures | Out-Null
$Pictures = (Resolve-Path $Pictures).Path
$Msi = Get-Changed (Resolve-Path $Msi).Path
$Before = (Resolve-Path $Before).Path
$Book = (Resolve-Path $Book).Path
if (@(Get-Installed).Count) { throw 'DNA Calc is installed here already.' }
Invoke-Installer '/i' $Msi
$new = "$(Get-Installed)"
try {
    if ($Way -eq 'silent') { Test-Update $Way @('/qn') @() } else { Test-Update $Way @() @('OK', 'Continue', 'Next', 'Yes', 'Ignore') }
} catch { $script:failed++; Write-Host "INSTALLER FAILED  $Way`n$_" }
Get-Process dna-calc-desktop -ErrorAction SilentlyContinue | Where-Object Path -eq $exe | Stop-Process -Force
Write-Host "INSTALLER RESULT $(if ($script:failed) { "failed: $script:failed" } else { 'passed' })"
exit $script:failed
