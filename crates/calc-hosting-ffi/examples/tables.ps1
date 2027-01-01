# Rows of a sheet as objects and back into cells: a number, an error, an empty cell and a date each arrive as they were.
Import-Module DnaCalc

$book = New-DnaWorkbook
Set-DnaCell $book A1:C5 @(('Item', 'Price', 'Sold'), ('bread', 18.5, $null), ('milk', 0, 46385), ('rice', $null, $null), ('tea', 21, 46386))
Set-DnaCell $book B3 '=1/0'
(New-DnaApplication $book).Range('C2:C5').NumberFormat = 'yyyy-mm-dd'
$rows = Import-DnaTable $book A1:C5
$rows | Export-DnaTable $book E1

foreach ($row in 2..5) {
    $price, $copy = (Get-DnaCell $book "B$row"), (Get-DnaCell $book "F$row")
    '{0}: {1} "{2}", {3} "{4}"' -f (Get-DnaCell $book "E$row"), $price.GetType().Name, $price, $copy.GetType().Name, $copy
}
Set-DnaCell $book A7 '=SUM(B2:B5)'
Set-DnaCell $book A8 '=SUM(F2:F5)'
"totals: $(Get-DnaCell $book A7), $(Get-DnaCell $book A8)"
Set-DnaCell $book A9 '=COUNTBLANK(F2:F5)+COUNTBLANK(G2:G5)'
"empty cells: $(Get-DnaCell $book A9)"
foreach ($row in Import-DnaTable $book E1:G5) { if ($row.Sold) { '{0} sold {1:yyyy-MM-dd}' -f $row.Item, $row.Sold } }

# A list with nothing at one place, as cells and as an argument.
Set-DnaCell $book I1:I3 @(1, $null, 3)
Set-DnaCell $book I4 '=COUNTBLANK(I1:I3)'
"empty in the list: $(Get-DnaCell $book I4)"
"their sum: $(Invoke-DnaFunction SUM @(1, $null, 3))"

# An object of another kind goes in as its text.
[pscustomobject]@{ Day = [DayOfWeek]::Friday; Version = [version]'1.2.3'; Done = $true } | Export-DnaTable $book K1
"text: $(Get-DnaCell $book K2), $(Get-DnaCell $book L2), $(Get-DnaCell $book M2)"
