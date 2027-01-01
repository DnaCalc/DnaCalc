# Run from the repository root with pwsh. Only generated workbooks enter the Excel job.
[CmdletBinding()]
param(
    [string]$Shapes='grid,spill,strips,resize,direct,index,hash',
    [string]$Rows='256,1024,4096',
    [string]$Columns='4',
    [ValidateRange(1,64)][int]$Threads=1,
    [ValidateRange(1,30)][int]$Runs=3,
    [ValidateRange(1,600)][int]$Seconds=45,
    [ValidateRange(128,8192)][int]$PrivateMiB=1536,
    [string]$Out="target/scale-$([guid]::NewGuid().ToString('N'))",
    [string]$Runner='target/perf/xtask-harness.exe',
    [switch]$Excel
)
$ErrorActionPreference='Stop'
if (!$IsWindows -or !(Test-Path tools/excel-session/submit.ps1)) {throw 'Use Windows pwsh at the repository root.'}
$exe=(Resolve-Path -LiteralPath $Runner).Path
$Out=[IO.Path]::GetFullPath($Out)
if(Test-Path -LiteralPath $Out){throw 'Choose a new output folder.'}
$points=foreach($shape in ($Shapes.Split(',')|Select-Object -Unique)){
    if($shape -cnotin 'grid','spill','strips','resize','direct','index','hash'){throw "Unknown shape $shape"}
    foreach($c in ($Columns.Split(',')|ForEach-Object {[int]$_}|Sort-Object -Unique)){
        foreach($n in ($Rows.Split(',')|ForEach-Object {[int]$_}|Sort-Object -Unique)){
            if($c -lt 1 -or $c -gt 1024 -or $n -lt 4 -or [long]$n*$c -gt 1000000){throw "Invalid dimensions $n x $c"}
            if($shape -in 'direct','index','hash' -and $c -lt 2){throw "$shape needs at least two columns"}
            [pscustomobject]@{shape=$shape;rows=$n;cols=$c}
        }
    }
}
$null=New-Item -ItemType Directory -Path $Out
$meta=[ordered]@{revision=(git rev-parse HEAD);exe_sha256=(Get-FileHash -LiteralPath $exe).Hash
    started=[datetime]::UtcNow.ToString('O');shapes=$Shapes;rows=$Rows;columns=$Columns
    threads=$Threads;runs=$Runs;seconds=$Seconds;private_mib=$PrivateMiB;excel=[bool]$Excel
    cpu=$env:PROCESSOR_IDENTIFIER;logical_cores=[Environment]::ProcessorCount;units='microseconds'}
