<#
DNA Calc updates itself, with the kit that update-trial.sh makes: the steps of "A trial on Windows" in
docs/architecture/APP_UPDATES.md, pressed by a script, for a Windows machine where nobody is at work, such as one of GitHub's.

  .\Try-RunningUpdate.ps1 -Kit kit -Pictures folder

Two DNA Calcs are open, one with a change that is not saved. It presses Restart now with Cancel, then with Don't Save, then
updates when the last one closes, and then looks whether a list that was changed after it was signed is refused.
#>
param(
    [Parameter(Mandatory = $true)][string]$Kit,
    [Parameter(Mandatory = $true)][string]$Pictures
)
. (Join-Path $PSScriptRoot 'Installer-Tools.ps1')
. (Join-Path $PSScriptRoot 'Screen-Tools.ps1')
New-Item -ItemType Directory -Force $Pictures | Out-Null
$Pictures = (Resolve-Path $Pictures).Path
$try = Join-Path (Resolve-Path $Kit).Path 'Try-Update.ps1'
$work = Join-Path ([IO.Path]::GetTempPath()) 'dna-update-trial'
$install = Join-Path $work 'DNA Calc trial'
# A DNA Calc that got --debug-port does not look for updates. A trial's build takes this for the browser in its window, also after
# it started itself again. (WebView2's own variable does nothing where the program gives arguments itself.)
$env:DNACALC_TRIAL_WEBVIEW_ARGS = "--remote-debugging-port=$port --remote-allow-origins=http://127.0.0.1:${port},http://localhost:$port"

function Get-Ours { @(Get-Process dna-calc-desktop -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith($work, [StringComparison]::OrdinalIgnoreCase) }) }
function Get-OurWindows {
    $ours = @(Get-Ours | ForEach-Object { [uint32]$_.Id })
    @([Seen.Native]::Top() | Where-Object { $_.Process -in $ours })
}

