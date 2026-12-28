param($OwnedExcel, [string]$Request, [string]$Result)
# The DNA Calc clock add-in in Excel (crates/calc-clock-addin): do models made on the Model map's canvas give the same
# value in every tick as in DNA Calc? Run it fresh-required. The request names the add-in and the models:
#   { "addin": "...\\DnaCalc.Clock.xll", "models": [ { "book": "...\\foxes.xlsx", "ticks": "...\\foxes.csv" } ] }
# The first row of a ticks file is `Tick` and names of cells; each other row is a tick and their values in DNA Calc.
# It registers the add-in for the user who runs it and removes that entry at the end. It changes Excel's RTD
# throttle, which Excel keeps between sessions, and puts it back.
$ErrorActionPreference = 'Stop'
$excel = $OwnedExcel
$entry = 'HKCU:\Software\Classes\DnaCalc.Clock'
$job = Get-Content -LiteralPath $Request -Raw -Encoding utf8 | ConvertFrom-Json
$found = [ordered]@{ excel = "$($excel.Version).$($excel.Build)"; checks = @(); models = @() }
$throttle = [int]$excel.RTD.ThrottleInterval
$found['throttle_before'] = $throttle

function Check([string]$What, [bool]$Holds, $Seen) {
    $script:found.checks += [ordered]@{ what = $What; holds = $Holds; seen = "$Seen" }
}
function Bits($Value) {
    if ($Value -is [double]) { [BitConverter]::DoubleToInt64Bits($Value).ToString('x16') } else { "$Value" }
}
# The tick and the model's cells. `Same` tells whether Excel was between two calculations.
function Row($Book, $Names) {
    $tick = $Book.Names.Item('Time.Tick').RefersToRange.Value2
    $values = @($Names | ForEach-Object { $Book.Names.Item($_).RefersToRange.Value2 })
    $again = $Book.Names.Item('Time.Tick').RefersToRange.Value2
    [pscustomobject]@{ Tick = $tick; Values = $values; Same = (Bits $tick) -eq (Bits $again) }
}
# A plain assignment keeps the type of its first value, so a number and later TRUE would fail.
function Enter-Cell($Book, [string]$Name, $Value) { [void][System.__ComObject].InvokeMember('Value2', [Reflection.BindingFlags]::SetProperty, $null, $Book.Names.Item($Name).RefersToRange, @($Value)) }
function Differences($Rows, $Expected, $Names) {
    foreach ($row in $Rows | Where-Object Same) {
        $want = $Expected["$($row.Tick)"]
        if (-not $want) { continue }
        for ($i = 0; $i -lt $Names.Count; $i++) {
            if ((Bits $row.Values[$i]) -ne (Bits $want[$i])) { "tick $($row.Tick) $($Names[$i]): Excel $(Bits $row.Values[$i]), DNA Calc $(Bits $want[$i])" }
        }
    }
}
function Watch-Clock($Book, $Names, [double]$Seconds, [int]$Until) {
    $rows = [Collections.Generic.List[object]]::new(); $last = $null
    $end = [DateTime]::UtcNow.AddSeconds($Seconds)
    while ([DateTime]::UtcNow -lt $end) {
        try { $row = Row $Book $Names } catch { Start-Sleep -Milliseconds 5; continue }   # Excel is calculating
        if ($row.Same -and "$($row.Tick)" -ne $last) { $last = "$($row.Tick)"; $rows.Add($row) }
        if ($Until -and $row.Tick -is [double] -and $row.Tick -ge $Until) { break }
        Start-Sleep -Milliseconds 3
    }
    , $rows
}

