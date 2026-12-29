# PowerShell 7.6, DnaCalc 0.3.1. Compare the same appointment in both calendars.
param([string] $Module = 'DnaCalc', [string] $Folder = 'target')
$ErrorActionPreference = 'Stop'
Import-Module $Module
$date = [datetime]'2026-02-07T12:00:00'
foreach ($use1904 in $false, $true) {
    $book = New-DnaWorkbook
    $app = New-DnaApplication $book
    $app.ActiveWorkbook.Date1904 = $use1904
    Set-DnaCell $book A1 'Due'
    Set-DnaCell $book A2 '=DATE(2026,2,7)+0.5'
    $app.Range('A2').NumberFormat = 'yyyy-mm-dd hh:mm:ss'
    $row = Import-DnaTable $book A1:A2
    if ($row.Due -ne $date) { throw 'Source date changed' }
    $row | Export-DnaTable $book B1
    Set-DnaCell $book C2 $row.Due
    $app.Range('D2').Value = $row.Due
    Set-DnaCell $book E2 '=B2-A2'
    $file = Join-Path (New-Item -ItemType Directory -Force $Folder).FullName "due-$([guid]::NewGuid()).xlsx"
    Save-DnaWorkbook $book $file
    Close-DnaWorkbook $book

    $book = Open-DnaWorkbook $file
    $source, $copy, $scalar, $model, $days = foreach ($at in 'A2','B2','C2','D2','E2') { Get-DnaCell $book $at }
    $after = (Import-DnaTable $book B1:B2).Due
    Close-DnaWorkbook $book
    "1904=$use1904 : $source -> $copy ($($after.ToString('s'))); Set-DnaCell $scalar; Range.Value $model; days $days; $file"
    if ($model -ne $source) { throw 'Range.Value control failed' }
    if ($after -ne $date -or $days -ne 0 -or $copy -ne $source -or $scalar -ne $source) {
        throw 'A copy within the workbook must keep the appointment.'
    }
}
