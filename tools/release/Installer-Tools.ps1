# What Try-Installer.ps1, Try-OpenUpdate.ps1 and Try-OneFolder.ps1 share: they read it with `.`, so its names become theirs.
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
    if ($run.ExitCode -ne 0) { throw "msiexec $switch ended with $($run.ExitCode)`n$(Get-Failure $log)" }
}

# What Windows Installer's log has before the action that failed, which is far above its end.
function Get-Failure([string]$log) {
    $lines = Get-Content $log
    $at = ($lines | Select-String 'Return value 3' | Select-Object -First 1).LineNumber
    $(if ($at) { $lines[([Math]::Max(0, $at - 30))..($at - 1)] } else { $lines | Select-Object -Last 40 }) -join "`n"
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

# The versions of a product that Windows Installer lists for this user.
function Get-Installed([string]$name = 'DNA Calc') {
    for ($at = 0; $product = [Msi.Native]::Product($at); $at++) {
        if ([Msi.Native]::Info($product, 'InstalledProductName') -eq $name) { [Msi.Native]::Info($product, 'VersionString') }
    }
}

# What the page at this DevTools address answers to a method.
function Invoke-Page([string]$address, [string]$method, $with) {
    $socket = New-Object Net.WebSockets.ClientWebSocket
    $limit = New-Object Threading.CancellationTokenSource 10000
    try {
        $socket.ConnectAsync([uri]$address, $limit.Token).Wait()
        $bytes = [ArraySegment[byte]][Text.Encoding]::UTF8.GetBytes((@{ id = 1; method = $method; params = $with } | ConvertTo-Json -Depth 5))
        $socket.SendAsync($bytes, 'Text', $true, $limit.Token).Wait()
        $text = New-Object Text.StringBuilder
        $room = [ArraySegment[byte]](New-Object byte[] 65536)
        do {
            $part = $socket.ReceiveAsync($room, $limit.Token).Result
            [void]$text.Append([Text.Encoding]::UTF8.GetString($room.Array, 0, $part.Count))
        } until ($part.EndOfMessage)
        ($text.ToString() | ConvertFrom-Json).result
    } finally { $socket.Dispose() }
}

# What a script answers in the page.
function Get-FromPage([string]$address, [string]$script) {
    (Invoke-Page $address 'Runtime.evaluate' @{ expression = $script; returnByValue = $true }).result.value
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

# A copy of an installer that fails as one of its last steps, when the old files are gone and the new ones are there.
function New-Failing([string]$file) {
    $fails = Join-Path $work 'fails.msi'
    Copy-Item $file $fails -Force
    Invoke-Sql $fails "INSERT INTO ``CustomAction`` (``Action``,``Type``,``Source``,``Target``) VALUES ('FailsHere',1058,'TARGETDIR','cmd.exe /c exit 1')",
        "INSERT INTO ``InstallExecuteSequence`` (``Action``,``Sequence``) VALUES ('FailsHere',6590)"
    $fails
}

# The MSI, or a copy that removes the old version in the transaction. Versions up to 0.3.0.20825 have it removed before. They are
# tried as they are made since.
function Get-Changed([string]$file) {
    $removed = Invoke-Sql $file "SELECT ``Sequence`` FROM ``InstallExecuteSequence`` WHERE ``Action``='RemoveExistingProducts'"
    if ($removed -ge 1500) { return $file }
    Write-Host "INSTALLER note    this installer removes the old version at $removed, before the transaction. A changed copy is tried"
    $copy = Join-Path $work 'update.msi'
    Copy-Item $file $copy
    Invoke-Sql $copy "UPDATE ``InstallExecuteSequence`` SET ``Sequence``=1501 WHERE ``Action``='RemoveExistingProducts'"
    $copy
}
