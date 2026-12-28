<#
Installs a published DNA Calc for this user, tries it and takes it off again. For a Windows machine without DNA Calc, such as
one of GitHub's: it removes the installed one.

  .\Try-Installer.ps1 -Msi new.msi [-Before old.msi] -Script loan.vbs -Book book.xlsx

-Before is installed first and then replaced. Each check prints a line; the exit code is the number of those that failed.
#>
param(
    [Parameter(Mandatory = $true)][string]$Msi,
    [string]$Before,
    [Parameter(Mandatory = $true)][string]$Script,
    [Parameter(Mandatory = $true)][string]$Book
)
$ErrorActionPreference = 'Stop'
$script:failed = 0
$folder = Join-Path $env:LOCALAPPDATA 'Programs\DNA Calc'
$exe = Join-Path $folder 'dna-calc-desktop.exe'
$work = Join-Path ([IO.Path]::GetTempPath()) 'dna-installer-trial'
New-Item -ItemType Directory -Force $work | Out-Null

function Check([string]$what, [scriptblock]$body) {
    try {
        $said = & $body
        Write-Host "INSTALLER ok      $what $said"
    } catch {
        $script:failed++
        Write-Host "INSTALLER FAILED  $what`n$_"
    }
}

function Invoke-Installer([string]$switch, [string]$file) {
    $log = Join-Path $work 'msi.log'
    $run = Start-Process msiexec.exe -ArgumentList $switch, "`"$file`"", '/qn', '/norestart', '/l*v', "`"$log`"" -Wait -PassThru
    if ($run.ExitCode -ne 0) { throw "msiexec $switch ended with $($run.ExitCode)`n$((Get-Content $log -Tail 40) -join "`n")" }
}

Add-Type -Namespace Msi -Name Native -UsingNamespace System.Text -MemberDefinition @'
[DllImport("msi.dll", CharSet = CharSet.Unicode)] static extern uint MsiEnumProductsW(uint index, StringBuilder product);
[DllImport("msi.dll", CharSet = CharSet.Unicode)] static extern uint MsiGetProductInfoW(string product, string property, StringBuilder value, ref uint size);
public static string Product(uint index) {
    var product = new StringBuilder(39);
    return MsiEnumProductsW(index, product) == 0 ? product.ToString() : "";
}
public static string Info(string product, string property) {
    var value = new StringBuilder(1024);
    uint size = 1024;
    return MsiGetProductInfoW(product, property, value, ref size) == 0 ? value.ToString() : "";
}
'@

# The versions that Windows Installer lists for this user.
function Get-Installed {
    for ($at = 0; $product = [Msi.Native]::Product($at); $at++) {
        if ([Msi.Native]::Info($product, 'InstalledProductName') -eq 'DNA Calc') { [Msi.Native]::Info($product, 'VersionString') }
    }
}

# What a script answers in the page at this DevTools address.
function Get-FromPage([string]$address, [string]$script) {
    $socket = New-Object Net.WebSockets.ClientWebSocket
    $limit = New-Object Threading.CancellationTokenSource 10000
    try {
        $socket.ConnectAsync([uri]$address, $limit.Token).Wait()
        $ask = @{ id = 1; method = 'Runtime.evaluate'; params = @{ expression = $script; returnByValue = $true } } | ConvertTo-Json -Depth 5
        $bytes = [ArraySegment[byte]][Text.Encoding]::UTF8.GetBytes($ask)
        $socket.SendAsync($bytes, 'Text', $true, $limit.Token).Wait()
        $text = New-Object Text.StringBuilder
        $room = [ArraySegment[byte]](New-Object byte[] 65536)
        do {
            $part = $socket.ReceiveAsync($room, $limit.Token).Result
            [void]$text.Append([Text.Encoding]::UTF8.GetString($room.Array, 0, $part.Count))
        } until ($part.EndOfMessage)
        ($text.ToString() | ConvertFrom-Json).result.result.value
    } finally { $socket.Dispose() }
}

# The program is a window's program: its output comes only through files.
function Invoke-Program([string[]]$arguments) {
    $out = Join-Path $work 'out.txt'
    $err = Join-Path $work 'err.txt'
    $run = Start-Process $exe -ArgumentList $arguments -Wait -PassThru -RedirectStandardOutput $out -RedirectStandardError $err
    $said = (@(Get-Content $out) + @(Get-Content $err)) -join "`n"
    if ($run.ExitCode -ne 0) { throw "$arguments ended with $($run.ExitCode): $said" }
    $said
}

$Msi = (Resolve-Path $Msi).Path
$Script = (Resolve-Path $Script).Path
$Book = (Resolve-Path $Book).Path
if (@(Get-Installed).Count) { throw 'DNA Calc is installed here already.' }

if ($Before) {
    Check 'the older version installs' { Invoke-Installer '/i' (Resolve-Path $Before).Path; (Get-Item $exe).VersionInfo.FileVersion }
}
Check 'the version installs, for this user' { Invoke-Installer '/i' $Msi; (Get-Item $exe).VersionInfo.FileVersion }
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
