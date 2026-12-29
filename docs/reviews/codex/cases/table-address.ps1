# The same destination before and after renaming the only sheet.
param([string] $Module = 'DnaCalc', [string] $Folder = 'target')
$ErrorActionPreference = 'Stop'
Import-Module $Module
$book = New-DnaWorkbook
$app = New-DnaApplication $book
$row = [pscustomobject]@{ Item = 'Milk'; Amount = 17 }
foreach ($address in 'Sheet1!C4','C4','Sales!C4') {
    if ($address -eq 'C4') { $app.ActiveSheet.Name = 'Sales' }
    $area = "$($app.ActiveSheet.Name)!C4:D5"
    Set-DnaCell $book $area @(('Item','Amount'), ('Bread',29))
    if ((Import-DnaTable $book $area).Amount -ne 29) { throw 'Qualified address control failed' }
    try { $row | Export-DnaTable $book $address }
    finally {
        $result = Import-DnaTable $book $area
        "$address on $($app.ActiveSheet.Name) : $($result | ConvertTo-Json -Compress)"
    }
    if ($result.Amount -ne 17 -or $result.Item -ne 'Milk') { throw 'Export missed the row' }
}
Close-DnaWorkbook $book
