# Same two rows with and without one empty amount. PowerShell 7.6, DnaCalc 0.3.1.
param([string] $Module = 'DnaCalc', [string] $Folder = 'target')
$ErrorActionPreference = 'Stop'
Import-Module $Module
$failures = 0
foreach ($empty in 'None', 'B2', 'B3') {
    $book = New-DnaWorkbook
    Set-DnaCell $book A1:B3 @(('Item','Amount'), ('Milk',17), ('Bread',29))
    if ($empty -ne 'None') { Set-DnaCell $book $empty $null }
    $rows = Import-DnaTable $book A1:B3
    $data = [object[,]]::new(3,2)
    $data[0,0] = 'Item'; $data[0,1] = 'Amount'
    $data[1,0] = 'Milk'; $data[1,1] = 17
    $data[2,0] = 'Bread'; $data[2,1] = 29
    if ($empty -eq 'B2') { $data[1,1] = $null }
    if ($empty -eq 'B3') { $data[2,1] = $null }
    Set-DnaCell $book G1:H3 $data
    foreach ($r in 2,3) {
        if (!(Get-DnaCell $book "B$r").Equals((Get-DnaCell $book "H$r"))) { throw 'Array control failed' }
    }
    try { $rows | Export-DnaTable $book D1 }
    catch {
        "Blank $empty : $($_.Exception.Message)"
        $failures++
        Close-DnaWorkbook $book
        continue
    }
    $copy = Import-DnaTable $book D1:E3
    "Blank $empty : $($copy | ConvertTo-Json -Compress)"
    if (($rows | ConvertTo-Json -Compress) -ne ($copy | ConvertTo-Json -Compress)) { $failures++ }
    foreach ($r in 2,3) {
        if (!(Get-DnaCell $book "B$r").Equals((Get-DnaCell $book "E$r"))) { $failures++ }
    }
    Close-DnaWorkbook $book
}
if ($failures) { throw 'A row with a blank amount must still export with that cell empty.' }
