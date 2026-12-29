param([string]$Cases, [string]$OutDirectory, [string]$Repository = '', [int]$TimeoutSeconds = 1800,
    [switch]$FreshRequired, [switch]$Install, [switch]$SaveStates, [string]$Lane = 'eg2', [string]$Xll = '', $OwnedExcel = $null)
# Engine scenarios (dc-h97ny): takes Excel's reading of each case of the engine corpus
# (crates/calc-host/tests/fixtures/engine/README.md states the formats). One job runs every case
# in an owned hidden Excel session (tools/excel-session); run it through on-private-desktop.ps1 so
# no window reaches the owner's desktop. Run without -OwnedExcel it submits itself to the session
# queue named by DNACALC_EXCEL_SESSION.
#
# -Cases is a directory of case directories, or case directories separated by ';'. For each case:
#   1. when the case has no book.xlsx, the workbook is built from scenario.json's `workbook` member
#      (constants, tables, names, then formulas), calculated in full and saved as
#      <OutDirectory>/<case>/book.xlsx;
#   2. a copy of book.xlsx (<OutDirectory>/<case>/run/book.xlsx) is opened, calculation is set to
#      automatic and the scenario's iteration settings are applied; the copy is never saved;
#   3. the whole workbook is read (state 0), then each step is applied and the workbook read again;
#   4. <OutDirectory>/<case>/excel.json is written. With -Install it and a newly built book.xlsx
#      are copied into the case directory. With -SaveStates a copy of the workbook as it is after
#      each step is kept (state-<k>.xlsx), for triage only.
# -Xll names the add-ins a case may ask for (scenario.json "xll": ["<id>"]) as <id>=<path>;<id>=<path>.
# A case that lists one is run only when its path is given: the XLL is registered before the
# workbook is built or opened and unregistered after the case (the job is then best submitted
# with -FreshRequired, so the Excel that held it is not reused). The reference XLLs write their
# own HKCU class keys on xlAutoOpen and remove them on xlAutoClose; the job writes none.
# Nothing is saved outside -OutDirectory and the case directories. The session host restores the
# application's calculation settings after the job; no other Excel setting is changed.
$ErrorActionPreference = 'Stop'
if (-not $Repository) { $Repository = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path }
if ($null -eq $OwnedExcel) {
    $parameters = @{ Cases = $Cases; OutDirectory = $OutDirectory; Repository = $Repository; Install = [bool]$Install; SaveStates = [bool]$SaveStates; Lane = $Lane; Xll = $Xll }
    $client = Join-Path $Repository 'tools/excel-session/submit.ps1'
    $arguments = @{ Script = $PSCommandPath; Parameters = ($parameters | ConvertTo-Json -Compress); Environment = 'engine:scenario'; TimeoutSeconds = $TimeoutSeconds; LeakEvery = 1000000 }
    if ($FreshRequired) { $arguments.FreshRequired = $true }
    & $client @arguments
    return
}
$jobExcel = $OwnedExcel
. (Join-Path $Repository 'platform/calc-oracle-excel/worker/capture-worker.ps1')
$excel = $jobExcel
Set-StrictMode -Off
New-Item -ItemType Directory -Force -Path $OutDirectory | Out-Null
$Utf8 = [Text.UTF8Encoding]::new($false)

