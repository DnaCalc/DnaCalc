# One owned-Excel job for rendering parity (dc-render-look): what Excel draws for each sheet of a
# workbook, read without a window, a screenshot or the clipboard. Opens the workbook read-only,
# calculates, and for every sheet records the used range's cells (displayed text, font name, size,
# bold, italic, underline, colour, fill, alignment, wrap, indent, orientation, merge area and the
# cell's rectangle in points), every column's width and every row's height (points and Excel's own
# units), the sheet's zoom, gridline and heading settings, and exports the sheet as PDF, in which Excel
# embeds the fonts it actually drew with (a font missing on this PC shows there as its substitute).
# Parameters (named, as submit.ps1 passes them): Source (the workbook), OutDir (a folder for the
# PDFs) and Result (the JSON this writes). No setting of Excel is changed, nothing is saved over the
# source and no dialog is answered. Each read records its own failure.
param($OwnedExcel, [string]$Source, [string]$OutDir, [string]$Result)
$ErrorActionPreference = 'Stop'
function Try-Read([scriptblock]$body) { try { return (& $body) } catch { return @{unread = $_.Exception.Message} } }
function Colour($value) { if ($null -eq $value -or $value -is [DBNull]) { return $null }; try { return ('{0:x6}' -f [int]$value) } catch { return [string]$value } }
$out = [ordered]@{source = $Source; sheets = @(); errors = @()}
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$book = $null
try {
    $book = $OwnedExcel.Workbooks.Open($Source, 0, $true)
    $OwnedExcel.CalculateFull()
    $index = 0
    foreach ($sheet in $book.Worksheets) {
        $index++
        $s = [ordered]@{index = $index; name = [string]$sheet.Name; visible = [int]$sheet.Visible; cells = @(); columns = @(); rows = @(); errors = @()}
        try {
            $used = $sheet.UsedRange
            $s.used = [string]$used.Address($false, $false)
            $s.standard_width = Try-Read { [double]$sheet.StandardWidth }
            $s.standard_height = Try-Read { [double]$sheet.StandardHeight }
            $lastCol = $used.Column + $used.Columns.Count - 1
            $lastRow = $used.Row + $used.Rows.Count - 1
            for ($c = 1; $c -le $lastCol; $c++) {
                $col = $sheet.Columns.Item($c)
                $s.columns += [ordered]@{column = $c; width_points = [double]$col.Width; column_width = [double]$col.ColumnWidth; hidden = [bool]$col.Hidden}
            }
            for ($r = 1; $r -le $lastRow; $r++) {
                $row = $sheet.Rows.Item($r)
                $s.rows += [ordered]@{row = $r; height_points = [double]$row.RowHeight; hidden = [bool]$row.Hidden}
            }
            foreach ($cell in $used.Cells) {
                $f = $cell.Font
                $text = [string]$cell.Text
                $hasValue = -not [string]::IsNullOrEmpty($text)
                $fill = $cell.Interior
                $merge = [bool]$cell.MergeCells
                if (-not $hasValue -and -not $merge -and [int]$fill.ColorIndex -eq -4142) { continue }
                $s.cells += [ordered]@{
                    address = [string]$cell.Address($false, $false)
                    text = $text
                    formula = $(if ([bool]$cell.HasFormula) { [string]$cell.Formula } else { $null })
                    font = [ordered]@{name = [string]$f.Name; size = [double]$f.Size; bold = [bool]$f.Bold; italic = [bool]$f.Italic; underline = [int]$f.Underline; strike = [bool]$f.Strikethrough; color = (Colour $f.Color)}
                    fill = $(if ([int]$fill.ColorIndex -eq -4142) { $null } else { [ordered]@{color = (Colour $fill.Color); pattern = [int]$fill.Pattern} })
                    align = [ordered]@{horizontal = [int]$cell.HorizontalAlignment; vertical = [int]$cell.VerticalAlignment; wrap = [bool]$cell.WrapText; shrink = [bool]$cell.ShrinkToFit; indent = [int]$cell.IndentLevel; orientation = [int]$cell.Orientation}
                    merge = $(if ($merge) { [string]$cell.MergeArea.Address($false, $false) } else { $null })
                    rect_points = @([double]$cell.Left, [double]$cell.Top, [double]$cell.Width, [double]$cell.Height)
                }
            }
            $pdf = Join-Path $OutDir ('sheet{0:d2}.pdf' -f $index)
            Try-Read { $sheet.ExportAsFixedFormat(0, $pdf, 0, $false, $false); $s.pdf = $pdf } | Out-Null
            if (-not $s.pdf) { $s.errors += 'pdf export failed' }
        } catch { $s.errors += $_.Exception.Message }
        $out.sheets += $s
    }
} catch { $out.errors += $_.Exception.Message }
finally { if ($book) { $book.Close($false) } }
$out | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $Result -Encoding utf8
return $out.errors.Count
