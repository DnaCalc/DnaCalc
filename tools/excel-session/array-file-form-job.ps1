# One owned-Excel job (dc-gev3i review): what Excel shows and saves for arrays held in a cell.
# Writes each case's Formula2 into a new workbook, calculates, records what each anchor and the
# cells below and right of it show (Text, Value2's type, HasSpill), then saves the workbook as
# .xlsx and .xlsb so their cell records and metadata or rich value parts can be read.
# Parameters: Cases (JSON array of {at, formula}), OutDir, Result.
param($OwnedExcel, [string]$Cases, [string]$OutDir, [string]$Result)
$ErrorActionPreference = 'Stop'
$list = Get-Content -LiteralPath $Cases -Raw -Encoding utf8 | ConvertFrom-Json
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$out = [ordered]@{cases = @(); errors = @()}
$book = $OwnedExcel.Workbooks.Add()
try {
    $sheet = $book.Worksheets.Item(1)
    foreach ($c in $list) { try { $sheet.Range($c.at).Formula2 = $c.formula } catch { $out.errors += "$($c.at): $($_.Exception.Message)" } }
    $OwnedExcel.CalculateFull()
    foreach ($c in $list) {
        $anchor = $sheet.Range($c.at)
        $cells = @()
        foreach ($dr in 0..3) { foreach ($dc in 0..3) {
            $cell = $anchor.Offset($dr, $dc)
            $v = $cell.Value2
            $cells += [ordered]@{at = [string]$cell.Address($false, $false); text = [string]$cell.Text; type = $(if ($null -eq $v) { 'null' } else { $v.GetType().Name }); value = [string]$v}
        } }
        $out.cases += [ordered]@{at = $c.at; formula = $c.formula; formula2 = [string]$anchor.Formula2; has_spill = [bool]$anchor.HasSpill; cells = $cells}
    }
    $book.SaveAs((Join-Path $OutDir 'arrays.xlsx'), 51)
    $book.SaveAs((Join-Path $OutDir 'arrays.xlsb'), 50)
} catch { $out.errors += $_.Exception.Message }
finally { $book.Close($false) }
$out | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $Result -Encoding utf8
return $out.errors.Count
