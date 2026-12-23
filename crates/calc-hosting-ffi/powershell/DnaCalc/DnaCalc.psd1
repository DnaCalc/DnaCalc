@{
    RootModule = 'DnaCalc.psm1'
    ModuleVersion = '0.0.1'
    GUID = '6e0c0f0e-3b0e-4a52-9f0b-2f4d5d1c7a10'
    Author = 'DNA Calc'
    Description = "Excel's functions, formulas and workbooks in PowerShell, without Excel."
    PowerShellVersion = '7.6'
    RequiredAssemblies = @('lib/DnaCalc.dll', 'lib/DnaCalc.Excel.dll')
    FunctionsToExport = @(
        'Invoke-DnaFunction', 'Get-DnaFunction', 'Register-DnaFunction',
        'Invoke-DnaFormula', 'Get-DnaFormulaStep',
        'New-DnaWorkbook', 'Open-DnaWorkbook', 'Save-DnaWorkbook', 'Close-DnaWorkbook',
        'Get-DnaCell', 'Set-DnaCell', 'Import-DnaTable', 'Export-DnaTable',
        'New-DnaApplication')
    CmdletsToExport = @()
    VariablesToExport = @('dna')
    AliasesToExport = @()
}
