# On a Windows machine that is thrown away: Visual Studio opens an Excel-DNA project, starts DNA Calc with F5 and stops at a
# breakpoint in the add-in. It installs the published DNA Calc. There is no Excel here.
param([ValidateSet('net10.0-windows', 'net48', 'templates', 'excel-dna', 'excel-dna-net48')] [string] $Part)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'This installs programs and drives windows. It is only for a GitHub machine.' }
$here = $PSScriptRoot; $log = 'log.txt'; $work = Join-Path $env:RUNNER_TEMP 'vs'; $result = "$work\result"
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

# Excel-DNA with our change (migration/exceldna-visual-studio): its build writes the entry for DNA Calc. Its own tests run first.
$patched = $Part -like 'excel-dna*'; $preview = '1.10.0-preview6'
if ($patched) {
    $source = "$work\ExcelDna"; $change = "$here\..\..\migration\exceldna-visual-studio\dna-calc-launch-profile.patch"
    git clone -q -c core.autocrlf=false https://github.com/Excel-DNA/ExcelDna.git $source; git -C $source checkout -q 9f4798e4
    git -C $source apply $change; if ($LASTEXITCODE) { throw 'the change does not apply' }
    # The rest of the package is the published one, whose parts look for each other by their version.
    dotnet new classlib -o "$work\get" | Out-Null; dotnet add "$work\get" package ExcelDna.AddIn --version $preview --no-restore | Out-Null
    dotnet add "$work\get" package ExcelDna.AddIn --version $preview | Out-Null
    $package = "$env:USERPROFILE\.nuget\packages\exceldna.addin\$preview"; $tests = "$source\Source\Tests"
    New-Item -ItemType Directory -Force "$tests\.exceldna.addin" | Out-Null; Copy-Item "$package\tools" "$tests\.exceldna.addin" -Recurse
    dotnet build "$source\Source\ExcelDna.AddIn.Tasks" -c Release -v q -nologo -m:1 -p:AssemblyVersion=1.1.0.0; if ($LASTEXITCODE) { throw 'the change does not build' }
    # These tests look for Visual Studio 2022 and no other.
    $has2022 = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -version '[17.0,18.0)' -property installationPath
    if ($Part -eq 'excel-dna' -and $has2022) {
        # There is no Excel, and these tests only look at what is written: any program of 64 bits stands for it.
        $env:ExcelDnaExcelExePath = "$env:WINDIR\System32\notepad.exe"
        dotnet build "$tests\ExcelDna.AddIn.Tasks.IntegrationTests" -c Release -v q -nologo
        $console = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -find '**\TestPlatform\vstest.console.exe' | Select-Object -First 1
        $bin = "$tests\ExcelDna.AddIn.Tasks.IntegrationTests\bin\Release\net472"
        & $console "$bin\ExcelDna.AddIn.Tasks.IntegrationTests.dll" "/TestAdapterPath:$bin" '/TestCaseFilter:FullyQualifiedName~NET6LaunchSettingsTests' *>&1 | Tee-Object "$result\excel-dna-tests.txt" | Select-String '^\s*(Passed|Failed|Skipped|Total|Error)|No test' | ForEach-Object Line
        Say 'the tests of Excel-DNA' ((Get-Content "$result\excel-dna-tests.txt" -Raw) -match 'Test Run Successful')
        $env:ExcelDnaExcelExePath = $null
    }
    Copy-Item "$source\Package\ExcelDna.AddIn\build\ExcelDna.AddIn.targets" "$package\build"
    Copy-Item "$source\Source\ExcelDna.AddIn.Tasks\bin\Release\net462\ExcelDna.AddIn.Tasks.dll" "$package\tools\net462"
    Copy-Item "$source\Source\ExcelDna.AddIn.Tasks\bin\Release\net6.0-windows\ExcelDna.AddIn.Tasks.dll" "$package\tools\net6.0-windows7.0"
}

