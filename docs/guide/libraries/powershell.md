# DNA Calc for PowerShell

Excel's functions, formulas and workbooks in PowerShell, without Excel, on Windows and Linux. It needs PowerShell 7.6 or later.
[What holds in every language](https://github.com/DnaCalc/DnaCalc/blob/master/docs/guide/libraries/README.md) is on its own page.

The module is not in the PowerShell Gallery yet. Download it from the [Releases page](https://github.com/DnaCalc/DnaCalc/releases)
and unpack it in your own folder for modules, the first one of `$env:PSModulePath`. This does so on Windows and on Linux:

```pwsh
Expand-Archive DnaCalc-PowerShell-*.zip ($env:PSModulePath -split [IO.Path]::PathSeparator)[0]
```

Versions before 0.3.1 work on Linux only.

## Functions

The parameters have the names of Excel's own, with completion. PowerShell keeps `-pv` for itself, so that one is `-pv_`.

```powershell
Import-Module DnaCalc
'{0:f2}' -f (Invoke-DnaFunction PMT -rate (0.0925 / 12) -nper 240 -pv_ -250000)
Invoke-DnaFunction XLOOKUP milk @('bread', 'milk') @(18.5, 21.99)
2, 4, 4, 5 | Invoke-DnaFunction STDEV.S
```

```text
2289.67
21.99
1.25830573921179
```

`Get-DnaFunction` lists the functions, with patterns.

```powershell
(Get-DnaFunction *IFS).Name -join ' '
(Get-DnaFunction XLOOKUP).Signature
(Get-DnaFunction XLOOKUP).Description
```

```text
AVERAGEIFS COUNTIFS IFS MAXIFS MINIFS SUMIFS
XLOOKUP(lookup_value, lookup_array, return_array, [if_not_found], [match_mode], [search_mode])
The item matching a search in one array, taken from another, with a fallback and match options
```

## A formula

```powershell
Invoke-DnaFormula '=SUM(A1:A3)*B1' -Cells @{ 'A1:A3' = 1, 2, 3; B1 = 10 }
Invoke-DnaFormula '=EDATE(DATE(2026,1,31),1)' -Format 'd mmm yyyy'
foreach ($step in Get-DnaFormulaStep '=IF(A1>10,A1*2,0)' -Cells @{ A1 = 12 }) { "$($step.Part) = $($step.Value)" }
```

```text
60
28 Feb 2026
    A1 = 12
  A1>10 = True
    A1 = 12
  A1*2 = 24
IF(A1>10,A1*2,0) = 24
```

## A workbook

```powershell
$book = New-DnaWorkbook
Set-DnaCell $book A1:B3 @(('Amount', 250000), ('Months', 240), ('Rate', 0.0925))
Set-DnaCell $book B4 '=PMT(B3/12, B2, -B1)'
'{0:f2}' -f (Get-DnaCell $book B4)
Save-DnaWorkbook $book loan.xlsx

$again = Open-DnaWorkbook loan.xlsx
'{0:f2}' -f (Get-DnaCell $again Sheet1!B4)
Close-DnaWorkbook $again
```

```text
2289.67
2289.67
```

## Tables of objects

`Export-DnaTable` writes objects with their property names as headings, and `Import-DnaTable` reads rows as objects.

```powershell
$sales = New-DnaWorkbook
[pscustomobject]@{ Item = 'bread'; Amount = 18.5 }, [pscustomobject]@{ Item = 'milk'; Amount = 21.99 } | Export-DnaTable $sales A1
Set-DnaCell $sales D1 '=SUM(B2:B3)'
Get-DnaCell $sales D1
(Import-DnaTable $sales A1:B3 | Where-Object Amount -gt 20).Item
```

```text
40.49
milk
```

## A function of your own

```powershell
Register-DnaFunction RATE_FOR { param($score) if ($score -ge 700) { 0.0925 } else { 0.115 } }
Set-DnaCell $book B3 '=RATE_FOR(640)'
'{0:f2}' -f (Get-DnaCell $book B4)
```

```text
2666.07
```

## Excel's object model

`New-DnaApplication` gives Excel's `Application` for a workbook. A script for Excel mostly works with it when that takes the
place of `New-Object -ComObject Excel.Application`.

```powershell
$excel = New-DnaApplication $book
$excel.Range('B4').NumberFormat = '#,##0.00'
$excel.Range('B4').Text
$excel.ActiveWorkbook.Worksheets.Add().Name = 'Notes'
$excel.ActiveWorkbook.Worksheets.Count
```

```text
2,666.07
2
```

## Settings and errors

`$dna` is the engine of the session, and has every function as a method. `Import-Module DnaCalc -ArgumentList Amd` gives
the last bits of AMD's processors on every machine, and `-ArgumentList Default, 2611` the answers of that version of Excel. An Excel error is a value; a call that DNA Calc refuses is an error of
PowerShell.

```powershell
"$($dna.SUM(1, 2, 3))"
Set-DnaCell $book E1 '=1/0'
"$(Get-DnaCell $book E1)"
try { Get-DnaCell $book NoSuchSheet!A1 } catch { "refused: $($_.Exception.InnerException.Message)" }
```

```text
6
ExcelErrorDiv0
refused: "NoSuchSheet!A1" names no cells of this workbook
```

A cell that DNA Calc cannot calculate yet gives a value of its own kind, which is not an empty cell. `$book.Why` has the reason.

```powershell
Set-DnaCell $book E2 '=STOCKHISTORY("MSFT", 46000)'
"$(Get-DnaCell $book E2) $((Get-DnaCell $book E2) -is [DnaCalc.DnaCalcUnsupported]) $($null -ne $book.Why('E2'))"
```

```text
unsupported True True
```

So is a call on a workbook that is closed.

```powershell
try { Get-DnaCell $again A1 } catch { "refused: $($_.Exception.InnerException.Message)" }
```

```text
refused: the workbook is closed
```

`Get-Help Invoke-DnaFunction -Examples` and the like show more for each command.
