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
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Namespace Seen -Name Native -UsingNamespace System.Text, System.Collections.Generic -MemberDefinition @'
delegate bool Visit(IntPtr window, IntPtr with);
[DllImport("user32.dll")] static extern bool EnumWindows(Visit visit, IntPtr with);
[DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr parent, Visit visit, IntPtr with);
[DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
[DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr window, StringBuilder text, int size);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr window, StringBuilder text, int size);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessageTimeoutW(IntPtr window, uint message, IntPtr size, StringBuilder text, uint how, uint wait, out IntPtr said);
[DllImport("user32.dll")] static extern bool PostMessageW(IntPtr window, uint message, IntPtr w, IntPtr l);
public class Window { public IntPtr Handle; public uint Process; public string Class; public string Text; }
static Window Read(IntPtr window) {
    var one = new Window { Handle = window };
    GetWindowThreadProcessId(window, out one.Process);
    var text = new StringBuilder(1024);
    GetClassNameW(window, text, 1024);
    one.Class = text.ToString();
    IntPtr said;
    var words = new StringBuilder(1024);
    SendMessageTimeoutW(window, 0x000D, (IntPtr)1024, words, 2, 500, out said);
    one.Text = words.ToString();
    return one;
}
public static Window[] Top() {
    var all = new List<Window>();
    EnumWindows((window, with) => { if (IsWindowVisible(window)) all.Add(Read(window)); return true; }, IntPtr.Zero);
    return all.ToArray();
}
public static Window[] Inside(IntPtr parent) {
    var all = new List<Window>();
    EnumChildWindows(parent, (window, with) => { if (IsWindowVisible(window)) all.Add(Read(window)); return true; }, IntPtr.Zero);
    return all.ToArray();
}
public static void Press(IntPtr button) { PostMessageW(button, 0x00F5, IntPtr.Zero, IntPtr.Zero); }
'@

function Save-Picture([string]$name) {
    $size = [Windows.Forms.SystemInformation]::VirtualScreen
    $picture = New-Object Drawing.Bitmap $size.Width, $size.Height
    $draw = [Drawing.Graphics]::FromImage($picture)
    try { $draw.CopyFromScreen($size.Location, [Drawing.Point]::Empty, $size.Size); $picture.Save((Join-Path $Pictures "$name.png")) } catch { Write-Host "INSTALLER note    no picture: $_" }
    $draw.Dispose(); $picture.Dispose()
}

# Every DNA Calc shares one browser, which takes one port.
$port = 9341
function Get-Pages {
    try { @(Invoke-RestMethod "http://127.0.0.1:$port/json" -TimeoutSec 5 | ForEach-Object { $_ }) | Where-Object type -eq 'page' | ForEach-Object webSocketDebuggerUrl } catch { }
}

# Waits until the script is true in one of the programs' pages, and gives that page.
function Wait-Page([string]$script, [string]$what, [int]$seconds = 40) {
    for ($until = (Get-Date).AddSeconds($seconds); (Get-Date) -lt $until; Start-Sleep -Milliseconds 300) {
        foreach ($page in Get-Pages) { try { if ((Get-FromPage $page $script) -eq $true) { return $page } } catch { } }
    }
    $shown = foreach ($page in Get-Pages) { try { Get-FromPage $page 'document.title + "\n" + document.body.innerText' } catch { "$_" } }
    throw "$what is not there. The pages show:`n$($shown -join "`n--`n")"
}

function Start-Calc([string[]]$more) {
    Start-Process $exe -ArgumentList (@('--app', '--debug-port', $port) + $more) -PassThru
}

$cell = "document.querySelector('[data-cell=H3]')"
$bar = "document.querySelector(`"[data-dnacalc='formula-bar']`")"
function Set-Click([string]$page, [string]$what) {
    $at = Get-FromPage $page "(() => { const r = $what.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })()"
    foreach ($type in 'mousePressed', 'mouseReleased') {
        Invoke-Page $page 'Input.dispatchMouseEvent' @{ type = $type; x = $at[0]; y = $at[1]; button = 'left'; clickCount = 1 } | Out-Null
    }
}

# Types a number into H3 of the workbook that the program has open.
function Set-Change([string]$number) {
    # Not the page that has a number already.
    $page = Wait-Page "!!$cell && !!$bar && !$cell.textContent.trim()" 'an untouched sheet'
    Set-Click $page $cell
    Set-Click $page $bar
    Invoke-Page $page 'Input.insertText' @{ text = $number } | Out-Null
    foreach ($type in 'keyDown', 'keyUp') {
        Invoke-Page $page 'Input.dispatchKeyEvent' @{ type = $type; key = 'Enter'; code = 'Enter'; windowsVirtualKeyCode = 13; text = $(if ($type -eq 'keyDown') { "`r" } else { '' }) } | Out-Null
    }
    Wait-Page "$cell.textContent.includes('$number')" "$number in H3" 15 | Out-Null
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