# The templates' projects, for the two kinds of .NET.
dotnet new install ExcelDna.Templates | Out-Null
function Project($name, $target) {
    $folder = "$work\$name"; dotnet new excelfunc -o $folder | Out-Null
    $file = "$folder\$name.csproj"
    (Get-Content $file -Raw).Replace('net6.0-windows', $target).Replace('<ImplicitUsings', '<LangVersion>latest</LangVersion><ImplicitUsings') | Set-Content $file
    if ($patched) { (Get-Content $file -Raw).Replace('*-*', $preview) | Set-Content $file }
    else { New-Item -ItemType Directory -Force "$folder\Properties" | Out-Null; @{ profiles = @{ 'DNA Calc' = @{ commandName = 'Executable'; executablePath = '%LOCALAPPDATA%\Programs\DNA Calc\dna-calc-desktop.exe'
        commandLineArgs = "--app --open `"$here\hello.xlsx`" --xll `"`$(TargetDir)$name-AddIn64.xll`"" } } } | ConvertTo-Json -Depth 5 | Set-Content "$folder\Properties\launchSettings.json" }
    dotnet new sln -o $folder -n $name | Out-Null; $solution = (Get-ChildItem $folder -Filter "$name.sln*").FullName; dotnet sln $solution add $file | Out-Null
    '<Project><PropertyGroup><ActiveDebugProfile>DNA Calc</ActiveDebugProfile></PropertyGroup></Project>' | Set-Content "$file.user"
}
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Running {
    [DllImport("ole32")] static extern int CLSIDFromProgID([MarshalAs(UnmanagedType.LPWStr)] string name, out Guid id);
    [DllImport("oleaut32", PreserveSig = false)] static extern void GetActiveObject(ref Guid id, IntPtr zero, [MarshalAs(UnmanagedType.IUnknown)] out object it);
    public static object Get(string name) { Guid id; Marshal.ThrowExceptionForHR(CLSIDFromProgID(name, out id)); object it; GetActiveObject(ref id, IntPtr.Zero, out it); return it; }
}
'@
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
    # As a person opens it. The program then says through COM what it does.
    $null = Start-Process $studio.productPath "`"$((Get-ChildItem "$work\$name" -Filter "$name.sln*").FullName)`"" -PassThru
    try {
        $dte = Ask { [Running]::Get("VisualStudio.DTE.$($version.Split('.')[0]).0") } 180
        Say 'the project opens' (Until { $dte.Solution.IsOpen -and $dte.Solution.Projects.Count -eq 1 } 120)
        Start-Sleep 20; Picture "$name-open"
        Ask { $dte.Solution.SolutionBuild.Build($true) } 300
        $xll = Get-ChildItem "$work\$name\bin" -Recurse -Filter "$name-AddIn64.xll" | Where-Object FullName -notmatch publish
        Say "Visual Studio built the add-in" $xll "$($xll.FullName)"
        if (-not $xll) { dotnet build "$work\$name" -v q -nologo | Select-Object -Last 20; & (Join-Path $studio.installationPath 'MSBuild\Current\Bin\MSBuild.exe') "$work\$name" /v:q /nologo | Select-Object -Last 20; throw 'there is nothing to debug' }
        Copy-Item "$work\$name\Properties\launchSettings.json" "$result\$name-launchSettings.json"
        Get-Content "$work\$name\Properties\launchSettings.json" -Raw
        $written = (Get-Content "$work\$name\Properties\launchSettings.json" -Raw | ConvertFrom-Json).profiles
        Say 'DNA Calc is in the launch profiles' $written.'DNA Calc'.executablePath
        if ($patched) {
            Say 'no entry for an Excel that is not there' (-not $written.Excel)
            # The function runs only where a sheet calls it.
            $file = "$work\$name\Properties\launchSettings.json"; (Get-Content $file -Raw).Replace('--app ', "--app --open \`"$("$here\hello.xlsx".Replace('\', '\\'))\`" ") | Set-Content $file
            Start-Sleep 5; Ask { $dte.Solution.SolutionBuild.Build($true) } 300
            Say 'what the developer changed stays' ((Get-Content $file -Raw) -match '--open')
        }
        $line = (Select-String -Path "$work\$name\MyFunctions.cs" -Pattern 'return "Hello').LineNumber
        Ask { $null = $dte.Debugger.Breakpoints.Add('', "$work\$name\MyFunctions.cs", $line) }
        $clock = [Diagnostics.Stopwatch]::StartNew()
        Ask { $dte.Debugger.Go($false) }
        $stopped = Until { $dte.Debugger.CurrentMode -eq 2 } 120
        Say 'F5 starts DNA Calc and stops in the function' $stopped "after $([int]$clock.Elapsed.TotalSeconds) s"
        Picture "$name-stopped"
        if ($stopped) {
            $script:value = ''; $null = Until { $script:value = $dte.Debugger.GetExpression('name', $false, 5000).Value; $script:value } 30; $value = $script:value
            Say 'the argument is there' ($value -match 'Visual Studio') $value
            if ($patched) { Say 'DNA Calc is told of the debugger' ((Ask { $dte.Debugger.GetExpression('System.Environment.GetEnvironmentVariable("DNACALC_DEBUGGING")', $false, 5000).Value }) -match '1') }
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
# The very first start asks the person to sign in, unless a program made it.
$first = New-Object -ComObject "VisualStudio.DTE.$($version.Split('.')[0]).0"
Ask { $first.MainWindow.Visible = $true }; Start-Sleep 20; Ask { $first.Quit() }
$first = $null; [GC]::Collect(); $null = Until { -not (Get-Process devenv -ErrorAction SilentlyContinue) } 40

if ($Part -ne 'templates') {
    $target = if ($Part -eq 'excel-dna') { 'net10.0-windows' } else { $Part -replace 'excel-dna-', '' }
    $name = "Try$($target.Split('.')[0])"; Project $name $target
    Trial $name *>&1 | Tee-Object "$result\$log"
    "$failed wrong"; exit $failed
}

# Whether the New Project window lists the templates that `dotnet new install` brought.
"== New Project"
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$new = Start-Process $studio.productPath -PassThru; Start-Sleep 45; Picture 'start'
try {
    $root = [Windows.Automation.AutomationElement]::FromHandle((Get-Process -Id $new.Id).MainWindowHandle)
    function Named($from) { $from.FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name } | Where-Object { $_ } | Select-Object -Unique }
    'window: ' + ((Named $root) -join ' | ')
    $button = $root.FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition) | Where-Object { $_.Current.Name -match 'new project' } | Select-Object -First 1
    if ($button) {
        $button.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke(); Start-Sleep 25; Picture 'new-project'
        $root = [Windows.Automation.AutomationElement]::FromHandle((Get-Process -Id $new.Id).MainWindowHandle)
        ($root.FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition) | Where-Object { $_.Current.Name -match 'Search for templates' } | Select-Object -First 1).SetFocus()
        [Windows.Forms.SendKeys]::SendWait('Excel-DNA'); Start-Sleep 10; Picture 'new-project-excel'
        $root = [Windows.Automation.AutomationElement]::FromHandle((Get-Process -Id $new.Id).MainWindowHandle)
        'found: ' + ((Named $root | Where-Object { $_ -match 'Excel' }) -join ' | ')
    }
} catch { "the New Project window was not read: $_" }
Stop-Process $new -Force -ErrorAction SilentlyContinue
"$failed wrong"; exit $failed
