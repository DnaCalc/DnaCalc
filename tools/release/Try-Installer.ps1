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
$ErrorActionPreference = 'Stop'
$script:failed = 0
$folder = Join-Path $env:LOCALAPPDATA 'Programs\DNA Calc'
$exe = Join-Path $folder 'dna-calc-desktop.exe'
$work = Join-Path ([IO.Path]::GetTempPath()) 'dna-installer-trial'
New-Item -ItemType Directory -Force $work | Out-Null

function Check([string]$what, [scriptblock]$body) {
    try {
        $clock = [Diagnostics.Stopwatch]::StartNew()
        $said = & $body
        Write-Host "INSTALLER ok      $what $said [$([int]$clock.Elapsed.TotalSeconds) s]"
    } catch {
        $script:failed++
        Write-Host "INSTALLER FAILED  $what`n$_"
    }
}

# Waits for the end of a program, or stops it after three minutes.
function Wait-End($run, [string]$what) {
    # PowerShell knows the exit code only of a process whose handle was asked for.
    [void]$run.Handle
    if ($run.WaitForExit(180000)) { return }
    $open = (Get-Process | Where-Object ProcessName -match 'msiexec|dna-calc|WebView2|cmd' | ForEach-Object { "$($_.ProcessName) $($_.Id)" }) -join ', '
    Stop-Process -Id $run.Id -Force
    throw "$what didn't end in three minutes. There are $open`n$((Get-Content (Join-Path $work 'msi.log') -Tail 40 -ErrorAction SilentlyContinue) -join "`n")"
}

function Invoke-Installer([string]$switch, [string]$file) {
    $log = Join-Path $work 'msi.log'
    $run = Start-Process msiexec.exe -ArgumentList $switch, "`"$file`"", '/qn', '/norestart', '/l*v', "`"$log`"" -PassThru
    Wait-End $run "msiexec $switch"
    if ($run.ExitCode -ne 0) { throw "msiexec $switch ended with $($run.ExitCode)`n$((Get-Content $log -Tail 40) -join "`n")" }
}

Add-Type -Namespace Msi -Name Native -UsingNamespace System.Text -MemberDefinition @'
[DllImport("msi.dll", CharSet = CharSet.Unicode)] static extern uint MsiEnumProductsW(uint index, StringBuilder product);
[DllImport("msi.dll", CharSet = CharSet.Unicode)] static extern uint MsiGetProductInfoW(string product, string property, StringBuilder value, ref uint size);
[DllImport("msi.dll", CharSet = CharSet.Unicode)] static extern uint MsiOpenDatabaseW(string file, IntPtr how, out uint data);
[DllImport("msi.dll", CharSet = CharSet.Unicode)] static extern uint MsiDatabaseOpenViewW(uint data, string sql, out uint view);
[DllImport("msi.dll")] static extern uint MsiViewExecute(uint view, uint record);
[DllImport("msi.dll")] static extern uint MsiViewFetch(uint view, out uint record);
[DllImport("msi.dll")] static extern int MsiRecordGetInteger(uint record, uint field);
[DllImport("msi.dll")] static extern uint MsiDatabaseCommit(uint data);
[DllImport("msi.dll")] static extern uint MsiCloseHandle(uint handle);
static void Must(uint said, string what) {
    if (said != 0) throw new Exception(what + ": Windows Installer says " + said);
}
public static int Sql(string file, string[] lines) {
    uint data, view, record;
    int number = 0;
    Must(MsiOpenDatabaseW(file, (IntPtr)1, out data), file);
    try {
        foreach (var line in lines) {
            Must(MsiDatabaseOpenViewW(data, line, out view), line);
            try {
                Must(MsiViewExecute(view, 0), line);
                if (line.StartsWith("SELECT")) {
                    Must(MsiViewFetch(view, out record), line);
                    number = MsiRecordGetInteger(record, 1);
                    MsiCloseHandle(record);
                }
            } finally { MsiCloseHandle(view); }
        }
        Must(MsiDatabaseCommit(data), "commit");
    } finally { MsiCloseHandle(data); }
    return number;
}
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
    $run = Start-Process $exe -ArgumentList $arguments -PassThru -RedirectStandardOutput $out -RedirectStandardError $err
    Wait-End $run "$arguments"
    $said = (@(Get-Content $out) + @(Get-Content $err)) -join "`n"
    if ($run.ExitCode -ne 0) { throw "$arguments ended with $($run.ExitCode): $said" }
    $said
}

# The program, its folder and its entries, to see whether anything changed.
function Get-State {
    @(Get-ChildItem $folder -Recurse -File -ErrorAction SilentlyContinue | Sort-Object FullName | ForEach-Object { "$($_.FullName) $((Get-FileHash $_.FullName).Hash)" }) +
    "installed: $(Get-Installed)" +
    "folder: $((Get-ItemProperty 'HKCU:\Software\DNA Calc\DNA Calc' -ErrorAction SilentlyContinue).InstallDir)" +
    "opens with: $((Get-ItemProperty 'HKCU:\Software\Classes\DnaCalc.Workbook\shell\open\command' -ErrorAction SilentlyContinue).'(default)')" +
    "Start menu: $(Test-Path (Join-Path ([Environment]::GetFolderPath('Programs')) 'DNA Calc.lnk'))"
}

# The files that an installer holds, by name and hash.
function Get-Held([string]$file) {
    $to = Join-Path $work ([IO.Path]::GetRandomFileName())
    $run = Start-Process msiexec.exe -ArgumentList '/a', "`"$file`"", '/qn', "TARGETDIR=`"$to`"" -PassThru
    Wait-End $run 'msiexec /a'
    if ($run.ExitCode -ne 0) { throw "msiexec /a ended with $($run.ExitCode)" }
    $at = (Get-ChildItem $to -Recurse -Filter dna-calc-desktop.exe).DirectoryName
    Get-Hashes $at
}
function Get-Hashes([string]$at) {
    (Get-ChildItem $at -Recurse -File | ForEach-Object { "$($_.FullName.Substring($at.Length)) $((Get-FileHash $_.FullName).Hash)" } | Sort-Object) -join "`n"
}

# Runs SQL on an MSI, and gives the number in the first field of what it selects.
function Invoke-Sql([string]$file, [string[]]$sql) {
    $said = [Msi.Native]::Sql($file, $sql)
    if ($sql[-1] -like 'SELECT*') { $said }
}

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
    # Versions up to 0.3.0.20825 have the old version removed before the transaction. They are tried as they are made since.
    $removed = Invoke-Sql $Msi "SELECT ``Sequence`` FROM ``InstallExecuteSequence`` WHERE ``Action``='RemoveExistingProducts'"
    if ($removed -lt 1500) {
        Write-Host "INSTALLER note    this installer removes the old version at $removed, before the transaction. A changed copy is tried"
        $copy = Join-Path $work 'update.msi'
        Copy-Item $Msi $copy
        Invoke-Sql $copy "UPDATE ``InstallExecuteSequence`` SET ``Sequence``=1501 WHERE ``Action``='RemoveExistingProducts'"
        $Msi = $copy
    }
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