$meta|ConvertTo-Json|Set-Content -LiteralPath "$Out/meta.json"
$jobs=[Collections.Generic.List[object]]::new()
$blocked=@{}
function Invoke-ScalePoint($Job){
    $psi=[Diagnostics.ProcessStartInfo]::new($exe)
    $psi.UseShellExecute=$false
    $psi.CreateNoWindow=$true
    $psi.RedirectStandardOutput=$true
    $psi.RedirectStandardError=$true
    foreach($v in 'bench','--surface',$Job.shape,$Job.rows,$Job.cols,$Threads,$Job.path){$psi.ArgumentList.Add([string]$v)}
    $clock=[Diagnostics.Stopwatch]::StartNew()
    $p=[Diagnostics.Process]::Start($psi)
    try {
        $stdout=$p.StandardOutput.ReadToEndAsync()
        $stderr=$p.StandardError.ReadToEndAsync()
        while(!$p.WaitForExit(80)){
            $p.Refresh()
            if($clock.Elapsed.TotalSeconds -gt $Seconds){throw "Exceeded $Seconds seconds"}
            if($p.PrivateMemorySize64 -gt $PrivateMiB*1MB){throw "Exceeded $PrivateMiB MiB private memory"}
        }
        if($clock.Elapsed.TotalSeconds -gt $Seconds){throw "Exceeded $Seconds seconds"}
        if($p.ExitCode){throw "Exit $($p.ExitCode) $($stderr.Result)"}
        $v=$stdout.Result|ConvertFrom-Json
        if($v.shape -ne $Job.shape -or $v.rows -ne $Job.rows -or $v.cols -ne $Job.cols){throw 'Unexpected runner output'}
        if($v.peak_private_bytes -gt $PrivateMiB*1MB){throw 'Peak exceeded memory budget'}
        return $v
    } finally {
        if(!$p.HasExited){$p.Kill($true);$p.WaitForExit()}
        $p.Dispose()
    }
}
$failed=$false
foreach($sample in 1..$Runs){
    foreach($point in $points){
        $key="$($point.shape)-$($point.cols)"
        $stem="$key-$($point.rows)-$sample"
        $job=[ordered]@{shape=$point.shape;cols=$point.cols;rows=$point.rows;sample=$sample;path="$Out/$stem.xlsx"}
        if($blocked.ContainsKey($key) -and $point.rows -ge $blocked[$key]){
            $job.reason='Skipped after smaller or equal point failed'
            $job|ConvertTo-Json -Compress|Add-Content "$Out/failures.jsonl"
            continue
        }
        try {
            $value=Invoke-ScalePoint $job
            $value|Add-Member -NotePropertyName sample -NotePropertyValue $sample
            $value|ConvertTo-Json -Depth 6 -Compress|Add-Content "$Out/dna.jsonl"
            $job.hash=(Get-FileHash -LiteralPath $job.path).Hash
            $jobs.Add($job)
            Write-Verbose "Verified $stem"
        } catch {
            $failed=$true
            $blocked[$key]=$job.rows
            $job.reason=$_.Exception.Message
            $job|ConvertTo-Json -Compress|Add-Content "$Out/failures.jsonl"
            Write-Warning "$stem $($job.reason)"
        }
    }
}
if(!$jobs.Count){throw "No successful points. See $Out/failures.jsonl"}
ConvertTo-Json -InputObject $jobs -Depth 5|Set-Content "$Out/jobs.json"
if($Excel){
    $previous=$env:DNACALC_EXCEL_SESSION
    $dismiss=$env:DNACALC_EXCEL_DISMISS_CATALOG_ERROR
    try {
        # The desktop guard matches this exact string in Excel's native command line.
        $env:DNACALC_EXCEL_SESSION=Join-Path $Out 'session'
        $env:DNACALC_EXCEL_DISMISS_CATALOG_ERROR='1'
        $command=@'
& {
    $ErrorActionPreference='Stop'
    $folder=Split-Path $env:DNACALC_EXCEL_SESSION
    try {
        $params=@{Folder=$folder}|ConvertTo-Json -Compress
        & tools/excel-session/submit.ps1 -Script (Resolve-Path tools/scale-suite/excel.ps1).Path -Parameters $params -Environment 'engine:scale' -TimeoutSeconds 900 -FreshRequired -LeakEvery 1000000
    } finally {
        & tools/excel-session/submit.ps1 -Stop
    }
}
'@
        & pwsh -NoProfile -File tools/excel-session/on-private-desktop.ps1 -Command $command -Log "$Out/job.log" -GuardOut "$Out/guard.json" -SessionRoot $env:DNACALC_EXCEL_SESSION -DesktopName ("DnaScale"+[guid]::NewGuid().ToString('N'))
        if($LASTEXITCODE){throw "Excel session failed. See $Out/job.log"}
        $guard=Get-Content "$Out/guard.json" -Raw|ConvertFrom-Json
        if($guard.exit -or $guard.findings -or $guard.foreground_hits -or $guard.visible_on_user_desktop -or !$guard.owned_pids){throw 'Excel guard failed'}
        $ok=if(Test-Path "$Out/excel.jsonl"){@(Get-Content "$Out/excel.jsonl").Count}else{0}
        $errors=if(Test-Path "$Out/excel-errors.jsonl"){@(Get-Content "$Out/excel-errors.jsonl").Count}else{0}
        if($ok+$errors -ne $jobs.Count){throw 'Incomplete Excel results'}
    } finally {
        $env:DNACALC_EXCEL_SESSION=$previous
        $env:DNACALC_EXCEL_DISMISS_CATALOG_ERROR=$dismiss
    }
}
& "$PSScriptRoot/report.ps1" -Folder $Out
if($failed -or (Test-Path "$Out/excel-errors.jsonl")){throw "Partial run. Review failures in $Out"}
