# Submit to the owned Excel session with submit.ps1. This packet contains original VBA.
param($OwnedExcel, [Parameter(Mandatory)][string]$Packet, [Parameter(Mandatory)][string]$Answers)

$ErrorActionPreference = 'Stop'
$app = $OwnedExcel
$packetPath = (Resolve-Path -LiteralPath $Packet).Path
$answerPath = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Answers)
if (Test-Path -LiteralPath $answerPath) { throw "Use a fresh answers directory: $answerPath" }
$cases = @(Import-Csv -LiteralPath (Join-Path $packetPath 'cases.tsv') -Delimiter "`t")
$controls = $cases | Group-Object group | ForEach-Object {
    [pscustomobject]@{ group = $_.Name; macro = 'baseline'; input_sha256 = $_.Group[0].input_sha256 }
}
foreach ($case in $cases) {
    if ($case.group -cnotmatch '^[a-z0-9]+$' -or $case.macro -cnotmatch '^[A-Za-z][A-Za-z0-9]+$') {
        throw 'Invalid group or VBA entry name in the packet'
    }
}
foreach ($group in $controls) {
    $source = Join-Path $packetPath ($group.group + '.xlsm')
    $hash = (Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($hash -ne $group.input_sha256) { throw "Input hash mismatch: $source" }
}
$original = @{ alerts = $app.DisplayAlerts; events = $app.EnableEvents }
$version = @{ version = [string]$app.Version; build = [string]$app.Build; culture = (Get-Culture).Name }
try {
    $app.EnableEvents = $false
    foreach ($case in @($controls) + $cases) {
        $folder = Join-Path $answerPath "$($case.group)--$($case.macro)"
        New-Item -ItemType Directory -Force $folder | Out-Null
        $name = $case.group + '.xlsm'
        $inputBook = Join-Path $folder $name
        $saved = Join-Path $folder 'saved.xlsm'
        Copy-Item -LiteralPath (Join-Path $packetPath $name) -Destination $inputBook
        Copy-Item -LiteralPath (Join-Path $packetPath 'stock.txt') -Destination $folder
        $record = [ordered]@{
            application = 'Microsoft Excel'; excel = $version
            input_sha256 = $case.input_sha256; status = 'failed'; stage = 'open'
        }
        $book = $null
        try {
            $app.DisplayAlerts = $false
            $book = $app.Workbooks.Open($inputBook, 0, $false)
            $app.Calculation = -4105
            $book.Worksheets.Item('Data').Activate()
            $record.stage = 'run'
            if ($case.macro -cne 'baseline') {
                $app.Run("'$name'!ParityCases.$($case.macro)") | Out-Null
            }
            $record.status = 'complete'
        } catch {
            $record.error = $_.Exception.Message
        } finally {
            if ($null -ne $book) {
                try {
                    $app.DisplayAlerts = $false
                    $app.Calculate()
                    $book.SaveAs($saved, 52)
                    $record.saved_sha256 = (Get-FileHash -LiteralPath $saved -Algorithm SHA256).Hash.ToLowerInvariant()
                } catch {
                    $record.status = 'failed'
                    $record.save_error = $_.Exception.Message
                } finally {
                    try {
                        $app.CutCopyMode = 0
                        $book.Close($false)
                    } catch {
                        $record.status = 'failed'
                        $record.close_error = $_.Exception.Message
                    }
                }
            }
            $record | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $folder 'run.json') -Encoding utf8
        }
    }
} finally {
    $app.EnableEvents = $original.events
    $app.DisplayAlerts = $original.alerts
}
