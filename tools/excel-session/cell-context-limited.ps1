# Excel's answers to chosen cell-context cases, one case per session-host job, each with its own time limit,
# so a formula Excel never finishes is told from a slow one. Run it through on-private-desktop.ps1.
#   -Cases   a case set (format dnacalc-cell-context/1); -Ids picks cases by id (default: all).
#   -Result  the answered set this writes.
#   -LimitSeconds  how long one case's job may run (workbook, entry, full calculation) before the host ends it.
# Each case runs cell-context-job.ps1 in the host's own Excel (tools/excel-session/README.md). A case whose job the
# host stopped at its deadline (the host writes deadline-<job>.json, ends the Excel it owns and exits) is answered
# {"outcome": "no-answer", "limit_seconds": N}, with the host's record beside it as excel_deadline. A finished
# case carries excel_timing (entry_seconds, calculate_seconds) beside its answer. Any other failure stops the run:
# it is not evidence that Excel did not finish.
param([Parameter(Mandatory)][string]$Cases, [Parameter(Mandatory)][string]$Result,
    [ValidateRange(5, 600)][int]$LimitSeconds = 120, [string[]]$Ids, [string]$SessionDirectory)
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
$answered = New-Object System.Collections.Generic.List[object]
$provenance = $null
$n = 0
foreach ($case in $set.cases) {
    if ($Ids -and ($Ids -notcontains [string]$case.id)) { continue }
    $n++
    $in = Join-Path $work "case-$n.json"
    $out = Join-Path $work "answer-$n.json"
    Write-Set $in ([ordered]@{format = $set.format; family = $set.family; layouts = $set.layouts; cases = @($case)})
    $parameters = ConvertTo-Json -Compress -InputObject @{Cases = $in; Result = $out}
    $failure = $null
    try { [void](& $submit -SessionDirectory $root -Script $job -Parameters $parameters -TimeoutSeconds $LimitSeconds) }
    catch { $failure = $_.Exception.Message }
    if ($null -ne $failure) {
        # The client may give up a moment before the host's own timer fires: wait for the host's record.
        $id = if ($failure -match 'evidence retained: (\S+)') { $Matches[1] } else { $null }
        $stopFile = if ($id) { Join-Path $root "deadline-$id.json" } else { $null }
        $receipt = if ($id) { Join-Path $root "completed/$id/receipt.json" } else { $null }
        $until = [DateTime]::UtcNow.AddSeconds(60)
        while ($id -and -not (Test-Path -LiteralPath $stopFile) -and -not (Test-Path -LiteralPath $receipt) -and [DateTime]::UtcNow -lt $until) {
            Start-Sleep -Milliseconds 250
        }
        if ($id -and (Test-Path -LiteralPath $stopFile)) {
            $copy = Copy-Case $case
            $copy.answer = [ordered]@{outcome = 'no-answer'; limit_seconds = $LimitSeconds}
            $copy.excel_deadline = Get-Content -LiteralPath $stopFile -Raw -Encoding utf8 | ConvertFrom-Json
            $answered.Add($copy)
            Write-Output "case $($case.id): no answer within $LimitSeconds s"
            continue
        }
        if (-not ($id -and (Test-Path -LiteralPath $receipt) -and (Test-Path -LiteralPath $out))) {
            throw "case $($case.id): $failure"
        }
    }
    $got = Get-Content -LiteralPath $out -Raw -Encoding utf8 | ConvertFrom-Json
    $answered.Add($got.cases[0])
    if ($null -eq $provenance) { $provenance = $got.capture_provenance }
    Write-Output "case $($case.id): $($got.cases[0].answer.value) in $($got.cases[0].excel_timing.calculate_seconds) s"
}
$recorded = [ordered]@{}
if ($null -ne $provenance) { foreach ($p in $provenance.PSObject.Properties) { $recorded[$p.Name] = $p.Value } }
$recorded.limited_route = [ordered]@{service = 'tools/excel-session/cell-context-limited.ps1'; limit_seconds = $LimitSeconds
    one_case_per_job = $true; timestamp = [DateTime]::UtcNow.ToString('o')}
Write-Set $Result ([ordered]@{format = $set.format; family = $set.family; layouts = $set.layouts; cases = $answered.ToArray(); capture_provenance = $recorded})
