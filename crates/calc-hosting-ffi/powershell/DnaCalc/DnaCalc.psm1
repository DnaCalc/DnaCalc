# The engine of this PowerShell session. $dna has every worksheet function as a method: $dna.PMT(0.01, 360, 100000).
# Import-Module DnaCalc -ArgumentList Intel gives the answers the last bits of Intel's processors on every machine, and Amd
# those of AMD's. Without it they are this machine's own, as in Excel. $dna.Processor says which it is.
# -ArgumentList Default, 2611 gives the answers of that version of Excel; without it they are those of the newest known.
param([ValidateSet('Default', 'This', 'Intel', 'Amd')][string]$Processor = 'Default', [int]$ExcelVersion = 0)
$dna = [DnaCalc.DnaCalcEngine]::new('en-US', $null, 0, 'Off', $Processor, $ExcelVersion)
$names = $null
$ExecutionContext.SessionState.Module.OnRemove = { $dna.Dispose() }

# A value without PowerShell's wrapper; a list of lists becomes rows and columns.
function ToExcel($value) {
    if ($null -eq $value) { return $null }
    $value = $value.psobject.BaseObject
    if ($value -is [string] -or $value -is [DnaCalc.DnaCalcCells] -or $value -isnot [System.Collections.IList]) { return $value }
    if ($value -is [array] -and $value.Rank -eq 2) { return , $value }
    $rows = @($value)
    $nested = $rows.Count -gt 0 -and $rows[0] -is [System.Collections.IList]
    $columns = if ($nested) { ($rows | ForEach-Object { $_.Count } | Measure-Object -Maximum).Maximum } else { 1 }
    # A flat list is a column, as the lines of a pipeline are.
    $cells = [object[,]]::new($rows.Count, $columns)
    for ($r = 0; $r -lt $rows.Count; $r++) {
        for ($c = 0; $c -lt $columns; $c++) {
            $one = if ($nested) { if ($c -lt $rows[$r].Count) { $rows[$r][$c] } } else { $rows[$r] }
            # The place of a $null stays as it is. An `if` that gives nothing would put an object of PowerShell there.
            if ($null -ne $one) { $cells[$r, $c] = $one.psobject.BaseObject }
        }
    }
    , $cells
}

# One value as it is, a column as a list, and more columns as one array for each row.
function FromExcel($answer) {
    if ($answer -isnot [object[,]]) { return $answer }
    $rows, $columns = $answer.GetLength(0), $answer.GetLength(1)
    for ($r = 0; $r -lt $rows; $r++) {
        if ($columns -eq 1) { $answer[$r, 0]; continue }
        , @(for ($c = 0; $c -lt $columns; $c++) { $answer[$r, $c] })
    }
}

# A function's parameter as Invoke-DnaFunction has it: with a _ where PowerShell has a parameter of that name, as for pv.
$taken = 'Name', 'Arguments', 'InputObject' + [System.Management.Automation.Cmdlet]::CommonParameters + 'pv', 'ea', 'ev', 'ov', 'ob', 'vb', 'db', 'wa', 'wv', 'ia', 'iv', 'proga'
function Parameter($name) { if ($name -in $taken) { "${name}_" } else { $name } }

function Names { if (-not $script:names) { $script:names = $dna.List() }; $script:names }

