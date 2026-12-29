# PowerShell 7.6, DnaCalc 0.3.1. Run in a fresh process. The workbook is new each time.
param([string] $Module = 'DnaCalc', [string] $Folder = 'target')
$ErrorActionPreference = 'Stop'
Import-Module $Module
$file = Join-Path (New-Item -ItemType Directory -Force $Folder).FullName "table-$([guid]::NewGuid()).xlsx"
$book = New-DnaWorkbook
Set-DnaCell $book A1:B2 @(('Item', 'Amount'), ('Bread', 29))
Set-DnaCell $book D1 '=SUM(B2)'
$app = New-DnaApplication $book
$original = $app.ActiveSheet
$sales = $app.ActiveWorkbook.Worksheets.Add()
$sales.Name = 'Sales'
Set-DnaCell $book 'Sales!A1:B2' @(('Client', 'Due'), ('Bob', 46060))
$sales.Range('B2').NumberFormat = 'yyyy-mm-dd'

$original.Activate()
$control = Import-DnaTable $book A1:B2
if ($control.Item -ne 'Bread' -or $control.Amount -ne 29) { throw 'Sheet1 control failed' }
$sales.Activate()
$sale = Import-DnaTable $book 'Sales!A1:B2'
if ($sale.Client -ne 'Bob' -or $sale.Due -ne [datetime]'2026-02-07') { throw 'Sales control failed' }
$row = Import-DnaTable $book A1:B2
"Active: $($app.ActiveSheet.Name); import: $($row | ConvertTo-Json -Compress)"

# Reset Sales to a number, then export one dated row to the active sheet.
$sales.Range('B2').NumberFormat = 'General'
Set-DnaCell $book 'Sales!B2' 85
if ((Get-DnaCell $book 'Sheet1!D1') -ne 29) { throw 'Wrong initial total' }
[pscustomobject]@{ Client = 'Ana'; Due = [datetime]'2026-02-07' } | Export-DnaTable $book A1
Save-DnaWorkbook $book $file
Close-DnaWorkbook $book
$book = Open-DnaWorkbook $file
$total = Get-DnaCell $book 'Sheet1!D1'
$old = Import-DnaTable $book 'Sheet1!A1:B2'
$new = Import-DnaTable $book 'Sales!A1:B2'
"Reopened Sheet1: $($old | ConvertTo-Json -Compress); total: $total"
"Reopened Sales: $($new | ConvertTo-Json -Compress); file: $file"
Close-DnaWorkbook $book
if ($row.Client -ne 'Bob' -or $row.Due -ne $sale.Due -or $total -ne 29 -or
    $old.Item -ne 'Bread' -or $new.Client -ne 'Ana' -or $new.Due -ne $sale.Due) {
    throw 'Import and export must each use one sheet for the entire row.'
}
