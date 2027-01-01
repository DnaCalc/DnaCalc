# Where a table goes: a sheet of any name, a quoted one, no sheet, a named cell, also where the name looks like a cell beyond the last column, and the first cell of a range.
Import-Module DnaCalc

$book = New-DnaWorkbook
$app = New-DnaApplication $book
$app.ActiveSheet.Name = 'Sales'
$app.Worksheets.Add().Name = "West Coast's"
[void]$app.ActiveWorkbook.Names.Add('Start', '=Sales!$H$4')
[void]$app.ActiveWorkbook.Names.Add('YTD2026', '=Sales!$K$4')

$item = 'milk', 'tea' | ForEach-Object { [pscustomobject]@{ Item = $_; Length = $_.Length } }
foreach ($place in 'Sales!C4', "'West Coast''s'!C4", 'E4', 'Start', 'YTD2026', 'Sales!C10:D20', 'Sales!$C$20') { $item | Export-DnaTable $book $place }
foreach ($area in 'Sales!C4:D6', "'West Coast''s'!C4:D6", 'E4:F6', 'Sales!H4:I6', 'Sales!K4:L6', 'Sales!C10:D12', 'Sales!C20:D22') {
    "${area}: $((Import-DnaTable $book $area | ForEach-Object { "$($_.Item) $($_.Length)" }) -join ', ')"
}
Set-DnaCell $book 'Sales!A1' '=COUNTA(B1:Z99)'
"cells filled on Sales: $(Get-DnaCell $book 'Sales!A1')"
Close-DnaWorkbook $book
