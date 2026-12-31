# Puts a new reading of Excel in the folder of an engine case. Where another build of Excel answered the same steps
# differently, its reading is kept beside the new one as excel-<build>.json (`cargo xtask scenario --build <build>`).
param([Parameter(Mandatory)][string]$Answer, [Parameter(Mandatory)][string]$CaseDirectory)
$ErrorActionPreference = 'Stop'
$current = Join-Path $CaseDirectory 'excel.json'
if (Test-Path -LiteralPath $current) {
    $before = Get-Content -LiteralPath $current -Raw | ConvertFrom-Json -AsHashtable
    $now = Get-Content -LiteralPath $Answer -Raw | ConvertFrom-Json -AsHashtable
    $build = [string]$before.environment.excel_build
    $said = { param($reading) @($reading.states | ForEach-Object { '{0} {1}' -f $_.digest, $_.error }) -join "`n" }
    if ($build -and $build -ne [string]$now.environment.excel_build -and
        $before.scenario_sha256 -eq $now.scenario_sha256 -and (& $said $before) -ne (& $said $now)) {
        $kept = Join-Path $CaseDirectory "excel-$build.json"
        if (!(Test-Path -LiteralPath $kept)) { Copy-Item -LiteralPath $current -Destination $kept }
    }
}
Copy-Item -LiteralPath $Answer -Destination $current -Force