# --- small helpers --------------------------------------------------------------------------------
function Get-ColumnLetters([int]$Column) {
    $text = ''
    while ($Column -gt 0) { $rem = ($Column - 1) % 26; $text = [string][char](65 + $rem) + $text; $Column = [int](($Column - 1 - $rem) / 26) }
    return $text
}
function Get-Address([long]$Key) { return (Get-ColumnLetters ([int]($Key % 16384) + 1)) + [string][long][Math]::Floor($Key / 16384) }
function Get-CellKey([int]$Row, [int]$Column) { return ([long]$Row * 16384) + ($Column - 1) }
function ConvertTo-JsonString([string]$Text) {
    if ($Text -cmatch '^[\x20\x21\x23-\x5b\x5d-\x7e]*$') { return '"' + $Text + '"' }
    $builder = [Text.StringBuilder]::new($Text.Length + 16)
    [void]$builder.Append('"')
    foreach ($ch in $Text.ToCharArray()) {
        $code = [int]$ch
        if ($code -eq 34) { [void]$builder.Append('\"') }
        elseif ($code -eq 92) { [void]$builder.Append('\\') }
        elseif ($code -lt 32 -or $code -gt 126) { [void]$builder.Append('\u' + $code.ToString('x4')) }
        else { [void]$builder.Append($ch) }
    }
    [void]$builder.Append('"')
    return $builder.ToString()
}
function Get-Sha256Text([string]$Text) {
    $sha = [Security.Cryptography.SHA256]::Create()
    try { return [Convert]::ToHexString($sha.ComputeHash($Utf8.GetBytes($Text))).ToLowerInvariant() } finally { $sha.Dispose() }
}
function Set-ComProperty($Object, [string]$Name, $Value) {
    [void][System.__ComObject].InvokeMember($Name, [Reflection.BindingFlags]::SetProperty, $null, $Object, @($Value))
}
# A COM method called with named arguments (the others are omitted).
function Invoke-Named($Object, [string]$Name, [Collections.Specialized.OrderedDictionary]$Arguments) {
    $values = [object[]]@($Arguments.Values); $names = [string[]]@($Arguments.Keys)
    return , [System.__ComObject].InvokeMember($Name, [Reflection.BindingFlags]::InvokeMethod, $null, $Object, $values, $null, $null, $names)
}
function Split-CellReference([string]$Reference) {
    $at = $Reference.LastIndexOf('!')
    if ($at -lt 1) { throw "a cell or range needs its sheet: $Reference" }
    return @($Reference.Substring(0, $at), $Reference.Substring($at + 1))
}
function Get-StepRange($Book, [string]$Reference) {
    $parts = Split-CellReference $Reference
    # The comma keeps PowerShell from enumerating the Range (a COM collection) into its cells.
    return , $Book.Worksheets.Item($parts[0]).Range($parts[1])
}
function ConvertTo-Double($Value) {
    if ($Value -is [double]) { return $Value }
    return [double]::Parse(([string]$Value), [Globalization.CultureInfo]::InvariantCulture)
}
# A constant of the scenario (README, `cells`): number, text, logical, null, {"e":..}, {"bits":..}.
function Set-Constant($Range, $Value) {
    if ($null -eq $Value) { [void]$Range.ClearContents(); return }
    if ($Value -is [bool]) { Set-ComProperty $Range 'Value2' $Value; return }
    if ($Value -is [string]) {
        # The apostrophe prefix keeps any text a text (Excel would read "12" or "TRUE" as typed).
        Set-ComProperty $Range 'Value2' ("'" + $Value); return
    }
    if ($Value -is [System.Management.Automation.PSCustomObject]) {
        if ($null -ne $Value.PSObject.Properties['e']) { $Range.Formula = [string]$Value.e; return }
        if ($null -ne $Value.PSObject.Properties['bits']) {
            Set-ComProperty $Range 'Value2' ([BitConverter]::Int64BitsToDouble([Convert]::ToInt64([string]$Value.bits, 16))); return
        }
        throw 'a constant object needs "e" or "bits"'
    }
    Set-ComProperty $Range 'Value2' (ConvertTo-Double $Value)
}
function Test-FormulaText($Value) { return ($Value -is [string]) -and $Value.StartsWith('=') }

# Waits until the add-in of the case reports no asynchronous call in flight (its PendingAsync export)
# and the values Excel shows have had time to follow, at most 30 seconds.
function Wait-Async {
    $deadline = [DateTime]::UtcNow.AddSeconds(30)
    do {
        Start-Sleep -Milliseconds 100
        $pending = 0
        try { $pending = [int]$excel.Run('PendingAsync') } catch { $pending = 0 }
    } until ($pending -eq 0 -or [DateTime]::UtcNow -gt $deadline)
    if ($pending -ne 0) { throw "asynchronous calls still in flight after 30 seconds: $pending" }
    Start-Sleep -Milliseconds 500
}

