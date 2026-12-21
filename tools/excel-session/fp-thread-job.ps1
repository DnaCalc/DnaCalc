# One owned-Excel job (dc-c6431 follow-up, FREQUENCY and subnormal answers that change between runs):
# does Excel give different answers to the same workbook with multi-threaded calculation on and off?
# For each layout and each calculation mode it builds one workbook with one sheet per formula (the
# layout's cells, the formula at AC1, as the answer service builds a sheet case), then runs
# CalculateFull `repeats` times and records AC1:AC3 and the G1:G4 cells of every sheet after each.
# Parameters (named, as submit.ps1 passes them): Cases (JSON: layouts {name: {cell: {f|v|b|n}}},
# formulas, modes from off / mt4 / auto, repeats) and Result (the JSON this writes).
# The thread settings in force at the start are put back at the end, whatever happens.
param($OwnedExcel, [string]$Cases, [string]$Result)
$ErrorActionPreference = 'Stop'
$spec = Get-Content -Raw -LiteralPath $Cases | ConvertFrom-Json
$x = $OwnedExcel
$mtc = $x.MultiThreadedCalculation
$was = [ordered]@{enabled = [bool]$mtc.Enabled; mode = [int]$mtc.ThreadMode; count = [int]$mtc.ThreadCount}
$out = [ordered]@{started = (Get-Date).ToString('o'); settings_before = $was; processors = [Environment]::ProcessorCount; runs = @(); errors = @()}
function Cell-Text($v) {
    if ($null -eq $v -or $v -is [DBNull]) { return 'empty' }
    if ($v -is [double]) { return ('0x{0:x16}' -f [BitConverter]::DoubleToInt64Bits($v)) }
    if ($v -is [int]) { return ('error:{0}' -f $v) }
    if ($v -is [bool]) { return ('logical:{0}' -f $v) }
    return ('text:{0}' -f $v)
}
function Read-Block($range) {
    $v = $range.Value2
    if ($v -is [array]) { return @($v | ForEach-Object { Cell-Text $_ }) }
    return @(Cell-Text $v)
}
try {
    foreach ($layoutName in $spec.layouts.PSObject.Properties.Name) {
        $layout = $spec.layouts.$layoutName
        foreach ($mode in $spec.modes) {
            switch ($mode) {
                'off'  { $mtc.Enabled = $false }
                'mt4'  { $mtc.Enabled = $true; $mtc.ThreadMode = 1; $mtc.ThreadCount = 4 }
                'auto' { $mtc.Enabled = $true; $mtc.ThreadMode = 0 }
            }
            $run = [ordered]@{layout = $layoutName; mode = $mode; mt_enabled = [bool]$mtc.Enabled; mt_count = [int]$mtc.ThreadCount; repeats = @()}
            $book = $null
            try {
                $book = $x.Workbooks.Add()
                $x.Calculation = -4135   # manual (needs an open book): every calculation below is one the job asks for
                $n = $spec.formulas.Count
                while ($book.Worksheets.Count -lt $n) { [void]$book.Worksheets.Add([Type]::Missing, $book.Worksheets.Item($book.Worksheets.Count)) }
                for ($i = 0; $i -lt $n; $i++) {
                    $sheet = $book.Worksheets.Item($i + 1)
                    $sheet.Name = 'D' + $i
                    foreach ($p in $layout.PSObject.Properties) {
                        $c = $p.Value; $r = $sheet.Range($p.Name)
                        if ($null -ne $c.f) { $r.Formula2 = [string]$c.f }
                        elseif ($null -ne $c.v) { $r.Value2 = [string]$c.v }
                        elseif ($null -ne $c.b) { $r.Value2 = [bool]$c.b }
                        else { $r.Value2 = [double]$c.n }
                    }
                    try { $sheet.Range('AC1').Formula2 = [string]$spec.formulas[$i] }
                    catch { $sheet.Range('AC1').Value2 = 'refused: ' + $_.Exception.Message }
                }
                for ($k = 0; $k -lt [int]$spec.repeats; $k++) {
                    $x.CalculateFull()
                    while ([int]$x.CalculationState -ne 0) { Start-Sleep -Milliseconds 5 }
                    $answers = @()
                    for ($i = 0; $i -lt $n; $i++) {
                        $sheet = $book.Worksheets.Item($i + 1)
                        $answers += [ordered]@{ac = (Read-Block $sheet.Range('AC1:AC3')); g = (Read-Block $sheet.Range('G1:H4'))}
                    }
                    $run.repeats += ,$answers
                }
            } catch { $run.error = $_.Exception.Message }
            finally { if ($book) { $book.Close($false) } }
            $out.runs += $run
        }
    }
} catch { $out.errors += $_.Exception.Message }
finally {
    $mtc.Enabled = $was.enabled
    if ($was.enabled) { $mtc.ThreadMode = $was.mode; if ($was.mode -eq 1) { $mtc.ThreadCount = $was.count } }
    $out.settings_after = [ordered]@{enabled = [bool]$mtc.Enabled; mode = [int]$mtc.ThreadMode; count = [int]$mtc.ThreadCount}
    $out.finished = (Get-Date).ToString('o')
    $out | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $Result -Encoding utf8
}