<#
.SYNOPSIS
Calculates one of Excel's worksheet functions.
.DESCRIPTION
The function's own parameters can be given by name, with completion, or by position. A name that PowerShell keeps for
itself has a _ after it: -pv_. A list is a column of values and
a list of lists is rows. An Excel error such as #DIV/0! is an answer, a value of [DnaCalc.DnaCalcError], and not an error
of PowerShell.
.PARAMETER Name
The function, as Excel spells it. Press Tab to complete it.
.PARAMETER Arguments
The arguments in order.
.PARAMETER InputObject
Values from the pipeline, which become the first argument, as one column.
.EXAMPLE
Invoke-DnaFunction PMT -rate (0.0925/12) -nper 240 -pv_ -250000
.EXAMPLE
Get-ChildItem | ForEach-Object Length | Invoke-DnaFunction MEDIAN
.EXAMPLE
Invoke-DnaFunction XLOOKUP b @('a', 'b') @(1, 2)
.LINK
Get-DnaFunction
#>
function Invoke-DnaFunction {
    [CmdletBinding(PositionalBinding = $false)]
    param(
        [Parameter(Mandatory, Position = 0)]
        [ArgumentCompleter({ param($c, $p, $word) (& (Get-Module DnaCalc) { Names }).Where{ $_.Available -and $_.Name -like "$word*" }.ForEach{
                    [System.Management.Automation.CompletionResult]::new($_.Name, $_.Name, 'ParameterValue', "$($_.Signature)`n$($_.Description)") } })]
        [string]$Name,
        [Parameter(Position = 1, ValueFromRemainingArguments)][object[]]$Arguments,
        [Parameter(ValueFromPipeline)][object]$InputObject
    )
    dynamicparam {
        $made = [System.Management.Automation.RuntimeDefinedParameterDictionary]::new()
        if ($Name -and ($known = try { $dna.Parameters($Name) } catch { })) {
            foreach ($one in $known) {
                $called = Parameter $one.Name
                $about = [System.Management.Automation.ParameterAttribute]@{ HelpMessage = "$(if ($one.Optional) { 'optional' } else { 'needed' })" }
                $made[$called] = [System.Management.Automation.RuntimeDefinedParameter]::new($called, [object], [Attribute[]]$about)
            }
        }
        $made
    }
    begin { $piped = [System.Collections.Generic.List[object]]::new() }
    process { if ($PSBoundParameters.ContainsKey('InputObject')) { $piped.Add($InputObject) } }
    end {
        $parameters = $dna.Parameters($Name)
        if ($PSBoundParameters.ContainsKey('PipelineVariable') -and $parameters.Name -contains 'pv') {
            throw 'PowerShell keeps -pv for itself: give -pv_, or the arguments in order.'
        }
        $given = [System.Collections.Generic.List[object]]::new()
        if ($piped.Count) { $given.Add((ToExcel $piped.ToArray())) }
        foreach ($one in $Arguments) { $given.Add((ToExcel $one)) }
        $at = 0
        foreach ($one in $parameters) {
            $called = Parameter $one.Name
            if ($PSBoundParameters.ContainsKey($called)) {
                while ($given.Count -lt $at) { $given.Add([DnaCalc.DnaCalcMissing]::Value) }
                # The arguments without a name go on in the places after it.
                $given.Insert($at, (ToExcel $PSBoundParameters[$called]))
            }
            $at++
        }
        FromExcel ($dna.Call($Name, $given.ToArray()))
    }
}

<#
.SYNOPSIS
Lists Excel's worksheet functions, with what each does and its parameters.
.PARAMETER Name
A name or a pattern such as *IFS.
.EXAMPLE
Get-DnaFunction XLOOKUP | Format-List
.EXAMPLE
Get-DnaFunction *IFS
#>
function Get-DnaFunction {
    [CmdletBinding()]
    param([Parameter(Position = 0, ValueFromPipeline)][SupportsWildcards()][string]$Name = '*')
    process {
        foreach ($one in (Names).Where{ $_.Name -like $Name }) {
            $one | Add-Member -PassThru -Force ScriptProperty Parameters { (Get-Module DnaCalc).SessionState.PSVariable.GetValue('dna').Parameters($this.Name) }
        }
    }
}

<#
.SYNOPSIS
Makes a script block a worksheet function, for formulas and workbooks.
.EXAMPLE
Register-DnaFunction RATE_FOR { param($score) if ($score -ge 700) { 0.0925 } else { 0.115 } }
Invoke-DnaFormula '=RATE_FOR(712)*100'
#>
function Register-DnaFunction {
    [CmdletBinding()]
    param([Parameter(Mandatory, Position = 0)][string]$Name, [Parameter(Mandatory, Position = 1)][scriptblock]$ScriptBlock)
    $convert = ${function:ToExcel}
    $call = { param([object[]]$given)
        $answer = & $ScriptBlock @given
        , (& $convert $answer)
    }.GetNewClosure()
    $dna.Define($Name, [Func[object[], object]]$call)
}

function Formula([string]$Formula, [hashtable]$Cells) {
    $made = $dna.Formula($Formula)
    foreach ($at in $Cells.Keys) { $made.set_Item($at, (ToExcel $Cells[$at])) }
    $made
}

