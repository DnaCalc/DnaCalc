# Excel's answers to chosen cell-context cases, one case per session-host job, each with its own time limit,
# so a formula Excel never finishes is told from a slow one, and one that ends Excel is recorded (dc-4pn60).
# Run it through on-private-desktop.ps1.
#   -Cases   a case set (format dnacalc-cell-context/1); -Ids picks cases by id (default: all).
#   -Result  the answered set this writes.
#   -LimitSeconds  how long one case's job may run (workbook, entry, full calculation) before the host ends it.
#   -FreshExcel    run every case in a new Excel process (the host's fresh-required jobs), to repeat a case alone:
#                  without it the host reuses its Excel from case to case, so an earlier case's state can matter.
#                  Each Excel process leaves ~64 MB of Office logs in %LOCALAPPDATA%\Temp\Diagnostics\EXCEL: repeat one case, not a set.
# Each case runs cell-context-job.ps1 in the host's own Excel (tools/excel-session/README.md). A case whose job the
# host stopped at its deadline (the host writes deadline-<job>.json, ends the Excel it owns and exits) is answered
# {"outcome": "no-answer", "limit_seconds": N}, with the host's record beside it as excel_deadline. A case during
# which Excel's process ended (the job failed on a lost connection and the exact process the host owned is gone) is
# answered {"outcome": "excel-ended", "detail": <first line of the error>}, with excel_ended beside it. Either way
# the run goes on with a fresh Excel. A case whose fresh Excel did not start (as after a crash, when Excel's own
# recovery can hold the first start) is asked again, up to three times in all. A finished case carries
# excel_timing (entry_seconds, calculate_seconds) beside its answer. Any other failure stops the run: it is not
# evidence of what Excel does.
param([Parameter(Mandatory)][string]$Cases, [Parameter(Mandatory)][string]$Result,
    [ValidateRange(5, 600)][int]$LimitSeconds = 120, [string[]]$Ids, [string]$SessionDirectory, [switch]$FreshExcel)