# --- building book.xlsx from the spec ---------------------------------------------------------------
function Build-Workbook($Spec, [string]$Path) {
    $book = $excel.Workbooks.Add(-4167)
    try {
        $excel.Calculation = -4135
        $iteration = $Spec.iteration
        if ($null -ne $iteration) { $excel.Iteration = [bool]$iteration[0]; $excel.MaxIterations = [int]$iteration[1]; $excel.MaxChange = (ConvertTo-Double $iteration[2]) }
        else { $excel.Iteration = $false; $excel.MaxIterations = 100; $excel.MaxChange = 0.001 }
        $sheets = @($Spec.sheets)
        $previous = $book.Worksheets.Item(1)
        $previous.Name = [string]$sheets[0].name
        for ($i = 1; $i -lt $sheets.Count; $i++) {
            $previous = Invoke-Named $book.Worksheets 'Add' ([ordered]@{ After = $previous })
            $previous.Name = [string]$sheets[$i].name
        }
        # Pass 1: constants. Pass 2: tables. Pass 3: names. Pass 4: formulas, fills, arrays.
        foreach ($sheet in $sheets) {
            $ws = $book.Worksheets.Item([string]$sheet.name)
            if ($null -ne $sheet.cells) {
                foreach ($property in $sheet.cells.PSObject.Properties) {
                    if (-not (Test-FormulaText $property.Value)) { Set-Constant $ws.Range($property.Name) $property.Value }
                }
            }
            foreach ($fill in @($sheet.fill)) {
                if ($null -eq $fill) { continue }
                if (-not (Test-FormulaText $fill[1])) { Set-Constant $ws.Range([string]$fill[0]) $fill[1] }
            }
        }
        foreach ($sheet in $sheets) {
            $ws = $book.Worksheets.Item([string]$sheet.name)
            foreach ($table in @($sheet.tables)) {
                if ($null -eq $table) { continue }
                $list = Invoke-Named $ws.ListObjects 'Add' ([ordered]@{ SourceType = 1; Source = $ws.Range([string]$table.ref); XlListObjectHasHeaders = 1 })
                $list.Name = [string]$table.name
            }
        }
        foreach ($name in @($Spec.names)) {
            if ($null -eq $name) { continue }
            [void](Invoke-Named $book.Names 'Add' ([ordered]@{ Name = [string]$name.name; RefersTo = [string]$name.refers_to }))
        }
        foreach ($sheet in $sheets) {
            $ws = $book.Worksheets.Item([string]$sheet.name)
            if ($null -ne $sheet.cells) {
                foreach ($property in $sheet.cells.PSObject.Properties) {
                    if (Test-FormulaText $property.Value) {
                        try { $ws.Range($property.Name).Formula2 = [string]$property.Value }
                        catch { throw ("$($sheet.name)!$($property.Name) $($property.Value): " + $_.Exception.Message) }
                    }
                }
            }
            foreach ($fill in @($sheet.fill)) {
                if ($null -eq $fill) { continue }
                if (Test-FormulaText $fill[1]) {
                    try { $ws.Range([string]$fill[0]).Formula2 = [string]$fill[1] }
                    catch { throw ("$($sheet.name)!$($fill[0]) $($fill[1]): " + $_.Exception.Message) }
                }
            }
            foreach ($array in @($sheet.arrays)) {
                if ($null -eq $array) { continue }
                $ws.Range([string]$array[0]).FormulaArray = [string]$array[1]
            }
            # A data table: [range, row input cell or null, column input cell or null] (Range.Table).
            foreach ($table in @($sheet.data_tables)) {
                if ($null -eq $table) { continue }
                $rowInput = $Missing; $columnInput = $Missing
                if ($null -ne $table[1]) { $rowInput = $ws.Range([string]$table[1]) }
                if ($null -ne $table[2]) { $columnInput = $ws.Range([string]$table[2]) }
                [void](Invoke-ComMethod $ws.Range([string]$table[0]) 'Table' @($rowInput, $columnInput))
            }
        }
        $excel.Calculation = -4105
        $excel.CalculateFull()
        if ($script:CaseUsesXll) { Wait-Async }
        $book.SaveAs($Path, 51)
    } finally { $book.Close($false) }
}

# A put into one cell of a multi-cell array formula: with alerts off (as the session host sets them)
# Excel raises no error and changes nothing, where it shows "You can't change part of an array."
# to a user. The step is recorded as refused with that message instead of as a step without effect.
function Assert-NotPartOfArray($Range) {
    if ([int]$Range.Cells.Count -ne 1) { return }
    $has = Get-ComProperty $Range 'HasArray'
    if (($has -is [bool]) -and $has -and ([int]$Range.CurrentArray.Cells.Count -gt 1)) {
        throw "You can't change part of an array. (no error is raised with alerts off; Excel leaves the cell as it is)"
    }
}