<#
.SYNOPSIS
Calculates a formula, with the cells it reads.
.PARAMETER Cells
What the cells hold: a value for one cell, a list for a column, a list of lists for rows.
.PARAMETER Format
A number format; the answer is then the text a cell shows.
.EXAMPLE
Invoke-DnaFormula '=SUM(A1:A3)*B1' -Cells @{ 'A1:A3' = 1, 2, 3; B1 = 10 }
.EXAMPLE
Invoke-DnaFormula '=EDATE(DATE(2026,1,31),1)' -Format 'd mmm yyyy'
#>
function Invoke-DnaFormula {
    [CmdletBinding()]
    param([Parameter(Mandatory, Position = 0, ValueFromPipeline)][string]$Formula, [hashtable]$Cells = @{}, [string]$Format)
    process {
        $made = Formula $Formula $Cells
        if ($Format) { FromExcel $made.Shown($Format) } else { FromExcel $made.Value }
    }
}

<#
.SYNOPSIS
Shows how a formula comes to its value, part by part.
.PARAMETER Workbook
A workbook; Formula is then the address of a cell in it.
.EXAMPLE
Get-DnaFormulaStep '=IF(A1>10,A1*2,0)' -Cells @{ A1 = 12 }
#>
function Get-DnaFormulaStep {
    [CmdletBinding()]
    param([Parameter(Mandatory, Position = 0)][string]$Formula, [hashtable]$Cells = @{}, [DnaCalc.DnaCalcWorkbook]$Workbook)
    $steps = if ($Workbook) { $Workbook.Steps($Formula) } else { (Formula $Formula $Cells).Steps }
    foreach ($step in $steps) {
        [pscustomobject]@{ PSTypeName = 'DnaCalc.FormulaStep'; Part = ('  ' * $step.Depth) + $step.Text; Value = $step.Value }
    }
}

<#
.SYNOPSIS
Makes an empty workbook.
#>
function New-DnaWorkbook { [CmdletBinding()] param() $dna.NewWorkbook() }

<#
.SYNOPSIS
Opens an Excel file (.xlsx, .xlsm, .xlsb). Its macros do not run.
.EXAMPLE
$book = Open-DnaWorkbook model.xlsx
#>
function Open-DnaWorkbook {
    [CmdletBinding()]
    param([Parameter(Mandatory, Position = 0, ValueFromPipelineByPropertyName)][Alias('FullName')][string]$Path)
    process { $dna.OpenWorkbook((Convert-Path -LiteralPath $Path)) }
}

<#
.SYNOPSIS
Saves a workbook as an Excel file.
#>
function Save-DnaWorkbook {
    [CmdletBinding(SupportsShouldProcess)]
    param([Parameter(Mandatory, Position = 0)][DnaCalc.DnaCalcWorkbook]$Workbook, [Parameter(Mandatory, Position = 1)][string]$Path)
    $full = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Path)
    if ($PSCmdlet.ShouldProcess($full, 'Save')) { $Workbook.Save($full) }
}

<#
.SYNOPSIS
Closes a workbook.
#>
function Close-DnaWorkbook { [CmdletBinding()] param([Parameter(Mandatory, Position = 0)][DnaCalc.DnaCalcWorkbook]$Workbook) $Workbook.Close() }

<#
.SYNOPSIS
Reads cells, calculated. One cell is a value, one column a list, and more columns one array for each row.
.EXAMPLE
Get-DnaCell $book 'Rates!B2:B9'
#>
function Get-DnaCell {
    [CmdletBinding()]
    param([Parameter(Mandatory, Position = 0)][DnaCalc.DnaCalcWorkbook]$Workbook, [Parameter(Mandatory, Position = 1)][string]$Address)
    FromExcel $Workbook.get_Item($Address)
}

<#
.SYNOPSIS
Writes values, or a formula, to cells.
.EXAMPLE
Set-DnaCell $book A1:A3 1, 2, 3
Set-DnaCell $book B1 '=SUM(A1:A3)'
#>
function Set-DnaCell {
    [CmdletBinding()]
    param([Parameter(Mandatory, Position = 0)][DnaCalc.DnaCalcWorkbook]$Workbook, [Parameter(Mandatory, Position = 1)][string]$Address,
        [Parameter(Mandatory, Position = 2)][AllowNull()][object]$Value)
    $Workbook.set_Item($Address, (ToExcel $Value))
}

