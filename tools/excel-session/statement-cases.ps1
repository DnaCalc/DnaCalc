# Replay only the source-linked engine cases. -FreshExcel takes new readings of
# the same workbooks in a scratch directory. It never replaces the fixtures.
[CmdletBinding()]
param(
    [ValidateSet('all', 'cw', 'ms', 'deep', 'gc', 'lo', 'gist', 'creator', 'other')] [string]$Group = 'all',
    [switch]$FreshExcel,
    [switch]$DismissCatalogError,
    [switch]$Strict
)
$ErrorActionPreference = 'Stop'
$previousSession = $env:DNACALC_EXCEL_SESSION
$previousDismiss = $env:DNACALC_EXCEL_DISMISS_CATALOG_ERROR
Push-Location (Join-Path $PSScriptRoot '../..')
try {
    $fixtures = 'crates/calc-host/tests/fixtures/engine'
    $run = Join-Path $PWD ('target/statements/' + [guid]::NewGuid().ToString('N'))
    $root = Join-Path $run 'cases'
    $out = Join-Path $run 'comparison'
    $deep = @('gc', 'lo', 'gist', 'creator', 'other')
    $groups = switch ($Group) {
        'all' { @('cw', 'ms') + $deep }
        'deep' { $deep }
        default { $Group }
    }
    $record = Get-Content "$fixtures/summary.json" -Raw | ConvertFrom-Json -AsHashtable
    $names = @($record.cases.Keys | Where-Object { ($_ -split '-', 2)[0] -in $groups })
    if (!$names.Count) { throw 'No statement cases in the engine summary.' }
    Write-Host "Run directory $run"
    foreach ($name in $names) {
        $dest = New-Item -ItemType Directory -Path (Join-Path $root $name)
        foreach ($file in 'scenario.json', 'book.xlsx', 'excel.json') {
            if ($FreshExcel -and $file -eq 'excel.json') { continue }
            Copy-Item -LiteralPath "$fixtures/$name/$file" -Destination $dest.FullName
        }
    }
    if ($FreshExcel) {
        if (!$IsWindows) { throw 'Fresh readings require Excel for Windows.' }
        $env:DNACALC_EXCEL_SESSION = Join-Path $run 'session'
        $env:DNACALC_EXCEL_DISMISS_CATALOG_ERROR = [int]$DismissCatalogError.IsPresent
        # Pass the generated absolute path through the environment so that it
        # survives both PowerShell command lines, including paths with spaces.
        $command = @'
& {
    $ErrorActionPreference = 'Stop'
    $base = Split-Path $env:DNACALC_EXCEL_SESSION
    try {
        & tools/excel-session/scenario-job.ps1 -Cases (Join-Path $base 'cases') -OutDirectory (Join-Path $base 'raw') -Install -Lane statements
    } finally {
        & tools/excel-session/submit.ps1 -Stop
    }
}
'@
        & pwsh -NoProfile -File "$PSScriptRoot/on-private-desktop.ps1" -Command $command `
            -Log "$run/job.log" -GuardOut "$run/guard.json" -SessionRoot $env:DNACALC_EXCEL_SESSION `
            -DesktopName ('DnaCalc' + (Split-Path $run -Leaf))
        if ($LASTEXITCODE) { throw "Excel session failed. See $run/job.log and $run/session." }
        $job = Get-Content "$run/raw/scenario-job.json" -Raw | ConvertFrom-Json
        if ($job.fatal -or $job.cases.Count -ne $names.Count) { throw "Incomplete Excel run in $run/raw" }
        foreach ($case in $job.cases) {
            if ($case.error -or $case.step_errors -or $case.close_error) {
                throw "Excel failed in $($case.case). See $run/raw/scenario-job.json"
            }
        }
    }
    & cargo xtask scenario --root $root --out $out
    if ($LASTEXITCODE) { throw 'Scenario replay failed.' }
    $report = Get-Content "$out/summary.json" -Raw | ConvertFrom-Json
    if ($report.total.cases -ne $names.Count -or $report.awaiting_excel_reading.Count) {
        throw "Incomplete replay in $out"
    }
    $counts = $report.total.counts
    if ($Strict -and ($counts.fail -or $counts.constants_differing -or
            $counts.formula_texts_differing -or $counts.spilled_differing -or $counts.sheet_lists_differing)) {
        throw "Differences found. See $out"
    }
} finally {
    $env:DNACALC_EXCEL_SESSION = $previousSession
    $env:DNACALC_EXCEL_DISMISS_CATALOG_ERROR = $previousDismiss
    Pop-Location
}
