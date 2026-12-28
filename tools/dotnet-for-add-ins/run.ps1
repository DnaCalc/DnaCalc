# On a Windows machine that is thrown away: which .NET add-ins get in DNA Calc. It REMOVES the whole PC's .NET. Never run it on a real PC.
param([Parameter(Mandatory)] [string] $Repository)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'This removes .NET from the PC. It is only for a GitHub machine.' }
$here = $PSScriptRoot; $work = Join-Path $env:RUNNER_TEMP 'net'; New-Item -ItemType Directory -Force $work | Out-Null
function Native([scriptblock] $do) { & $do; if ($LASTEXITCODE) { throw "exit code $LASTEXITCODE from $do" } }

# Build while the machine still has its .NET.
Native { dotnet build "$here\addin" -c Release -o "$work\bin" }
Native { dotnet build "$here\server" -c Release -o "$work\server" }
Invoke-WebRequest 'https://api.nuget.org/v3-flatcontainer/exceldna.addin/1.9.0/exceldna.addin.1.9.0.nupkg' -OutFile "$work\addin.zip"
Expand-Archive "$work\addin.zip" "$work\exceldna"
foreach ($v in 8, 10) {
    $to = New-Item -ItemType Directory "$work\net$v"
    Copy-Item "$work\exceldna\tools\net6.0-windows7.0\ExcelDna64.xll" "$to\Net$v.xll"; Copy-Item "$work\bin\WhichNet.dll" $to
    "<DnaLibrary Name=""Net$v"" RuntimeVersion=""v$v.0""><ExternalLibrary Path=""WhichNet.dll"" LoadFromBytes=""true"" /></DnaLibrary>" | Set-Content "$to\Net$v.dna" -Encoding utf8
}
Push-Location $Repository
Native { cargo test -p calc-xll-host --lib --no-run }
Native { cargo test -p calc-com-host --features xll --lib --no-run }
$xll = (Get-ChildItem target\debug\deps\calc_xll_host-*.exe | Sort-Object LastWriteTime | Select-Object -Last 1).FullName
$com = (Get-ChildItem target\debug\deps\calc_com_host-*.exe | Sort-Object LastWriteTime | Select-Object -Last 1).FullName
Pop-Location

Invoke-WebRequest 'https://dot.net/v1/dotnet-install.ps1' -OutFile "$work\install.ps1"
$pc = "$env:ProgramFiles\dotnet"; $person = "$env:LOCALAPPDATA\Microsoft\dotnet"
Get-Process dotnet, MSBuild, VBCSCompiler -ErrorAction SilentlyContinue | Stop-Process -Force
Remove-Item Env:DOTNET_ROOT, Env:DOTNET_ROOT_X64 -ErrorAction SilentlyContinue
Rename-Item $pc 'dotnet-hidden'
if (Test-Path $person) { Remove-Item $person -Recurse -Force }
# The script's windowsdesktop has only the desktop part: no hostfxr.dll and no plain runtime.
function Install($folder, $channel) { foreach ($part in 'dotnet', 'windowsdesktop') { & "$work\install.ps1" -Runtime $part -Channel $channel -Architecture x64 -InstallDir $folder -NoPath }; if (-not (Test-Path "$folder\shared\Microsoft.WindowsDesktop.App\$channel*")) { throw "$channel is not in $folder" } }

$class = '{6D0C2C1E-5B0F-4B43-9C3B-2B6B7F2E9A11}'; $classes = 'HKCU:\Software\Classes'
New-Item "$classes\DnaCalcTest.WhichNet\CLSID" -Force -Value $class | Out-Null
$key = New-Item "$classes\CLSID\$class\InprocServer32" -Force -Value "$work\server\NetRtd.comhost.dll"
$key | New-ItemProperty -Name ThreadingModel -Value Both | Out-Null

$failed = 0
$env:DNACALC_ADDIN_LOG = "$work\log.txt"
# A failed start shows a message box, which would wait for ever: so each run has a minute.
function Run($name, $program, $test) {
    "== $name"
    $done = Start-Process $program "--ignored --nocapture $test" -NoNewWindow -PassThru -RedirectStandardOutput "$work\out.txt" -RedirectStandardError "$work\err.txt"
    $null = $done.Handle
    if (-not $done.WaitForExit(60000)) { $done.Kill(); $code = 'no end within a minute' } else { $code = $done.ExitCode }
    Get-Content "$work\out.txt", "$work\err.txt"; if (Test-Path $env:DNACALC_ADDIN_LOG) { Select-String -Path $env:DNACALC_ADDIN_LOG -Pattern "\.NET from" -Raw; Remove-Item $env:DNACALC_ADDIN_LOG }
    if ($code -ne 0) { $script:failed++; "WRONG: $code" } elseif (-not (Select-String 'Microsoft.NETCore.App' "$work\out.txt")) { $script:failed++; 'WRONG: the test did not run' } else { 'right' }
}
function AddIns($name, $add_ins) { $env:DNACALC_DOTNET_XLLS = $add_ins; Run $name $xll 'excel_dna_add_ins_get' }
function Server($name, $folder) { $env:DNACALC_DOTNET_SERVER = "DnaCalcTest.WhichNet=$work\server\NetRtd.txt=$folder"; Run $name $com 'a_net_rtd_server_gets' }

Install $person 10.0
AddIns 'Only the person has .NET (10)' "$work\net10\Net10.xll=$person"
Server 'Only the person has .NET (10): COM server' $person
Install $pc 8.0
AddIns 'Whole PC 8, person 10: add-in for 10' "$work\net10\Net10.xll=$person"
AddIns 'Whole PC 8, person 10: add-in for 8' "$work\net8\Net8.xll=$pc"
Server 'Whole PC 8, person 10: COM server for 10' $person
Install $pc 10.0
AddIns 'Both have 10: add-in for 10' "$work\net10\Net10.xll=$pc"
Server 'Both have 10: COM server for 10' $pc
if ($failed) { throw "$failed of 7 are wrong" }
'All 7 are right'