# --- applying a step -----------------------------------------------------------------------------------
function Invoke-Step($Book, $Step) {
    $op = [string]$Step[0]
    switch ($op) {
        'set' { $range = Get-StepRange $Book ([string]$Step[1]); Assert-NotPartOfArray $range; Set-Constant $range $Step[2] }
        'type' { $range = Get-StepRange $Book ([string]$Step[1]); Assert-NotPartOfArray $range; $range.Formula = [string]$Step[2] }
        'merge' { (Get-StepRange $Book ([string]$Step[1])).Merge() }
        'unmerge' { (Get-StepRange $Book ([string]$Step[1])).UnMerge() }
        'number-format' { (Get-StepRange $Book ([string]$Step[1])).NumberFormat = [string]$Step[2] }
        'displayed-precision' { $Book.PrecisionAsDisplayed = $true }
        'formula' { $range = Get-StepRange $Book ([string]$Step[1]); Assert-NotPartOfArray $range; $range.Formula2 = [string]$Step[2] }
        'clear' { [void](Get-StepRange $Book ([string]$Step[1])).ClearContents() }
        { $_ -in 'hide-rows', 'show-rows' } {
            $first = [int]$Step[2]
            $last = $first + [int]$Step[3] - 1
            $rows = $Book.Worksheets.Item([string]$Step[1]).Range("A${first}:A${last}").EntireRow
            Set-ComProperty $rows 'Hidden' ([bool]($op -eq 'hide-rows'))
        }
        'filter' {
            $range = Get-StepRange $Book ([string]$Step[1])
            [void]$range.AutoFilter([int]$Step[2], [string]$Step[3])
        }
        'filter-again' { [void]$Book.Worksheets.Item([string]$Step[1]).AutoFilter.ApplyFilter() }
        'filter-off' { $Book.Worksheets.Item([string]$Step[1]).AutoFilterMode = $false }
        'insert-rows' { $first = [int]$Step[2]; $last = $first + [int]$Step[3] - 1; [void]$Book.Worksheets.Item([string]$Step[1]).Range("${first}:${last}").Insert() }
        'delete-rows' { $first = [int]$Step[2]; $last = $first + [int]$Step[3] - 1; [void]$Book.Worksheets.Item([string]$Step[1]).Range("${first}:${last}").Delete() }
        'insert-cols' { $first = [int]$Step[2]; $last = $first + [int]$Step[3] - 1; [void]$Book.Worksheets.Item([string]$Step[1]).Range((Get-ColumnLetters $first) + ':' + (Get-ColumnLetters $last)).Insert() }
        'delete-cols' { $first = [int]$Step[2]; $last = $first + [int]$Step[3] - 1; [void]$Book.Worksheets.Item([string]$Step[1]).Range((Get-ColumnLetters $first) + ':' + (Get-ColumnLetters $last)).Delete() }
        'add-sheet' {
            $count = [int]$Book.Sheets.Count
            if ($null -eq $Step[2] -or [int]$Step[2] -gt $count) { $new = Invoke-Named $Book.Worksheets 'Add' ([ordered]@{ After = $Book.Sheets.Item($count) }) }
            else { $new = Invoke-Named $Book.Worksheets 'Add' ([ordered]@{ Before = $Book.Sheets.Item([int]$Step[2]) }) }
            $new.Name = [string]$Step[1]
        }
        'delete-sheet' { $excel.DisplayAlerts = $false; [void]$Book.Worksheets.Item([string]$Step[1]).Delete() }
        'rename-sheet' { $Book.Worksheets.Item([string]$Step[1]).Name = [string]$Step[2] }
        'move-sheet' {
            # The position is where the sheet ends up: Move Before the sheet now there when it moves
            # left, After it when it moves right.
            $count = [int]$Book.Sheets.Count; $sheet = $Book.Worksheets.Item([string]$Step[1])
            $from = [int]$sheet.Index; $to = [Math]::Min([int]$Step[2], $count)
            if ($to -lt $from) { [void](Invoke-Named $sheet 'Move' ([ordered]@{ Before = $Book.Sheets.Item($to) })) }
            elseif ($to -gt $from) { [void](Invoke-Named $sheet 'Move' ([ordered]@{ After = $Book.Sheets.Item($to) })) }
        }
        'name' {
            $existing = $null
            try { $existing = $Book.Names.Item([string]$Step[1]) } catch { $existing = $null }
            if ($null -ne $existing) { $existing.RefersTo = [string]$Step[2] }
            else { [void](Invoke-Named $Book.Names 'Add' ([ordered]@{ Name = [string]$Step[1]; RefersTo = [string]$Step[2] })) }
        }
        'delete-name' { [void]$Book.Names.Item([string]$Step[1]).Delete() }
        'rename-name' { $Book.Names.Item([string]$Step[1]).Name = [string]$Step[2] }
        'sort' {
            $range = Get-StepRange $Book ([string]$Step[1])
            $order = if ([string]$Step[3] -eq 'desc') { 2 } else { 1 }
            $header = if ([bool]$Step[4]) { 1 } else { 2 }
            # Key1, Order1, Key2, Type, Order2, Key3, Order3, Header, OrderCustom, MatchCase, Orientation (rows).
            [void](Invoke-ComMethod $range 'Sort' @($range.Columns.Item([int]$Step[2]), $order, $Missing, $Missing, 1, $Missing, 1, $header, 1, $false, 1))
        }
        'fill-down' { [void](Get-StepRange $Book ([string]$Step[1])).FillDown() }
        'fill-right' { [void](Get-StepRange $Book ([string]$Step[1])).FillRight() }
        'copy' { [void](Get-StepRange $Book ([string]$Step[1])).Copy((Get-StepRange $Book ([string]$Step[2]))); $excel.CutCopyMode = 0 }
        'calc-mode' { if ([string]$Step[1] -eq 'manual') { $excel.Calculation = -4135 } elseif ([string]$Step[1] -eq 'automatic') { $excel.Calculation = -4105 } else { throw "unknown calculation mode $($Step[1])" } }
        'calculate' { $excel.Calculate() }
        'calculate-sheet' { $Book.Worksheets.Item([string]$Step[1]).Calculate() }
        'calculate-range' { [void](Get-StepRange $Book ([string]$Step[1])).Calculate() }
        'calculate-row-major' { [void](Get-StepRange $Book ([string]$Step[1])).CalculateRowMajorOrder() }
        'calculate-full' { $excel.CalculateFull() }
        'calculate-rebuild' { $excel.CalculateFullRebuild() }
        # One property put each: Excel calculates after every one of them.
        'iteration' { $excel.Iteration = [bool]$Step[1] }
        'max-iterations' { $excel.MaxIterations = [int]$Step[1] }
        'max-change' { $excel.MaxChange = (ConvertTo-Double $Step[1]) }
        'data-table' {
            $range = Get-StepRange $Book ([string]$Step[1])
            $rowInput = $Missing; $columnInput = $Missing
            if ($null -ne $Step[2]) { $rowInput = Get-StepRange $Book ([string]$Step[2]) }
            if ($null -ne $Step[3]) { $columnInput = Get-StepRange $Book ([string]$Step[3]) }
            [void](Invoke-ComMethod $range 'Table' @($rowInput, $columnInput))
        }
        # Waits until the add-in of the case reports no asynchronous call in flight (its PendingAsync
        # export) and Excel reports the calculation done, at most 30 seconds.
        'wait-async' { Wait-Async }
        # Lets time pass (an RTD server's update, Excel's throttle interval): milliseconds.
        'wait' { Start-Sleep -Milliseconds ([int]$Step[1]) }
        'table-resize' {
            $list = $null
            foreach ($ws in $Book.Worksheets) { foreach ($candidate in $ws.ListObjects) { if ([string]$candidate.Name -eq [string]$Step[1]) { $list = $candidate } } }
            if ($null -eq $list) { throw "no table $($Step[1])" }
            $arguments = [object[]]::new(1); $arguments[0] = Get-StepRange $Book ([string]$Step[2])
            [void](Invoke-ComMethod $list 'Resize' $arguments)
        }
        'cut' { [void](Get-StepRange $Book ([string]$Step[1])).Cut((Get-StepRange $Book ([string]$Step[2]))); $excel.CutCopyMode = 0 }
        'delete-cells' { [void](Get-StepRange $Book ([string]$Step[1])).Delete($(if ([string]$Step[2] -eq 'cols') { -4159 } else { -4162 })) }
        'insert-cells' { [void](Get-StepRange $Book ([string]$Step[1])).Insert($(if ([string]$Step[2] -eq 'cols') { -4161 } else { -4121 })) }
        'paste-values' { [void](Get-StepRange $Book ([string]$Step[1])).Copy(); try { [void](Get-StepRange $Book ([string]$Step[2])).PasteSpecial(-4163, -4142, $false, $false) } finally { $excel.CutCopyMode = 0 } }
        'paste-transposed' { [void](Get-StepRange $Book ([string]$Step[1])).Copy(); try { [void](Get-StepRange $Book ([string]$Step[2])).PasteSpecial(-4104, -4142, $false, $true) } finally { $excel.CutCopyMode = 0 } }
        'table-column-formula' {
            $list = $null
            foreach ($ws in $Book.Worksheets) { foreach ($candidate in $ws.ListObjects) { if ([string]$candidate.Name -eq [string]$Step[1]) { $list = $candidate } } }
            if ($null -eq $list) { throw "no table $($Step[1])" }
            $list.ListColumns.Item([string]$Step[2]).DataBodyRange.Formula2 = '=' + [string]$Step[3]
        }
        default { throw "unknown step $op" }
    }
}

