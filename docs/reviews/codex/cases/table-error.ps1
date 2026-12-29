# PowerShell 7.6, DnaCalc 0.3.1. A text spelling an error is a control.
param([string] $Module = 'DnaCalc', [string] $Folder = 'target')
$ErrorActionPreference = 'Stop'
Import-Module $Module
$failed = 0
foreach ($price in '=4+5', 'ExcelErrorDiv0', '=1/0', '=NA()', '=SQRT(-1)') {
    $book = New-DnaWorkbook
    Set-DnaCell $book A1:B3 @(('Item', 'Price'), ('Bread', 5), ('Milk', 17))
    Set-DnaCell $book B2 $price
    Set-DnaCell $book B4 '=SUM(B2:B3)'
    $rows = Import-DnaTable $book A1:B3
    $rows | Export-DnaTable $book D1
    Set-DnaCell $book E4 '=SUM(E2:E3)'
    Set-DnaCell $book G2 $rows[0].Price
    $file = Join-Path (New-Item -ItemType Directory -Force $Folder).FullName "prices-$([guid]::NewGuid()).xlsx"
    Save-DnaWorkbook $book $file
    Close-DnaWorkbook $book

    $book = Open-DnaWorkbook $file
    $source, $copy, $direct, $left, $right = foreach ($at in 'B2','E2','G2','B4','E4') { Get-DnaCell $book $at }
    Close-DnaWorkbook $book
    if (!$source.Equals($rows[0].Price) -or !$source.Equals($direct)) { throw 'Direct write control failed' }
    "$price : $($source.GetType().Name) -> $($copy.GetType().Name); totals $left -> $right; $file"
    if (!$source.Equals($copy) -or !$left.Equals($right)) { $failed++ }
}
if ($failed) { throw "$failed prices or totals changed" }