try {
    if (Test-Path $entry) { throw 'DnaCalc.Clock is registered already. Remove it first: this job must see Excel without it.' }
    $first = $excel.Workbooks.Open($job.models[0].book)
    $excel.CalculateFull()
    $value = $first.Names.Item('Time.Tick').RefersToRange.Text
    Check 'without the add-in the tick is #N/A' ($value -eq '#N/A') $value
    $excel.DisplayAlerts = $false
    # Excel opens the add-in, as a person does with File, Open.
    $opened = $excel.RegisterXLL($job.addin)
    Check 'Excel opens the add-in' ([bool]$opened) $opened
    Check 'the add-in is registered for this user' (Test-Path $entry) (Get-ItemProperty "$entry\CLSID" -ErrorAction SilentlyContinue).'(default)'
    $excel.CalculateFull()
    $value = $first.Names.Item('Time.Tick').RefersToRange.Value2
    Check 'the open workbook gets tick 0 after Ctrl+Alt+F9' ($value -eq 0) $value
    $first.Close($false)

    foreach ($model in $job.models) {
        $lines = @(Get-Content -LiteralPath $model.ticks -Encoding utf8)
        $names = @($lines[0].Split(',') | Select-Object -Skip 1)
        $expected = @{}
        foreach ($line in $lines | Select-Object -Skip 1) {
            $cells = $line.Split(',')
            $expected[$cells[0]] = @($cells | Select-Object -Skip 1 | ForEach-Object { [double]::Parse($_, [Globalization.CultureInfo]::InvariantCulture) })
        }
        $book = $excel.Workbooks.Open($model.book)
        $excel.CalculateFull()
        $seen = [ordered]@{ book = Split-Path -Leaf $model.book; iteration = [bool]$excel.Iteration; max_change = Bits ([double]$excel.MaxChange); max_iterations = $excel.MaxIterations }
        # By hand.
        $rows = @(Row $book $names)
        for ($step = 1; $step -le 40; $step++) { Enter-Cell $book 'Time.ByHand' $step; $rows += Row $book $names }
        $seen['steps'] = @($rows | ForEach-Object { "$($_.Tick)" }) -join ' '
        $seen['steps_differ'] = @(Differences $rows $expected $names)
        # A full calculation, and a change elsewhere, must not move the model on.
        $before = Row $book $names; $excel.CalculateFull(); $excel.Calculate(); $after = Row $book $names
        $seen['full_calculation_changes_nothing'] = ("$($before.Tick) $($before.Values | ForEach-Object { Bits $_ })" -eq "$($after.Tick) $($after.Values | ForEach-Object { Bits $_ })")
        # Running, with Excel told to fetch at once, then as Excel is by default.
        foreach ($pace in @(@{ throttle = 0; rate = 20; seconds = 12; until = 60 }, @{ throttle = 2000; rate = 5; seconds = 13; until = 60 })) {
            $excel.RTD.ThrottleInterval = $pace.throttle
            Enter-Cell $book 'Time.Running' $false
            Enter-Cell $book 'Time.Rate' $pace.rate
            Enter-Cell $book 'Time.Resets' ($book.Names.Item('Time.Resets').RefersToRange.Value2 + 1)
            $zero = Row $book $names
            $clock = [Diagnostics.Stopwatch]::StartNew()
            Enter-Cell $book 'Time.Running' $true
            $rows = Watch-Clock $book $names $pace.seconds $pace.until
            $took = $clock.Elapsed.TotalSeconds
            Enter-Cell $book 'Time.Running' $false
            $end = Row $book $names
            $seen["running_$($pace.throttle)"] = [ordered]@{ zero = "$($zero.Tick)"; seconds = $took; ticks = @($rows | ForEach-Object { "$($_.Tick)" }) -join ' '; end = "$($end.Tick)"; differ = @(Differences (@($rows) + $end) $expected $names) }
        }
        $found.models += $seen
        $book.Close($false)
        # Opened again at once, and after more than the second that a model is remembered.
        foreach ($wait in 0, 1500) {
            Start-Sleep -Milliseconds $wait
            $book = $excel.Workbooks.Open($model.book); $excel.CalculateFull()
            $seen["opened_after_$wait"] = "$((Row $book $names).Tick)"
            $book.Close($false)
        }
    }

    if ($job.models.Count -ge 2) {
        # Two models at once, each at its own speed.
        $excel.RTD.ThrottleInterval = 0
        Start-Sleep -Milliseconds 1500
        $books = @($job.models[0..1] | ForEach-Object { $excel.Workbooks.Open($_.book) })
        $excel.CalculateFull()
        Enter-Cell $books[0] 'Time.Rate' 20; Enter-Cell $books[1] 'Time.Rate' 5
        $books | ForEach-Object { Enter-Cell $_ 'Time.Running' $true }
        [void](Watch-Clock $books[0] @() 3 0)
        $books | ForEach-Object { Enter-Cell $_ 'Time.Running' $false }
        $found['two_at_once'] = @($books | ForEach-Object { "$((Row $_ @()).Tick)" }) -join ' '
        # Manual calculation: how many ticks go by, and is the model still right after F9?
        $names = @((Get-Content -LiteralPath $job.models[0].ticks -TotalCount 1).Split(',') | Select-Object -Skip 1)
        $excel.Calculation = -4135
        Enter-Cell $books[0] 'Time.Running' $true; $excel.Calculate()
        [void](Watch-Clock $books[0] @() 2 0)
        $excel.Calculate(); $manual = Row $books[0] $names
        $found['manual'] = [ordered]@{ tick = "$($manual.Tick)"; names = $names -join ','; values = @($manual.Values | ForEach-Object { "$_" }) -join ',' }
        $excel.Calculation = -4105
        $books | ForEach-Object { $_.Close($false) }
    }
} catch {
    $found['stopped'] = "$_ $($_.ScriptStackTrace)"
} finally {
    $excel.RTD.ThrottleInterval = $throttle
    $found['throttle_after'] = [int]$excel.RTD.ThrottleInterval
    $remove = Start-Process regsvr32.exe -ArgumentList '/s', '/u', "`"$($job.addin)`"" -Wait -PassThru
    Check 'the entry is gone after removal' (-not (Test-Path $entry)) $remove.ExitCode
    [IO.File]::WriteAllText($Result, ((ConvertTo-Json -InputObject $found -Depth 10) + "`n"), [Text.UTF8Encoding]::new($false))
}
