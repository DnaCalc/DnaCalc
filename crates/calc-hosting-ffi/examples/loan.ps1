# A workbook as the model, a function of ours in it, its formula looked into, and Excel's object model for the looks. The same as
# loan.c, loan.py and Loan/Program.cs.
Import-Module DnaCalc

Register-DnaFunction RATE_FOR { param($score) if ($score -ge 700) { 0.0925 } else { 0.115 } }

$book = New-DnaWorkbook
Set-DnaCell $book A1:B3 @(('Amount', 250000), ('Months', 240), ('Score', 712))
Set-DnaCell $book A4 Payment
Set-DnaCell $book B4 '=PMT(RATE_FOR(B3)/12, B2, -B1)'
'payment at 712: {0:f2}' -f (Get-DnaCell $book B4)
Set-DnaCell $book B3 640
'payment at 640: {0:f2}' -f (Get-DnaCell $book B4)

Set-DnaCell $book B5 '=B4*B2-B1'
foreach ($step in Get-DnaFormulaStep B5 -Workbook $book) { '  {0} = {1:f2}' -f $step.Part.Trim(), $step.Value }

$excel = New-DnaApplication $book
$excel.Range('A1:A4').Font.Bold = $true
$excel.ActiveWorkbook.Worksheets.Add().Name = 'Notes'
"sheets: $($excel.ActiveWorkbook.Worksheets.Count), active: $($excel.ActiveSheet.Name)"
Save-DnaWorkbook $book loan-from-powershell.xlsx