$ErrorActionPreference = 'Stop'
if (-not $SessionDirectory) { $SessionDirectory = Join-Path $PSScriptRoot '../../target/excel-session-limited' }
$root = [IO.Path]::GetFullPath($SessionDirectory)
[void][IO.Directory]::CreateDirectory($root)
$submit = Join-Path $PSScriptRoot 'submit.ps1'
$job = Join-Path $PSScriptRoot 'cell-context-job.ps1'
$set = Get-Content -LiteralPath $Cases -Raw -Encoding utf8 | ConvertFrom-Json
$work = Join-Path $root ('limited-' + [DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfff'))
[void][IO.Directory]::CreateDirectory($work)
function Write-Set($Path, $Value) {
    [IO.File]::WriteAllText($Path, (ConvertTo-Json -InputObject $Value -Depth 30) + "`n", [Text.UTF8Encoding]::new($false))
}
function Copy-Case($Case) {
    $copy = [ordered]@{}
    foreach ($p in $Case.PSObject.Properties) { $copy[$p.Name] = $p.Value }
    return $copy
}
# One attempt at one case: @{kind = answered | no-answer | excel-ended | no-start | failed; case; text}.
function Ask-One($Case, [string]$In, [string]$Out) {
    $parameters = ConvertTo-Json -Compress -InputObject @{Cases = $In; Result = $Out}
    $failure = $null
    # submit.ps1 prints the receipt's path before it throws a failed job's own error, so keep what it printed.
    $printed = New-Object System.Collections.Generic.List[string]
    try {
        & $submit -SessionDirectory $root -Script $job -Parameters $parameters -TimeoutSeconds $LimitSeconds -FreshRequired:$FreshExcel |
            ForEach-Object { $printed.Add([string]$_) }
    }
    catch { $failure = $_.Exception.Message }
    if ($null -eq $failure) {
        $got = Get-Content -LiteralPath $Out -Raw -Encoding utf8 | ConvertFrom-Json
        return @{kind = 'answered'; case = $got.cases[0]; provenance = $got.capture_provenance
            text = "$(if ($got.cases[0].answer.outcome) { $got.cases[0].answer.outcome } else { $got.cases[0].answer.value }) in $($got.cases[0].excel_timing.calculate_seconds) s"}
    }
    $id = if ($failure -match 'evidence retained: (\S+)') { $Matches[1] } else { $null }
    if (-not $id) {
        foreach ($line in $printed) { if ($line -match 'receipt (.+receipt\.json)$') { $id = Split-Path -Leaf (Split-Path -Parent $Matches[1]) } }
    }
    if (-not $id) { return @{kind = 'failed'; text = $failure} }
    # The client may give up a moment before the host's own timer fires: wait for the host's record.
    $stopFile = Join-Path $root "deadline-$id.json"
    $receipt = Join-Path $root "completed/$id/receipt.json"
    $until = [DateTime]::UtcNow.AddSeconds(60)
    while (-not (Test-Path -LiteralPath $stopFile) -and -not (Test-Path -LiteralPath $receipt) -and [DateTime]::UtcNow -lt $until) {
        Start-Sleep -Milliseconds 250
    }
    if (Test-Path -LiteralPath $stopFile) {
        $copy = Copy-Case $Case
        $copy.answer = [ordered]@{outcome = 'no-answer'; limit_seconds = $LimitSeconds}
        $copy.excel_deadline = Get-Content -LiteralPath $stopFile -Raw -Encoding utf8 | ConvertFrom-Json
        return @{kind = 'no-answer'; case = $copy; text = "no answer within $LimitSeconds s"}
    }
    if (-not (Test-Path -LiteralPath $receipt)) { return @{kind = 'failed'; text = $failure} }
    if (Test-Path -LiteralPath $Out) {
        $got = Get-Content -LiteralPath $Out -Raw -Encoding utf8 | ConvertFrom-Json
        return @{kind = 'answered'; case = $got.cases[0]; provenance = $got.capture_provenance; text = [string]$got.cases[0].answer.value}
    }
    $record = Get-Content -LiteralPath $receipt -Raw -Encoding utf8 | ConvertFrom-Json
    $error1 = [string]$record.error
    $first = ($error1 -split "`r?`n")[0]
    if ($error1 -match 'did not expose its worksheet native object model|did not start|startup') {
        return @{kind = 'no-start'; text = $first}
    }
    # Excel's process ended during the case without our deadline: a lost connection (an RPC failure or a
    # disconnected object), and the exact process the host owned for it (PID and start time) is gone.
    $lost = $error1 -match '0x800706BE|0x800706BA|0x80010108|0x80010114|remote procedure call failed|RPC server is unavailable|disconnected from its clients'
    $owned = $record.excel
    $alive = $false
    if ($owned) {
        $process = Get-Process -Id ([int]$owned.pid) -ErrorAction SilentlyContinue
        $alive = $process -and $process.ProcessName -ieq 'EXCEL' -and $process.StartTime.ToUniversalTime().Ticks -eq [long]$owned.start_ticks
    }
    if ($record.success -eq $false -and $lost -and $owned -and -not $alive) {
        $copy = Copy-Case $Case
        $copy.answer = [ordered]@{outcome = 'excel-ended'; detail = $first}
        $copy.excel_ended = [ordered]@{job = $id; excel_pid = $owned.pid; excel_start_ticks = $owned.start_ticks
            started_utc = $record.started_utc; finished_utc = $record.finished_utc; error = $error1}
        return @{kind = 'excel-ended'; case = $copy; text = "Excel ended ($first)"}
    }
    return @{kind = 'failed'; text = $first}
}
$answered = New-Object System.Collections.Generic.List[object]
$provenance = $null
$n = 0
foreach ($case in $set.cases) {
    if ($Ids -and ($Ids -notcontains [string]$case.id)) { continue }
    $n++
    $in = Join-Path $work "case-$n.json"
    Write-Set $in ([ordered]@{format = $set.format; family = $set.family; layouts = $set.layouts; cases = @($case)})
    $outcome = $null
    for ($attempt = 1; $attempt -le 3; $attempt++) {
        $outcome = Ask-One $case $in (Join-Path $work "answer-$n-$attempt.json")
        if ($outcome.kind -ne 'no-start') { break }
        Write-Output "case $($case.id): Excel did not start ($($outcome.text)); asking again"
    }
    if ($outcome.kind -in @('no-start', 'failed')) { throw "case $($case.id): $($outcome.text)" }
    $answered.Add($outcome.case)
    if ($outcome.provenance -and $null -eq $provenance) { $provenance = $outcome.provenance }
    Write-Output "case $($case.id): $($outcome.text)"
}
$recorded = [ordered]@{}
if ($null -ne $provenance) { foreach ($p in $provenance.PSObject.Properties) { $recorded[$p.Name] = $p.Value } }
$recorded.limited_route = [ordered]@{service = 'tools/excel-session/cell-context-limited.ps1'; limit_seconds = $LimitSeconds
    one_case_per_job = $true; fresh_excel_per_case = [bool]$FreshExcel; timestamp = [DateTime]::UtcNow.ToString('o')}
Write-Set $Result ([ordered]@{format = $set.format; family = $set.family; layouts = $set.layouts; cases = $answered.ToArray(); capture_provenance = $recorded})