<#
.SYNOPSIS
Reads cells with headings as objects, one for each row. Cells that show a date give a DateTime.
.EXAMPLE
Import-DnaTable $book 'Sales!A1:D200' | Where-Object Amount -gt 1000
#>
function Import-DnaTable {
    [CmdletBinding()]
    param([Parameter(Mandatory, Position = 0)][DnaCalc.DnaCalcWorkbook]$Workbook, [Parameter(Mandatory, Position = 1)][string]$Address)
    $cells = $Workbook.get_Item($Address)
    $dated = (New-DnaApplication $Workbook).Range($Address).Value()
    for ($r = 1; $r -lt $cells.GetLength(0); $r++) {
        $row = [ordered]@{}
        for ($c = 0; $c -lt $cells.GetLength(1); $c++) {
            $row["$($cells[0, $c])"] = if ($dated[($r + 1), ($c + 1)] -is [datetime]) { $dated[($r + 1), ($c + 1)] }
                elseif ($cells[$r, $c] -isnot [DnaCalc.DnaCalcEmpty]) { $cells[$r, $c] }
        }
        [pscustomobject]$row
    }
}

<#
.SYNOPSIS
Writes objects to cells, with their property names as headings.
.EXAMPLE
Get-Process | Select-Object Name, Id, WorkingSet64 | Export-DnaTable $book A1
#>
function Export-DnaTable {
    [CmdletBinding()]
    param([Parameter(Mandatory, Position = 0)][DnaCalc.DnaCalcWorkbook]$Workbook, [Parameter(Position = 1)][string]$Address = 'A1',
        [Parameter(Mandatory, ValueFromPipeline)][psobject]$InputObject)
    begin { $rows = [System.Collections.Generic.List[psobject]]::new() }
    process { $rows.Add($InputObject) }
    end {
        $heads = @($rows[0].psobject.Properties.Name)
        $cells = [object[,]]::new($rows.Count + 1, $heads.Count)
        # The columns whose first value is a date.
        $dates = [System.Collections.Generic.List[int]]::new()
        for ($c = 0; $c -lt $heads.Count; $c++) {
            $cells[0, $c] = $heads[$c]
            $first = $null
            for ($r = 0; $r -lt $rows.Count; $r++) {
                $one = $rows[$r].($heads[$c])
                # As in ToExcel, a $null leaves its cell empty.
                if ($null -eq $one) { continue }
                $one = $one.psobject.BaseObject
                # An error and an empty cell are values of a cell. Any other object goes in as its text.
                $held = $one -is [DnaCalc.DnaCalcError] -or $one -is [DnaCalc.DnaCalcEmpty]
                $cells[($r + 1), $c] = if ($held -or ($one -is [IConvertible] -and $one -isnot [enum])) { $one } else { "$one" }
                if ($null -eq $first -and !$held) { $first = $one }
            }
            if ($first -is [datetime]) { $dates.Add($c + 1) }
        }
        # The table fills the cells from the first one of Address to this one. A name or a sheet means what it does in this workbook.
        $first = (New-DnaApplication $Workbook).Range($Address).Cells.Item(1, 1)
        $sheet = if ($Address -notmatch '^\$?[a-z]{1,3}\$?[0-9]+(:|$)') { "'$($first.Worksheet.Name.Replace("'", "''"))'!" }
        $last = $first.Offset($rows.Count, $heads.Count - 1).Address($false, $false)
        $Address = $sheet + $first.Address($false, $false)
        $Workbook.set_Item("${Address}:$last", $cells)
        $area = (New-DnaApplication $Workbook).Range("${Address}:$last")
        foreach ($column in $dates) { $area.Columns.Item($column).NumberFormat = 'yyyy-mm-dd hh:mm:ss' }
    }
}

<#
.SYNOPSIS
Gives DNA Calc's own Application object, with the member names of Excel's object model. It never starts or replaces Excel.
.DESCRIPTION
A script written for Excel's Application object runs on this one where DNA Calc has the member. The classes are those of
Microsoft.Office.Interop.Excel.
.PARAMETER Workbook
The workbook the application holds; a new one by default.
.EXAMPLE
$app = New-DnaApplication
$app.Range('A1').Value2 = 5
$app.Range('A2').Formula = '=A1*2'
#>
function New-DnaApplication {
    [CmdletBinding()]
    param([Parameter(Position = 0)][DnaCalc.DnaCalcWorkbook]$Workbook = $dna.NewWorkbook())
    [DnaCalc.DnaCalcObjectModel]::Application($Workbook)
}

Export-ModuleMember -Function *-Dna* -Variable dna
