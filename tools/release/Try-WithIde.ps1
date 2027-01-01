<#
DNA Calc opens a workbook's macros in DNA Calc IDE, from the folder that the installer makes (docs/plan/ONE_FOLDER.md). Nothing is
installed, and all settings go to -Work. Run it on a desktop of its own, tools/excel-session/on-private-desktop.ps1, so that no
window comes to the person's screen.

  .\Try-WithIde.ps1 -Folder Programs\DnaCalc -Book macros.xlsm -Work empty-folder
#>
param(
    [Parameter(Mandatory = $true)][string]$Folder,
    [Parameter(Mandatory = $true)][string]$Book,
    [Parameter(Mandatory = $true)][string]$Work
)
$given = (Resolve-Path $Folder).Path
$from = (Resolve-Path $Book).Path
New-Item -ItemType Directory -Force $Work | Out-Null
$own = (Resolve-Path $Work).Path
. (Join-Path $PSScriptRoot 'Installer-Tools.ps1')
$folder = $given
$work = $own
$exe = Join-Path $folder 'dna-calc-desktop.exe'
$Pictures = $work
. (Join-Path $PSScriptRoot 'Screen-Tools.ps1')
Add-Type -Namespace Seen -Name Paint -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr window, IntPtr to, uint how);
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, int[] at);
'@
function Save-Window($window, [string]$name) {
    $at = New-Object int[] 4
    [void][Seen.Paint]::GetWindowRect($window.Handle, $at)
    $picture = New-Object Drawing.Bitmap ([Math]::Max(1, $at[2] - $at[0])), ([Math]::Max(1, $at[3] - $at[1]))
    $draw = [Drawing.Graphics]::FromImage($picture)
    $to = $draw.GetHdc()
    [void][Seen.Paint]::PrintWindow($window.Handle, $to, 2)
    $draw.ReleaseHdc($to)
    $picture.Save((Join-Path $Pictures "$name.png"))
}
# The programs that run from the folder, with the one that started each.
function Get-Ours { @(Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith("$folder\", [StringComparison]::OrdinalIgnoreCase) }) }
function Wait-For([string]$what, [int]$seconds, [scriptblock]$body) {
    for ($until = (Get-Date).AddSeconds($seconds); (Get-Date) -lt $until; Start-Sleep -Milliseconds 400) { $said = & $body; if ($said) { return $said } }
    throw "not in $seconds s: $what. Running: $((Get-Ours | ForEach-Object { "$($_.Name) $($_.ProcessId) of $($_.ParentProcessId)" }) -join '; '). Windows: $(([Seen.Native]::Top() | ForEach-Object { "$($_.Class) '$($_.Text)'" }) -join '; ')"
}

# Settings of its own for both, and none of the person's CalcVBA.
$env:LOCALAPPDATA = Join-Path $work 'local'
$env:CALCIDE_SETTINGS_DIRECTORY = Join-Path $work 'ide-settings'
$env:TEMP = $env:TMP = Join-Path $work 'temp'
New-Item -ItemType Directory -Force $env:TEMP, $env:LOCALAPPDATA, $env:CALCIDE_SETTINGS_DIRECTORY | Out-Null
Remove-Item Env:CALCVBA_SERVICE, Env:CALCVBA_CLI, Env:CALCVBA_BIN -ErrorAction SilentlyContinue
$copy = Join-Path $work (Split-Path $from -Leaf)
Copy-Item $from $copy
if (Get-Ours) { throw 'a program runs from this folder already' }

$errors = Join-Path $work 'calc.log'
$calc = Start-Process $exe -ArgumentList '--app', '--debug-port', $port, '--macros', 'unguarded', '--open', "`"$copy`"" -PassThru -RedirectStandardError $errors
try {
    Check 'DNA Calc opens the workbook' { Wait-Page "!!$cell && !!$bar" 'the sheet' 120 | Out-Null }
    Check 'Visual Basic starts the IDE of this folder, by its loader' {
        $page = Wait-Page "!!$bar" 'the sheet'
        Get-FromPage $page "window.__dnacalcDesktop.command('macros.edit'); true" | Out-Null
        $ide = Wait-For 'CalcIDE.exe' 90 { Get-Ours | Where-Object Name -eq 'CalcIDE.exe' | Select-Object -First 1 }
        if ($ide.ExecutablePath -ne "$folder\IDE\CalcIDE.exe") { throw $ide.ExecutablePath }
        $script:ide = $ide.ProcessId
        "($($ide.CommandLine))"
    }
    Check 'its window shows the macros' {
        $window = Wait-For 'the window of the IDE' 90 { [Seen.Native]::Top() | Where-Object { $_.Process -eq $script:ide -and $_.Text } | Select-Object -First 1 }
        Start-Sleep 12
        foreach ($one in [Seen.Native]::Top() | Where-Object { $_.Process -eq $script:ide }) {
            Save-Window $one "ide-$($one.Handle)"
            Write-Host "INSTALLER window  $($one.Class) '$($one.Text)'"
        }
        "'$($window.Text)'"
    }
    Check 'both use the one CalcVBA of this folder' {
        $all = @(Get-CimInstance Win32_Process -Filter "Name like 'calcvba%'")
        $all | ForEach-Object { Write-Host "INSTALLER program $($_.ProcessId) of $($_.ParentProcessId): $($_.CommandLine)" }
        $users = @($all | Where-Object { $_.ParentProcessId -in $calc.Id, $script:ide })
        $other = @($users | Where-Object { -not $_.ExecutablePath.StartsWith("$folder\CalcVBA\", [StringComparison]::OrdinalIgnoreCase) })
        if ($other) { throw "another CalcVBA: $($other.ExecutablePath -join ', ')" }
        foreach ($who in @{ 'DNA Calc' = $calc.Id; 'the IDE' = $script:ide }.GetEnumerator()) {
            if (-not @($users | Where-Object ParentProcessId -eq $who.Value)) { throw "$($who.Key) has started no CalcVBA" }
        }
    }
    Check 'an edit of the file comes into the workbook' {
        $told = (Get-Content $errors | Select-String 'for a code editor: (.*)$').Matches[0].Groups[1].Value
        $module = Get-ChildItem (Split-Path $told) -Recurse -Filter *.bas | Select-Object -First 1
        Add-Content $module.FullName "`r`nPublic Function OneFolder() As Long`r`n    OneFolder = 4711`r`nEnd Function"
        Start-Sleep 5
        $page = Wait-Page "!!$cell" 'the sheet'
        Set-Click $page $cell
        Set-Click $page $bar
        Invoke-Page $page 'Input.insertText' @{ text = '=OneFolder()' } | Out-Null
        foreach ($type in 'keyDown', 'keyUp') { Invoke-Page $page 'Input.dispatchKeyEvent' @{ type = $type; key = 'Enter'; code = 'Enter'; windowsVirtualKeyCode = 13; text = $(if ($type -eq 'keyDown') { "`r" } else { '' }) } | Out-Null }
        Wait-Page "$cell.textContent.includes('4711')" 'the answer of the new function' 30 | Out-Null
    }
    Get-Content $errors | ForEach-Object { Write-Host "INSTALLER says    $_" }
} finally {
    # Only what runs from this folder.
    Get-Ours | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
}
Write-Host "INSTALLER RESULT $(if ($script:failed) { "failed: $script:failed" } else { 'passed' })"
exit $script:failed
