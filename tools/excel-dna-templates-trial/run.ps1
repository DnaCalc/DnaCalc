# On a Windows machine that is thrown away: what the full-featured templates of Excel-DNA make, run in DNA Calc as a person uses it.
# It REMOVES the whole PC's .NET and installs one version after another. Never run it on a real PC. There is no Excel here.
#   -Program and -Assets: a DNA Calc built here. Without them it installs the published one.
param([string] $Program, [string] $Assets)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'This removes .NET from the PC. It is only for a GitHub machine.' }
. "$PSScriptRoot\..\release\Installer-Tools.ps1"
$Pictures = (New-Item -ItemType Directory -Force "$env:RUNNER_TEMP\templates\result").FullName; $at = Split-Path $Pictures
. "$PSScriptRoot\..\release\Screen-Tools.ps1"
# A page that lacks something is shown in the picture, so its words are cut.
function Check([string] $what, [scriptblock] $body) {
    try { Write-Host "right: $what $(& $body)" } catch { $script:failed++; $why = "$_"; Write-Host "WRONG: $what. $($why.Substring(0, [Math]::Min(600, $why.Length)))" }
}
Add-Type -Namespace Front -Name Native -MemberDefinition '[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window); [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();'

if (-not $Program) {
    $release = gh api repos/DnaCalc/DnaCalc/releases --jq '[.[] | select(.tag_name | startswith("windows-v"))][0].assets[] | select(.name | endswith(".msi")) | .browser_download_url'
    Invoke-WebRequest $release -OutFile "$at\dna-calc.msi"; "DNA Calc: $release"; Invoke-Installer '/i' "$at\dna-calc.msi"
    $Program = $exe
}
$env:DNACALC_DEBUGGING = '1' # This script ends DNA Calc each time, and wants no recovery.
$first = if ($Assets) { "--assets `"$Assets`" " } else { '' }

# The projects, exactly as the templates make them, and with one setting more.
dotnet new install ExcelDna.Templates::1.9.0 | Select-Object -Last 12
$languages = @{ cs = 'C#', 'csproj'; vb = 'VB', 'vbproj'; fs = 'F#', 'fsproj' }; $xll = @{}
function Project($name, $language, $change) {
    dotnet new exceladdin -lang $languages[$language][0] -o "$at\$name" | Out-Null; if ($LASTEXITCODE) { throw "no project $name" }
    $file = "$at\$name\$name.$($languages[$language][1])"
    if ($change) { $text = Get-Content $file -Raw; foreach ($one in $change) { $text = $text.Replace($one[0], $one[1]) }; Set-Content $file $text }
    dotnet build "$at\$name" -v q -nologo | Select-Object -Last 12; if ($LASTEXITCODE) { throw "$name does not build" }
    $script:xll[$name] = (Get-ChildItem "$at\$name\bin" -Recurse -Filter "$name-AddIn64.xll" | Where-Object FullName -notmatch publish).FullName
}
$major = , @('</TargetFramework>', '</TargetFramework><RollForward>Major</RollForward>')
foreach ($l in 'cs', 'vb', 'fs') { Project "Made$l" $l; Project "Major$l" $l $major }
Project 'Tencs' 'cs' (, @('net6.0-windows', 'net10.0-windows'))
# What the DNA Calc IDE sets in each new project.
foreach ($l in 'cs', 'vb', 'fs') { Project "Ide$l" $l (@('net6.0-windows', 'net10.0-windows'), $major[0]) }
'packages: ' + ((Get-ChildItem "$env:USERPROFILE\.nuget\packages\exceldna.*" -Directory | ForEach-Object { "$($_.Name) $((Get-ChildItem $_ -Directory).Name -join ', ')" }) -join '; ')
Get-Content (Get-ChildItem "$at\Majorcs\obj", "$at\Majorcs\bin" -Recurse -Filter '*64.dna' | Select-Object -First 1)

# Only these .NET from here on.
Invoke-WebRequest 'https://dot.net/v1/dotnet-install.ps1' -OutFile "$at\install.ps1"
Get-Process dotnet, MSBuild, VBCSCompiler -ErrorAction SilentlyContinue | Stop-Process -Force
Remove-Item Env:DOTNET_ROOT, Env:DOTNET_ROOT_X64, Env:DOTNET_ROLL_FORWARD -ErrorAction SilentlyContinue
$pc = "$env:ProgramFiles\dotnet"; Rename-Item $pc 'dotnet-hidden'
if (Test-Path "$env:LOCALAPPDATA\Microsoft\dotnet") { Remove-Item "$env:LOCALAPPDATA\Microsoft\dotnet" -Recurse -Force }
function Only($channel) {
    if (Test-Path $pc) { Remove-Item $pc -Recurse -Force }
    if ($channel) { foreach ($part in 'dotnet', 'windowsdesktop') { & "$at\install.ps1" -Runtime $part -Channel $channel -Architecture x64 -InstallDir $pc -NoPath *>&1 | Out-Null } }
    "---- .NET on this PC: $((Get-ChildItem "$pc\shared\*\*" -ErrorAction SilentlyContinue | ForEach-Object { "$($_.Parent.Name) $($_.Name)" }) -join ', ')"
}

function Ours { @(Get-Process | Where-Object { $_.Path -eq $Program }) }
function Windows { $ours = @(Ours | ForEach-Object { [uint32]$_.Id }); @([Seen.Native]::Top() | Where-Object { $_.Process -in $ours }) }
# The words of each box that DNA Calc's process shows outside its page.
function Boxes { @(Windows | Where-Object Class -eq '#32770' | ForEach-Object { [pscustomobject]@{ Handle = $_.Handle; Words = (@($_.Text) + @([Seen.Native]::Inside($_.Handle) | ForEach-Object Text) | Where-Object { $_ }) -join ' | ' } }) }
function Box($words, $seconds = 20) {
    for ($end = (Get-Date).AddSeconds($seconds); (Get-Date) -lt $end; Start-Sleep -Milliseconds 300) { $box = Boxes | Where-Object Words -match $words | Select-Object -First 1; if ($box) { return $box } }
    throw "no box with $words. Boxes: $((Boxes).Words -join ' // '). Page: $(foreach ($p in Get-Pages) { (Get-FromPage $p 'document.body.innerText').Substring(0, 400) })"
}
function Shut($box) { $ok = [Seen.Native]::Inside($box.Handle) | Where-Object Class -eq 'Button' | Select-Object -First 1; if ($ok) { [Seen.Native]::Press($ok.Handle) } else { [Seen.Native]::Close($box.Handle) }; Start-Sleep 1 }
# The smallest element that shows just these words and can be seen.
function Shows($words) { "[...document.querySelectorAll('button, [role=tab], [role=menuitem], [role=button], a, span, div')].filter(e => e.textContent.trim() === '$words' && e.getBoundingClientRect().width > 0).pop()" }
function Cell($name) { "(document.querySelector('[data-cell=$name]')?.textContent ?? '').trim()" }
function Type-In($page, $name, $text) {
    Set-Click $page "document.querySelector('[data-cell=$name]')"; Set-Click $page $bar
    Invoke-Page $page 'Input.insertText' @{ text = $text } | Out-Null
    foreach ($type in 'keyDown', 'keyUp') { Invoke-Page $page 'Input.dispatchKeyEvent' @{ type = $type; key = 'Enter'; code = 'Enter'; windowsVirtualKeyCode = 13; text = $(if ($type -eq 'keyDown') { "`r" } else { '' }) } | Out-Null }
}
function Open-Calc($name) {
    Start-Process $Program "--app $first--debug-port $port --xll `"$($xll[$name])`""
    for ($end = (Get-Date).AddSeconds(60); (Get-Date) -lt $end; Start-Sleep -Milliseconds 300) {
        if (Boxes) { return }
        foreach ($p in Get-Pages) { try { if ((Get-FromPage $p "!!$cell && !!$bar") -eq $true) { Start-Sleep 3; return } } catch { } }
    }
}
function Close-Calc { Ours | Stop-Process -Force; Start-Sleep 4 }

# Everything the template shows.
function Whole($name, $language) {
    $label = $name; "== $name"; Open-Calc $name
    Check "$name starts without a box" { $b = Boxes; if ($b) { Save-Picture "$name-box"; throw $b.Words } }
    if (Boxes) { Close-Calc; return }
    $page = Wait-Page "!!$cell && !!$bar" 'the sheet'
    Check "$name =SayHello" { Type-In $page 'H3' '=SayHello("World")'; Wait-Page "$(Cell 'H3') === 'Hello World'" 'Hello World' 20 | Out-Null }
    Check "$name has its ribbon tab" { Wait-Page "!!$(Shows $name)" "the tab $name" 20 | Out-Null; Set-Click $page (Shows $name); Start-Sleep 2; Save-Picture "$name-ribbon" }
    $buttons = if ($language -eq 'fs') { @{ on = 'Run a macro'; says = 'Hello from a macro!' }, @{ on = 'Run a class member'; says = 'Hello from F#!' } } else { @{ on = 'My Button'; says = 'Hello!' } }
    if ($language -ne 'fs') {
        Check "$name the button's picture" {
            $about = Get-FromPage $page "(() => { const b = $(Shows 'My Button').closest('button,[role=button]'); return b.outerHTML.slice(0, 900) + ' ## ' + [...b.querySelectorAll('img')].map(i => i.naturalWidth + 'x' + i.naturalHeight).join() + ' ## ' + [...b.querySelectorAll('*')].map(e => getComputedStyle(e).backgroundImage).filter(x => x !== 'none').map(x => x.slice(0, 60)).join() })()"
            $about | Out-File "$Pictures\$name-button.txt"; if ($about -notmatch ' ## [1-9]\d*x[1-9]|## .*## url') { throw $about }; ($about -split ' ## ')[1, 2] -join ' '
        }
    }
    foreach ($b in $buttons) {
        Check "$name $($b.on)" {
            Set-Click $page (Shows $b.on); $n = "$name-$($b.on -replace ' ', '-')"
            try { $box = Box ([regex]::Escape($b.says)) 15; Save-Picture $n; $said = $box.Words; Shut $box; "a window: $said" }
            catch { if ((Get-FromPage $page "document.body.innerText.includes('$($b.says)')") -ne $true) { Save-Picture "$n-missing"; throw }; Save-Picture $n; Set-Click $page (Shows 'OK'); Start-Sleep 1; 'in the page' }
        }
    }
    if ($language -ne 'fs') {
        $filled = "$(Cell 'A1') === 'One' && $(Cell 'B1') === '2' && $(Cell 'C1') === 'Three' && $(Cell 'A2') === 'TRUE' && /^\d\d:\d\d:\d\d$/.test($(Cell 'B2'))"
        function Filled { @(Get-Pages | Where-Object { try { (Get-FromPage $_ $filled) -eq $true } catch { } }).Count }
        function Await($count) { for ($end = (Get-Date).AddSeconds(20); (Get-Date) -lt $end; Start-Sleep -Milliseconds 400) { if ((Filled) -ge $count) { return }; if (Boxes) { throw "a box: $((Boxes).Words)" } }; throw "$(Filled) filled. Pages: $(foreach ($p in Get-Pages) { (Get-FromPage $p "document.title + ': ' + ['A1','B1','C1','A2','B2'].map(c => document.querySelector('[data-cell=' + c + ']')?.textContent).join(' ; ')") + ' // ' })" }
        Check "$name Ctrl+Shift+D, pressed on the keyboard" {
            Set-Click $page $cell
            $main = (Windows | Where-Object Class -eq 'XLMAIN' | Select-Object -First 1).Handle; # Windows lets a program to the front only after a key.
            [Windows.Forms.SendKeys]::SendWait('%'); [void][Front.Native]::SetForegroundWindow($main); Start-Sleep 1; Set-Click $page $cell
            $front = [Front.Native]::GetForegroundWindow() -eq $main; [Windows.Forms.SendKeys]::SendWait('^+d')
            try { Await 1 } catch { Save-Picture "$name-keys-missing"; throw "window in front: $front. $_" }
            Save-Picture "$name-keys"; "(in front: $front) $(foreach ($p in Get-Pages) { (Get-FromPage $p "document.title + ': ' + $(Cell 'B2')") + ' // ' })"
        }
        $before = Filled
        Check "$name Add-ins tab, its menu, Dump Data" {
            $tab = "[...document.querySelectorAll('[role=tab]')].find(e => /^add-?ins$/i.test(e.textContent.trim()))"
            $there = Get-Pages | Where-Object { (Get-FromPage $_ "!!$tab") -eq $true } | Select-Object -First 1; if (-not $there) { throw "no Add-ins tab: $(Get-FromPage $page "[...document.querySelectorAll('[role=tab]')].map(e => e.textContent.trim()).join(', ')")" }
            Set-Click $there $tab; Start-Sleep 2; Save-Picture "$name-add-ins"
            # Its own ribbon tab has the same label as the menu.
            $menu = "[...document.querySelectorAll('button, [role=button]')].filter(e => e.textContent.trim().startsWith('$name') && e.getAttribute('role') !== 'tab' && e.getBoundingClientRect().width > 0).pop()"
            Set-Click $there $menu; Start-Sleep 2; Save-Picture "$name-menu"; Set-Click $there (Shows 'Dump Data'); Await ($before + 1); Save-Picture "$name-dumped"
        }
    }
    Check "$name still answers" { Type-In $page 'H4' '=SayHello("again")'; Wait-Page "$(Cell 'H4') === 'Hello again'" 'Hello again' 20 | Out-Null }
    Close-Calc
}
# What a person sees where the .NET it asks for is not there.
function Seen($name, $what) {
    "== $what"; Open-Calc $name; Start-Sleep 5; Save-Picture ($what -replace '[^\w]+', '-')
    for ($n = 0; $n -lt 4 -and ($b = Boxes | Select-Object -First 1); $n++) { "box: $($b.Words)"; Shut $b; Start-Sleep 2 }
    try { $page = Wait-Page "!!$cell && !!$bar" 'the sheet' 40; Type-In $page 'H3' '=SayHello("World")'; Start-Sleep 5
        "DNA Calc goes on. SayHello gives: $(Get-FromPage $page (Cell 'H3')). Its ribbon tab is there: $(Get-FromPage $page "!!$(Shows $name)")"
        'the page also says: ' + (Get-FromPage $page "[...document.querySelectorAll('[role=alert], [role=status], [role=dialog], [role=alertdialog]')].map(e => e.textContent.trim()).filter(x => x).join(' | ')"); Save-Picture (($what -replace '[^\w]+', '-') + '-after')
    } catch { "no sheet: $_" }
    "the process is there: $([bool](Ours))"; Close-Calc
}

Only '6.0'; foreach ($l in 'cs', 'vb', 'fs') { Whole "Made$l" $l }
Only '10.0'
Seen 'Madecs' 'only NET 10, project as made'
foreach ($l in 'cs', 'vb', 'fs') { Whole "Major$l" $l }
Whole 'Tencs' 'cs'
$env:DOTNET_ROLL_FORWARD = 'Major'; Seen 'Madecs' 'only NET 10, DOTNET_ROLL_FORWARD Major'; $env:DOTNET_ROLL_FORWARD = $null
Only '11.0'
Seen 'Madecs' 'only NET 11, project as made'; Whole 'Majorcs' 'cs'
foreach ($l in 'cs', 'vb', 'fs') { Whole "Ide$l" $l }
Only ''
Seen 'Madecs' 'no NET at all'
"$failed wrong"; if ($failed) { exit 1 }