# --- reading the workbook ---------------------------------------------------------------------------------
function ConvertTo-StateValue($Value) {
    if ($Value -is [double]) { return 'n:' + [BitConverter]::DoubleToInt64Bits($Value).ToString('x16') }
    if ($Value -is [string]) { return 's:' + $Value }
    if ($Value -is [bool]) { if ($Value) { return 'b:1' } return 'b:0' }
    if ($Value -is [int]) { return 'e:' + ($Value -band 0xFFFF) }
    return 'u:' + $Value.GetType().FullName
}
# One sheet: every non-empty cell, the formula cells with their Formula2, the spill ranges.
function Read-Sheet($Sheet) {
    $cells = [Collections.Generic.SortedDictionary[long, string]]::new()
    $formulas = [Collections.Generic.SortedDictionary[long, string]]::new()
    $spills = [Collections.Generic.SortedDictionary[long, string]]::new()
    $used = Get-ComProperty $Sheet 'UsedRange'
    $top = [int](Get-ComProperty $used 'Row'); $left = [int](Get-ComProperty $used 'Column')
    $rows = [int](Get-ComProperty (Get-ComProperty $used 'Rows') 'Count'); $columns = [int](Get-ComProperty (Get-ComProperty $used 'Columns') 'Count')
    $values = Get-ComProperty $used 'Value2'; $texts = Get-ComProperty $used 'Formula2'
    $single = ($rows -eq 1 -and $columns -eq 1)
    if ($single) {
        if ($null -ne $values) { $cells[(Get-CellKey $top $left)] = ConvertTo-StateValue $values }
    } else {
        $vb0 = $values.GetLowerBound(0); $vb1 = $values.GetLowerBound(1)
        for ($r = 0; $r -lt $rows; $r++) {
            for ($c = 0; $c -lt $columns; $c++) {
                $value = $values[($vb0 + $r), ($vb1 + $c)]
                if ($null -ne $value) { $cells[(Get-CellKey ($top + $r) ($left + $c))] = ConvertTo-StateValue $value }
            }
        }
    }
    $formulaCells = $null
    try { $formulaCells = $used.SpecialCells(-4123) } catch { $formulaCells = $null }
    if ($null -ne $formulaCells) {
        foreach ($area in $formulaCells.Areas) {
            $aTop = [int]$area.Row; $aLeft = [int]$area.Column; $aRows = [int]$area.Rows.Count; $aColumns = [int]$area.Columns.Count
            for ($r = 0; $r -lt $aRows; $r++) {
                for ($c = 0; $c -lt $aColumns; $c++) {
                    $row = $aTop + $r; $column = $aLeft + $c
                    if ($single) { $text = $texts } else { $text = $texts[($row - $top + $texts.GetLowerBound(0)), ($column - $left + $texts.GetLowerBound(1))] }
                    $formulas[(Get-CellKey $row $column)] = [string]$text
                }
            }
        }
    }
    # Range.HasSpill of the used range reads False when no cell of it is in a spill range (True when
    # all are, nothing when some are). A spill of two or more cells has a spilled cell right of or
    # below its formula cell: a non-empty cell that is not a formula cell. Only such cells are asked.
    if (-not $single -and $formulas.Count -gt 0) {
        $anySpill = $null
        try { $anySpill = Get-ComProperty $used 'HasSpill' } catch { $anySpill = $null }
        if (-not (($anySpill -is [bool]) -and (-not $anySpill))) {
            foreach ($key in @($formulas.Keys)) {
                $row = [int][Math]::Floor($key / 16384); $column = [int]($key % 16384) + 1
                $right = Get-CellKey $row ($column + 1); $below = Get-CellKey ($row + 1) $column
                $candidate = ($cells.ContainsKey($right) -and -not $formulas.ContainsKey($right)) -or ($cells.ContainsKey($below) -and -not $formulas.ContainsKey($below))
                if (-not $candidate) { continue }
                $cell = $Sheet.Cells.Item($row, $column)
                $has = Get-ComProperty $cell 'HasSpill'
                if (($has -is [bool]) -and $has) {
                    $range = Get-ComProperty $cell 'SpillingToRange'
                    if ($null -ne $range) { $spills[$key] = [string](Get-ComProperty $range 'Address' @($false, $false)) }
                }
            }
        }
    }
    return @{ name = [string]$Sheet.Name; cells = $cells; formulas = $formulas; spills = $spills }
}
function Read-Workbook($Book) {
    $sheets = [Collections.Generic.List[object]]::new()
    $count = [int]$Book.Worksheets.Count
    for ($i = 1; $i -le $count; $i++) { $sheets.Add((Read-Sheet $Book.Worksheets.Item($i))) }
    return $sheets
}
function Get-StateDigest($Sheets) {
    $builder = [Text.StringBuilder]::new()
    foreach ($group in @(@('V', 'cells'), @('F', 'formulas'), @('S', 'spills'))) {
        foreach ($sheet in $Sheets) {
            foreach ($pair in $sheet[$group[1]].GetEnumerator()) {
                [void]$builder.Append($group[0]).Append("`t").Append($sheet.name).Append("`t").Append((Get-Address $pair.Key)).Append("`t").Append($pair.Value).Append("`n")
            }
        }
    }
    return Get-Sha256Text $builder.ToString()
}
# One map of a sheet as JSON: everything, or what differs from the previous state's map.
function Format-Map($Current, $Previous, [string]$Name, [Text.StringBuilder]$Builder) {
    [void]$Builder.Append((ConvertTo-JsonString $Name)).Append(':{')
    $first = $true
    foreach ($pair in $Current.GetEnumerator()) {
        if ($null -ne $Previous) { $old = $null; if ($Previous.TryGetValue($pair.Key, [ref]$old) -and $old -ceq $pair.Value) { continue } }
        if (-not $first) { [void]$Builder.Append(',') }
        $first = $false
        [void]$Builder.Append('"').Append((Get-Address $pair.Key)).Append('":').Append((ConvertTo-JsonString $pair.Value))
    }
    [void]$Builder.Append('}')
    if ($null -ne $Previous) {
        [void]$Builder.Append(',').Append((ConvertTo-JsonString ($Name + '_gone'))).Append(':[')
        $first = $true
        foreach ($key in $Previous.Keys) {
            if ($Current.ContainsKey($key)) { continue }
            if (-not $first) { [void]$Builder.Append(',') }
            $first = $false
            [void]$Builder.Append('"').Append((Get-Address $key)).Append('"')
        }
        [void]$Builder.Append(']')
    }
}
function Format-State([int]$Index, [string]$OpJson, $Sheets, $PreviousByName, $ErrorText, $CalculationState) {
    $builder = [Text.StringBuilder]::new()
    [void]$builder.Append('  {"step":').Append($Index).Append(',"op":').Append($OpJson)
    if ($null -ne $ErrorText) { [void]$builder.Append(',"error":').Append((ConvertTo-JsonString $ErrorText)) }
    [void]$builder.Append(',"calculation_state":').Append([int]$CalculationState).Append(',"sheets":[')
    $cells = 0; $formulas = 0; $spills = 0; $firstSheet = $true
    foreach ($sheet in $Sheets) {
        if (-not $firstSheet) { [void]$builder.Append(',') }
        $firstSheet = $false
        $previous = $null
        if ($null -ne $PreviousByName -and $PreviousByName.ContainsKey($sheet.name)) { $previous = $PreviousByName[$sheet.name] }
        [void]$builder.Append("`n   {`"name`":").Append((ConvertTo-JsonString $sheet.name)).Append(',')
        Format-Map $sheet.cells $(if ($previous) { $previous.cells } else { $null }) 'cells' $builder
        [void]$builder.Append(',')
        Format-Map $sheet.formulas $(if ($previous) { $previous.formulas } else { $null }) 'formulas' $builder
        [void]$builder.Append(',')
        Format-Map $sheet.spills $(if ($previous) { $previous.spills } else { $null }) 'spills' $builder
        [void]$builder.Append('}')
        $cells += $sheet.cells.Count; $formulas += $sheet.formulas.Count; $spills += $sheet.spills.Count
    }
    [void]$builder.Append("],`n   `"counts`":{`"cells`":").Append($cells).Append(',"formulas":').Append($formulas).Append(',"spills":').Append($spills)
    [void]$builder.Append('},"digest":"').Append((Get-StateDigest $Sheets)).Append('"}')
    return $builder.ToString()
}

# --- one case ------------------------------------------------------------------------------------------------
function Invoke-Case([string]$CaseDirectory) {
    $scenarioPath = Join-Path $CaseDirectory 'scenario.json'
    $scenarioBytes = [IO.File]::ReadAllBytes($scenarioPath)
    $scenario = $Utf8.GetString($scenarioBytes) | ConvertFrom-Json -Depth 60
    $case = [string]$scenario.case
    $raw = Join-Path $OutDirectory $case
    New-Item -ItemType Directory -Force -Path $raw | Out-Null
    $summary = [ordered]@{ case = $case; built = $false; states = 0; assigned_at_open = @(); step_errors = @(); error = $null; seconds = 0 }
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $book = $null
    $registered = @()
    try {
        foreach ($id in @($scenario.xll)) {
            if (-not $id) { continue }
            if (-not $script:XllPaths.ContainsKey([string]$id)) { throw "the case needs the add-in $id; give its path with -Xll $id=<path>" }
            $path = $script:XllPaths[[string]$id]
            if (-not [bool]$excel.RegisterXLL($path)) { throw "RegisterXLL refused $path" }
            $registered += $path
        }
        $script:CaseUsesXll = $registered.Count -gt 0
        $bookSource = Join-Path $CaseDirectory 'book.xlsx'
        if (-not (Test-Path -LiteralPath $bookSource)) {
            $bookSource = Join-Path $raw 'book.xlsx'
            if (Test-Path -LiteralPath $bookSource) { Remove-Item -LiteralPath $bookSource -Force }
            Build-Workbook $scenario.workbook $bookSource
            $summary.built = $true
        }
        # The copy keeps the name book.xlsx (CELL and INFO show the file name), in its own folder.
        $runDirectory = Join-Path $raw 'run'
        New-Item -ItemType Directory -Force -Path $runDirectory | Out-Null
        $run = Join-Path $runDirectory 'book.xlsx'
        Copy-Item -LiteralPath $bookSource -Destination $run -Force
        $book = $excel.Workbooks.Open($run, 0, $false)
        # The application must hold automatic calculation and the workbook's iteration settings. A
        # setting is assigned only where Excel holds another value (a put calculates, and with
        # iteration on every calculation changes the circular cells); what was assigned is recorded.
        $wanted = $scenario.workbook.iteration
        if ($null -eq $wanted) { $wanted = @($false, 100, 0.001) }
        $assigned = @()
        if ([bool]$excel.Iteration -ne [bool]$wanted[0]) { $excel.Iteration = [bool]$wanted[0]; $assigned += 'Iteration' }
        if ([int]$excel.MaxIterations -ne [int]$wanted[1]) { $excel.MaxIterations = [int]$wanted[1]; $assigned += 'MaxIterations' }
        if ([double]$excel.MaxChange -ne (ConvertTo-Double $wanted[2])) { $excel.MaxChange = (ConvertTo-Double $wanted[2]); $assigned += 'MaxChange' }
        if ([int]$excel.Calculation -ne -4105) { $excel.Calculation = -4105; $assigned += 'Calculation' }
        $summary.assigned_at_open = $assigned
        $lines = [Collections.Generic.List[string]]::new()
        $sheets = Read-Workbook $book
        $lines.Add((Format-State 0 '["open"]' $sheets $null $null $excel.CalculationState))
        if ($SaveStates) { $book.SaveCopyAs((Join-Path $raw 'state-0.xlsx')) }
        $index = 0
        foreach ($step in @($scenario.steps)) {
            $index++
            # By exact name: a sheet renamed only in letter case is a new name (a hashtable ignores case).
            $previousByName = [Collections.Generic.Dictionary[string, object]]::new([StringComparer]::Ordinal)
            foreach ($sheet in $sheets) { $previousByName[$sheet.name] = $sheet }
            $errorText = $null
            try { Invoke-Step $book $step } catch { $errorText = $_.Exception.Message; $summary.step_errors += ("step $index " + ($step | ConvertTo-Json -Compress -Depth 8) + ': ' + $errorText) }
            $sheets = Read-Workbook $book
            $lines.Add((Format-State $index ($step | ConvertTo-Json -Compress -Depth 8) $sheets $previousByName $errorText $excel.CalculationState))
            if ($SaveStates) { $book.SaveCopyAs((Join-Path $raw "state-$index.xlsx")) }
        }
        $summary.states = $lines.Count
        $channel = Get-Channel
        $excelPath = Join-Path ([string]$excel.Path) 'EXCEL.EXE'
        $fileVersion = if (Test-Path -LiteralPath $excelPath) { [Diagnostics.FileVersionInfo]::GetVersionInfo($excelPath).FileVersion } else { $null }
        $environment = [ordered]@{
            excel_version = [string]$excel.Version; excel_build = [string]$excel.Build; excel_file_version = $fileVersion
            calculation_version = [int]$excel.CalculationVersion; channel = [string]$channel[0]
            mtc_enabled = [bool]$excel.MultiThreadedCalculation.Enabled; mtc_threads = [int]$excel.MultiThreadedCalculation.ThreadCount
            cpu = [string](Get-CimInstance Win32_Processor | Select-Object -First 1).Name.Trim()
            os = [string][Environment]::OSVersion.VersionString
            # What TEXT, VALUE and number text read with: the user culture and Excel's separators
            # (Application.International 3, 4, 5), as the capture worker records them.
            user_culture = (Get-Culture).Name; decimal_separator = [string]$excel.International(3)
            thousands_separator = [string]$excel.International(4); list_separator = [string]$excel.International(5)
            # The application settings the job had to assign after opening the workbook (each put calculates).
            assigned_at_open = @($assigned)
            lane = $Lane; time = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ssZ')
        }
        $sha = [Security.Cryptography.SHA256]::Create()
        try {
            $scenarioSha = [Convert]::ToHexString($sha.ComputeHash($scenarioBytes)).ToLowerInvariant()
            $bookSha = [Convert]::ToHexString($sha.ComputeHash([IO.File]::ReadAllBytes($bookSource))).ToLowerInvariant()
        } finally { $sha.Dispose() }
        $text = [Text.StringBuilder]::new()
        [void]$text.Append('{"format":"dnacalc-engine-scenario-excel/1","case":').Append((ConvertTo-JsonString $case))
        [void]$text.Append(",`n `"scenario_sha256`":`"").Append($scenarioSha).Append("`",`"book_sha256`":`"").Append($bookSha).Append('"')
        [void]$text.Append(",`n `"environment`":").Append(($environment | ConvertTo-Json -Compress))
        [void]$text.Append(",`n `"states`":[`n").Append(($lines -join ",`n")).Append("`n ]}`n")
        [IO.File]::WriteAllText((Join-Path $raw 'excel.json'), $text.ToString(), $Utf8)
        if ($Install) {
            if ($summary.built) { Copy-Item -LiteralPath $bookSource -Destination (Join-Path $CaseDirectory 'book.xlsx') -Force }
            Copy-Item -LiteralPath (Join-Path $raw 'excel.json') -Destination (Join-Path $CaseDirectory 'excel.json') -Force
        }
    } catch { $summary.error = $_.Exception.ToString() }
    finally {
        if ($null -ne $book) { try { $book.Close($false) } catch { $summary.close_error = $_.Exception.Message } }
        foreach ($path in $registered) {
            try { [void]$excel.ExecuteExcel4Macro('UNREGISTER("' + $path + '")') } catch { $summary.unregister_error = $_.Exception.Message }
        }
    }
    $summary.seconds = [Math]::Round($watch.Elapsed.TotalSeconds, 2)
    return $summary
}

$script:XllPaths = @{}
foreach ($item in ($Xll -split ';')) {
    if (-not $item) { continue }
    $at = $item.IndexOf('=')
    if ($at -lt 1) { throw "-Xll takes <id>=<path>;...: $item" }
    $script:XllPaths[$item.Substring(0, $at)] = (Resolve-Path -LiteralPath $item.Substring($at + 1)).Path
}
$directories = @()
foreach ($item in ($Cases -split ';')) {
    if (-not $item) { continue }
    if (Test-Path -LiteralPath (Join-Path $item 'scenario.json')) { $directories += (Resolve-Path -LiteralPath $item).Path }
    else { $directories += @(Get-ChildItem -LiteralPath $item -Directory | Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName 'scenario.json') } | Sort-Object Name | ForEach-Object FullName) }
}
$jobOutput = [ordered]@{ started_utc = [DateTime]::UtcNow.ToString('O'); cases = @(); fatal = $null }
try {
    foreach ($directory in $directories) {
        $summary = @(Invoke-Case $directory) | Where-Object { $_ -is [Collections.IDictionary] } | Select-Object -Last 1
        $jobOutput.cases += $summary
        [IO.File]::WriteAllText((Join-Path $OutDirectory 'progress.json'), ($jobOutput | ConvertTo-Json -Depth 8), $Utf8)
    }
} catch { $jobOutput.fatal = $_.Exception.ToString() }
$jobOutput.finished_utc = [DateTime]::UtcNow.ToString('O')
[IO.File]::WriteAllText((Join-Path $OutDirectory 'scenario-job.json'), ($jobOutput | ConvertTo-Json -Depth 8), $Utf8)
