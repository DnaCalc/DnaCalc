# On a Windows machine that is thrown away: Visual Studio opens an Excel-DNA project, starts DNA Calc with F5 and stops at a
# breakpoint in the add-in. It installs the published DNA Calc. There is no Excel here.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'This installs programs and drives windows. It is only for a GitHub machine.' }
$here = $PSScriptRoot; $work = Join-Path $env:RUNNER_TEMP 'vs'; $result = "$work\result"
New-Item -ItemType Directory -Force $result | Out-Null
$failed = 0
function Say($name, $right, $more) { if ($right) { "right: $name $more" } else { $script:failed++; "WRONG: $name $more" } }

# DNA Calc as anyone installs it.
$release = gh api repos/DnaCalc/DnaCalc/releases --jq '[.[] | select(.tag_name | startswith("windows-v"))][0].assets[] | select(.name | endswith(".msi")) | .browser_download_url'
Invoke-WebRequest $release -OutFile "$work\dna-calc.msi"; "DNA Calc: $release"
$install = Start-Process msiexec "/i `"$work\dna-calc.msi`" /qn /norestart" -Wait -PassThru
if ($install.ExitCode) { throw "the installer ended with $($install.ExitCode)" }
$program = "$env:LOCALAPPDATA\Programs\DNA Calc\dna-calc-desktop.exe"
if (-not (Test-Path $program)) { throw "$program is not there" }

# The templates' projects, for the two kinds of .NET.
dotnet new install ExcelDna.Templates | Out-Null
function Project($name, $target) {
    $folder = "$work\$name"; dotnet new excelfunc -o $folder | Out-Null
    $file = "$folder\$name.csproj"
    (Get-Content $file -Raw).Replace('net6.0-windows', $target).Replace('<ImplicitUsings', '<LangVersion>latest</LangVersion><ImplicitUsings') | Set-Content $file
    New-Item -ItemType Directory -Force "$folder\Properties" | Out-Null
    @{ profiles = @{ 'DNA Calc' = @{ commandName = 'Executable'; executablePath = '%LOCALAPPDATA%\Programs\DNA Calc\dna-calc-desktop.exe'
        commandLineArgs = "--app --open `"$here\hello.xlsx`" --xll `"`$(TargetDir)$name-AddIn64.xll`"" } } } | ConvertTo-Json -Depth 5 | Set-Content "$folder\Properties\launchSettings.json"
    '<Project><PropertyGroup><ActiveDebugProfile>DNA Calc</ActiveDebugProfile></PropertyGroup></Project>' | Set-Content "$file.user"
}
Project Net10 'net10.0-windows'; Project Net48 'net48'

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
function Picture($name) {
    try { $area = [Windows.Forms.SystemInformation]::VirtualScreen; $map = [Drawing.Bitmap]::new($area.Width, $area.Height)
        [Drawing.Graphics]::FromImage($map).CopyFromScreen($area.Location, [Drawing.Point]::Empty, $area.Size); $map.Save("$result\$name.png") } catch { "no picture ${name}: $_" }
}
# Visual Studio answers "busy" while it works. So each call is tried again for a while.
function Ask([scriptblock] $do, $seconds = 90) {
    $end = (Get-Date).AddSeconds($seconds)
    while ($true) { try { return & $do } catch { if ((Get-Date) -gt $end) { throw }; Start-Sleep -Milliseconds 500 } }
}
function Until([scriptblock] $true_, $seconds) {
    $end = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $end) { try { if (& $true_) { return $true } } catch { }; Start-Sleep -Milliseconds 300 }
    return $false
}
$studio = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -format json | ConvertFrom-Json
$version = $studio.installationVersion; "Visual Studio: $($studio.displayName) $version"
Copy-Item "$here\hello.xlsx" $work

function Trial($name) {
    "== $name"
    $dte = New-Object -ComObject "VisualStudio.DTE.$($version.Split('.')[0]).0"
    try {
        Ask { $dte.MainWindow.Visible = $true; $dte.UserControl = $false }
        Ask { $dte.Solution.Open("$work\$name\$name.csproj") }
        Start-Sleep 15
        Ask { $dte.Solution.SolutionBuild.Build($true) } 300
        $xll = Get-ChildItem "$work\$name\bin" -Recurse -Filter "$name-AddIn64.xll" | Where-Object FullName -notmatch publish
        Say "Visual Studio built the add-in" $xll "$($xll.FullName)"
        Copy-Item "$work\$name\Properties\launchSettings.json" "$result\$name-launchSettings.json"
        Get-Content "$work\$name\Properties\launchSettings.json" -Raw
        $line = (Select-String -Path "$work\$name\MyFunctions.cs" -Pattern 'return "Hello').LineNumber
        Ask { $null = $dte.Debugger.Breakpoints.Add('', "$work\$name\MyFunctions.cs", $line) }
        $clock = [Diagnostics.Stopwatch]::StartNew()
        Ask { $dte.Debugger.Go($false) }
        $stopped = Until { $dte.Debugger.CurrentMode -eq 2 } 120
        Say 'F5 starts DNA Calc and stops in the function' $stopped "after $([int]$clock.Elapsed.TotalSeconds) s"
        Picture "$name-stopped"
        if ($stopped) {
            $value = Ask { $dte.Debugger.GetExpression('name', $true, 2000).Value }
            Say 'the argument is there' ($value -match 'Visual Studio') $value
            $frames = Ask { @($dte.Debugger.CurrentThread.StackFrames | ForEach-Object FunctionName) }; "frames: $($frames -join ' < ')"
            Ask { $dte.Debugger.StepOver($true) }
            Say 'a step' (Until { $dte.Debugger.CurrentMode -eq 2 } 20)
            Ask { $dte.Debugger.Go($false) }
            Start-Sleep 12; Picture "$name-sheet"
        }
        Ask { $dte.Debugger.Stop($true) }
        Say 'Stop ends DNA Calc' (Until { -not (Get-Process dna-calc-desktop -ErrorAction SilentlyContinue) } 20)
        # Again at once: what a developer does all day.
        Ask { $dte.Debugger.Go($false) }
        Say 'F5 a second time' (Until { $dte.Debugger.CurrentMode -eq 2 } 120)
        Ask { $dte.Debugger.Stop($true) }; $null = Until { -not (Get-Process dna-calc-desktop -ErrorAction SilentlyContinue) } 20
        # Attach to a DNA Calc that the person started.
        $own = Start-Process $program "--app --xll `"$($xll.FullName)`"" -PassThru; Start-Sleep 15
        $found = Ask { @($dte.Debugger.LocalProcesses | Where-Object ProcessID -eq $own.Id)[0] }
        Ask { $found.Attach() }
        Say 'attach to a running DNA Calc' (Until { $dte.Debugger.CurrentMode -eq 3 } 30)
        Start-Sleep 5; $bound = Ask { @($dte.Debugger.Breakpoints | ForEach-Object { $_.Children.Count }) -join ',' }; "breakpoints bound after attaching: $bound"
        Say 'the breakpoint is bound after attaching' ($bound -ne '0') $bound
        Ask { $dte.Debugger.DetachAll() }; Stop-Process $own -Force
    } catch { $script:failed++; "WRONG: ${name}: $_ $($_.ScriptStackTrace)"; Picture "$name-error" }
    finally {
        try { $dte.Quit() } catch { }
        Start-Sleep 3; Get-Process devenv, dna-calc-desktop -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    }
}
Trial Net10 *>&1 | Tee-Object "$result\log.txt" -Append
Trial Net48 *>&1 | Tee-Object "$result\log.txt" -Append

# Whether the New Project window lists the templates that `dotnet new install` brought.
"== New Project"
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$new = Start-Process $studio.productPath -PassThru; Start-Sleep 45; Picture 'start'
try {
    $root = [Windows.Automation.AutomationElement]::FromHandle((Get-Process -Id $new.Id).MainWindowHandle)
    function Named($from) { $from.FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name } | Where-Object { $_ } | Select-Object -Unique -First 60 }
    'window: ' + ((Named $root) -join ' | ')
    $button = $root.FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition) | Where-Object { $_.Current.Name -match 'new project' } | Select-Object -First 1
    if ($button) {
        $button.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke(); Start-Sleep 25; Picture 'new-project'
        [Windows.Forms.SendKeys]::SendWait('Excel'); Start-Sleep 10; Picture 'new-project-excel'
        $root = [Windows.Automation.AutomationElement]::FromHandle((Get-Process -Id $new.Id).MainWindowHandle)
        'window: ' + ((Named $root) -join ' | ')
    }
} catch { "the New Project window was not read: $_" }
Stop-Process $new -Force -ErrorAction SilentlyContinue
"$failed wrong"; exit $failed
