# Asks Excel on this PC the questions in questions.tsv and writes its answers beside them. README.md says how.
param([string]$Out = (Join-Path $PSScriptRoot "answers-$(Get-Date -Format yyyyMMdd-HHmm).tsv"))
$ErrorActionPreference = 'Stop'
function Set-Value($Cell, $Value) { [void]$Cell.GetType().InvokeMember('Value2', [Reflection.BindingFlags]::SetProperty, $null, $Cell, @($Value)) }
function Form($Value) {
    if ($Value -is [double]) { return '0x{0:x16}' -f [BitConverter]::DoubleToInt64Bits($Value) }
    if ($null -eq $Value) { return 'empty' }
    return "$($Value.GetType().Name):$Value"
}
$rows = @(Import-Csv -LiteralPath (Join-Path $PSScriptRoot 'questions.tsv') -Delimiter "`t")
$cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
$excel = New-Object -ComObject Excel.Application
$text = New-Object System.Collections.Generic.List[string]
$same = 0; $ours = 0; $known = 0
try {
    $excel.DisplayAlerts = $false
    $book = $excel.Workbooks.Add()
    $sheet = $book.Worksheets.Item(1)
    $excel.Calculation = -4135 # manual
    $threads = $excel.MultiThreadedCalculation
    $text.Add("# processor: $($cpu.Manufacturer) $($cpu.Name)")
    $text.Add("# Excel: $($excel.Version).$($excel.Build) $($excel.OperatingSystem), calculation version $($excel.CalculationVersion), threads $($threads.Enabled) $($threads.ThreadCount)")
    $text.Add("# region: $((Get-Culture).Name), decimal separator $($excel.International(3))")
    $text.Add("id`tkind`tfunction`tformula`tcells`texcel_here`texcel_on_amd`tdna_calc_on_intel")
    foreach ($row in $rows) {
        [void]$sheet.Cells.Clear()
        foreach ($cell in $row.cells.Split(' ')) {
            $at, $bits = $cell.Split('=')
            Set-Value $sheet.Range($at) ([BitConverter]::Int64BitsToDouble([Convert]::ToInt64($bits.Substring(2), 16)))
        }
        # Column P is clear of every question's cells, and a longer answer has room beside and below it.
        $target = $sheet.Range('P1')
        $target.Formula2 = $row.formula
        $excel.CalculateFull()
        $answer = Form $target.Value2
        $text.Add((@($row.id, $row.kind, $row.function, $row.formula, $row.cells, $answer, $row.excel_on_amd, $row.dna_calc_on_intel) -join "`t"))
        if ($row.excel_on_amd) {
            $known++
            if ($answer -eq $row.excel_on_amd) { $same++ } elseif ($answer -eq $row.dna_calc_on_intel) { $ours++ }
        }
        if ($text.Count % 100 -eq 0) { Write-Host "$($text.Count) of $($rows.Count)" }
    }
}
finally {
    if ($book) { $book.Close($false) }
    $excel.Quit()
    [void][Runtime.InteropServices.Marshal]::ReleaseComObject($excel)
    [IO.File]::WriteAllLines($Out, $text, (New-Object Text.UTF8Encoding $false))
}
Write-Host "Processor: $($cpu.Name)"
Write-Host "Of $known questions with a known answer: $same as Excel on AMD, $ours as DNA Calc on Intel, $($known - $same - $ours) neither."
Write-Host "Answers: $Out"
