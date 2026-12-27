# One owned-Excel job for `tools/excel-session`: drives the cases of a folder in that Excel with model-drive.
# Parameters (named, as submit.ps1 passes them): Exe (model-drive.exe), Cases (a folder of `*.drive.json`),
# Out (a folder for the answers and times), Threads (1 for the reference values; 0 leaves Excel's own setting),
# Rounds, and Result (a JSON summary the host reads).
# Application.MultiThreadedCalculation is the owner's option, so it is put back as it was, whatever happens.
param($OwnedExcel, [string]$Exe, [string]$Cases, [string]$Out, [int]$Threads = 1, [int]$Rounds = 1, [string]$Result)
$ErrorActionPreference = 'Stop'
$setting = $OwnedExcel.MultiThreadedCalculation
$before = @{ enabled = $setting.Enabled; mode = $setting.ThreadMode; count = $setting.ThreadCount }
$load = (Get-CimInstance Win32_Processor | Measure-Object LoadPercentage -Average).Average
$code = $null
try {
    $arguments = @('run', $Cases, '--route', "excel:$($OwnedExcel.Hwnd)", '--out', $Out, '--rounds', $Rounds)
    if ($Threads -gt 0) { $arguments += @('--threads', $Threads) }
    $log = & $Exe @arguments 2>&1 | ForEach-Object { "$_" }
    $code = $LASTEXITCODE
} finally {
    # A count that is put switches to the manual mode, and either put switches the calculation on.
    if ($before.enabled -and $before.mode -eq 1) { $setting.ThreadCount = $before.count }
    $setting.ThreadMode = $before.mode
    $setting.Enabled = $before.enabled
}
$summary = [ordered]@{
    build = "$($OwnedExcel.Version).$($OwnedExcel.Build)"; threads = $Threads; code = $code
    processor_load_before = $load; setting = $before; log = $log
}
$summary | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $Result -Encoding utf8