# Waits until the body is true, or says what is so instead.
function Wait-For([string]$what, [int]$seconds, [scriptblock]$body) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($clock.Elapsed.TotalSeconds -lt $seconds) {
        if (& $body) { return }
        Start-Sleep -Milliseconds 300
    }
    Save-Picture "missing-$([DateTime]::Now.ToString('HHmmss'))"
    $windows = (Get-OurWindows | ForEach-Object { "$($_.Process) $($_.Class) '$($_.Text)'" }) -join '; '
    $shown = foreach ($page in Get-Pages) { try { Get-FromPage $page 'document.title + " " + window.__dnacalcUpdate' } catch { "$_" } }
    throw "not in $seconds s: $what. Windows: $windows. Pages: $($shown -join ' -- ').`n$((& $try Status) -join "`n")"
}

# How many pages say yes to a script.
function Get-Count([string]$script) {
    $yes = 0
    foreach ($page in Get-Pages) { try { if ((Get-FromPage $page $script) -eq $true) { $yes++ } } catch { } }
    $yes
}

# `old` or `new` when every file is of that version, else what each one is. What the exchange put aside (.old) stays until
# the next start of DNA Calc takes it away, which has a check of its own.
function Get-Version {
    $files = @(& $try Status | Where-Object { $_ -match '^(\S+)\s+(old|new|old and new|NEITHER VERSION)$' -and $_ -notmatch '^\S+\.old\s' })
    foreach ($version in 'old', 'new') {
        if ($files.Count -and -not @($files | Where-Object { $_ -notmatch "\b$version\b" }).Count) { return $version }
    }
    "mixed: $($files -join '; ')"
}

$update = { param($command) "document.querySelector(`"[data-dnacalc='update'] [data-command='$command']`")" }
$button = "document.querySelector(`"[data-dnacalc='update-ready']`")"

# Opens the line about the update in one page and presses a button there.
function Set-Press([string]$command) {
    $wanted = & $update $command
    $page = Wait-Page "!!$button" 'the button of the update'
    if ((Get-FromPage $page "!!$wanted") -ne $true) { Set-Click $page $button }
    for ($at = 0; $at -lt 40 -and (Get-FromPage $page "!!$wanted") -ne $true; $at++) { Start-Sleep -Milliseconds 250 }
    Save-Picture "before-$command-$([DateTime]::Now.ToString('HHmmss'))"
    Set-Click $page $wanted
}

# Answers the question whether to save.
function Set-Answer([string]$text) {
    Wait-For "the question whether to save" 30 { Get-OurWindows | Where-Object Class -eq '#32770' }
    $question = Get-OurWindows | Where-Object Class -eq '#32770' | Select-Object -First 1
    $choice = [Seen.Native]::Inside($question.Handle) | Where-Object { $_.Class -eq 'Button' -and ($_.Text -replace '&') -eq $text }
    if (-not $choice) { throw "the question has no $text" }
    [Seen.Native]::Press($choice.Handle)
}

$sheet = "!!$cell && !!$bar"
function Start-Round {
    & $try Start | Out-Null
    Wait-For 'two DNA Calcs with their sheets' 90 { (Get-Count $sheet) -eq 2 }
}
function Wait-Ready {
    Wait-For 'Update ready in both windows' 90 { (Get-Count "$button && $button.textContent === 'Update ready'") -eq 2 }
}
function Stop-Round {
    Get-Ours | Stop-Process -Force
    for ($at = 0; ; $at++) {
        # The browser of a window ends a little after it.
        Start-Sleep 3
        try { & $try Stop | Out-Null; return } catch { if ($at -eq 9) { throw } }
    }
}

try {
    Start-Round
    Set-Change '4711'
    Check 'an update is ready in both windows' { Wait-Ready; "version $(Get-Version)" }
    Check 'only what changed was fetched' {
        $log = Get-Content (Join-Path $work 'server.log')
        $bytes = ($log | ForEach-Object { [long]($_ -split ' ')[-2] } | Measure-Object -Sum).Sum
        $whole = (Get-Item (Join-Path $install 'dna-calc-desktop.exe')).Length
        if ($bytes -gt $whole / 4) { throw "$bytes bytes for a program of $whole`n$($log -join "`n")" }
        "($bytes bytes, the program has $whole)"
    }
    Check 'Restart now and Cancel leave everything as it was' {
        Set-Press 'shell.update-now'
        Set-Answer 'Cancel'
        Start-Sleep 3
        Wait-For 'both workbooks open, one with its change' 60 { (Get-Count $sheet) -eq 2 -and (Get-Count "$sheet && $cell.textContent.includes('4711')") -eq 1 }
        if (($is = Get-Version) -ne 'old') { throw $is }
    }
    Check "Restart now and Don't Save install it, and both workbooks open again" {
        Wait-Ready
        $before = @(Get-Ours | ForEach-Object Id)
        Set-Press 'shell.update-now'
        Set-Answer "Don't Save"
        $clock = [Diagnostics.Stopwatch]::StartNew()
        Wait-For 'the new version' 60 { (Get-Version) -eq 'new' }
        $installed = [int]$clock.Elapsed.TotalSeconds
        Wait-For 'both workbooks again, without the change' 90 {
            (Get-Count "$sheet && !$cell.textContent.trim()") -eq 2 -and -not @(Get-Ours | Where-Object Id -in $before).Count
        }
        Save-Picture 'updated'
        "(installed after $installed s, both open after $([int]$clock.Elapsed.TotalSeconds) s)"
    }
    Check 'no file of the exchange stays' {
        Wait-For 'a folder without .old and .new' 90 { -not @(Get-ChildItem $install -Recurse -File | Where-Object Name -match '\.(old|new)$').Count }
    }
    Stop-Round

    Start-Round
    Check 'When I close DNA Calc waits for the last window, and installs then' {
        Wait-Ready
        Set-Press 'shell.update-when-closed'
        Wait-For 'Updates when you close, in both' 30 { (Get-Count "$button && $button.textContent === 'Updates when you close'") -eq 2 }
        [Seen.Native]::Close((Get-OurWindows | Where-Object Class -eq 'XLMAIN' | Select-Object -First 1).Handle)
        Wait-For 'one DNA Calc less' 30 { (Get-Ours).Count -eq 1 }
        Start-Sleep 5
        if (($is = Get-Version) -ne 'old') { throw "with one still open: $is" }
        [Seen.Native]::Close((Get-OurWindows | Where-Object Class -eq 'XLMAIN' | Select-Object -First 1).Handle)
        $clock = [Diagnostics.Stopwatch]::StartNew()
        Wait-For 'the new version' 60 { (Get-Version) -eq 'new' }
        "(installed $([int]$clock.Elapsed.TotalSeconds) s after the last one closed)"
    }
    Stop-Round

    & $try Start | Out-Null
    & $try Damage | Out-Null
    Check 'a list that was changed after it was signed is refused' {
        Wait-For 'two DNA Calcs with their sheets' 90 { (Get-Count $sheet) -eq 2 }
        Start-Sleep 15
        $page = (Get-Pages)[0]
        Get-FromPage $page "window.__dnacalcDesktop.command('update.look'); true" | Out-Null
        Wait-For 'the word that it is not signed' 30 { (Get-Count "JSON.parse(window.__dnacalcUpdate).problem === 'unsigned'") -ge 1 }
        if (Get-Count "!!$button") { throw 'the update is offered all the same' }
        if (($is = Get-Version) -ne 'old') { throw $is }
    }
    Stop-Round
} catch { $script:failed++; Write-Host "INSTALLER FAILED  $_`n$($_.ScriptStackTrace)" }
Write-Host "INSTALLER RESULT $(if ($script:failed) { "failed: $script:failed" } else { 'passed' })"
exit $script:failed
