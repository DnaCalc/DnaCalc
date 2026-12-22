# Which number format Excel gives a General cell for a typed text or a formula (dc-lsljd, dc-ye8dd).
# Follows ../ww35-2026-12-05/typed-entry-job.ps1, whose 97 texts are not asked again.
# Uses its own Excel process, a new workbook, no VBA. Writes into the folder given:
#   literals.tsv   a text through Range.Formula (en-US) and Range.FormulaLocal (this user's region)
#   formulas.tsv   a formula through Range.Formula, over the formatted cells of the sheet "In"
#   existing.tsv   a text or formula put in a cell that already has a number format
#   formats.xlsx   every cell of the three lists, so the stored format ids can be read
param([string]$Out = $PSScriptRoot)
$ErrorActionPreference = 'Stop'
$app = New-Object -ComObject Excel.Application
[uint32]$excelId = 0
try {
 $sig = Add-Type -MemberDefinition '[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);' -Name W -Namespace N -PassThru
 [void]$sig::GetWindowThreadProcessId([IntPtr]$app.Hwnd, [ref]$excelId)
 $app.DisplayAlerts = $false; $app.Visible = $false
 [ordered]@{ excel = $app.Version; build = $app.Build; culture = (Get-Culture).Name; date = (Get-Date).ToString('yyyy-MM-dd'); dec = $app.International(3); thou = $app.International(4); country = $app.International(2) } |
  ConvertTo-Json | Set-Content "$Out\meta.json"
 $wb = $app.Workbooks.Add()
 while ($wb.Worksheets.Count -lt 5) { [void]$wb.Worksheets.Add([Type]::Missing, $wb.Worksheets.Item($wb.Worksheets.Count)) }
 $names = 'Us', 'Local', 'In', 'Formulas', 'Existing'
 for ($i = 0; $i -lt 5; $i++) { $wb.Worksheets.Item($i + 1).Name = $names[$i] }

 function Row($label, $cell) {
  $v = $cell.Value2
  $type = if ($null -eq $v) { 'null' } else { $v.GetType().Name }
  $shown = if ($v -is [double]) { $v.ToString('R', [Globalization.CultureInfo]::InvariantCulture) } else { "$v" }
  ($label + @($cell.NumberFormat, $type, $shown, $cell.Text, $cell.Formula)) -join "`t"
 }
 function Put($label, $cell, $text, [switch]$Local) {
  try { if ($Local) { $cell.FormulaLocal = $text } else { $cell.Formula = $text }; Row $label $cell }
  catch { ($label + "ERROR: $($_.Exception.Message.Split("`n")[0])") -join "`t" }
 }

 # 1. typed texts
 $texts = @(
  # a date with a time
  '1/3/2020 1:30', '2020-01-03 13:45', '2020-01-03 1:30:45', '2020-01-03 1:30 PM', '2020-01-03 1:30:45 PM', '3 Jan 2020 1:30', '3-Jan 1:30', 'Jan 2020 1:30', '1:30 2020-01-03', '2020-01-03 1:30:45.5', '2020-01-03 25:00', '2020-01-03 0:00',
  # other dates
  '2020/1/3', '20/1/3', '2020-01', '1/2020', '1/32', '13/2', 'January 2020', 'Jan 32', 'Jan-32', '3 January', '3 January 2020', '3-Jan-20', 'Jan 3, 20', 'January 3',
  # times
  '1:30:00', '0:00', '23:59:59', '24:00:00', '25:30:15', '100:00', '30:00.5', '1:30.5', '90:30', '0:90', '1:30:60', '1:30:45.', '1:30:45.123', '25:00:00.5', '1 PM', '1p', '12:30 AM', '1:30 a', '-1:30', '9999:00',
  # percentages
  '50%', '0%', '100%', '1.0%', '1.25%', '1.234%', '.5%', '5.%', '1,234%', '1 234%', '1,234.5%', '(5%)', '(5)%', '-1.5%', '+5%', '1e2%', '1.5e1%', '1 1/2%',
  # currency
  '$0', '$1234', '$1,234', '$1.5', '$1.50', '$1.234', '$.5', '$5.', '$ 5', '-$1.5', '($1,234.50)', '$-5', '+$5', '$1e3', '$1 1/2', 'R5', 'R 5', '-R5', 'R1 234', 'R1 234.50', 'R1.5',
  # grouped numbers
  '1 234', '1 234.5', '1 234.56', '-1,234', '+1,234', '(1,234)', '(1,234.5)', '1,234.', '1,234.0', '1,234.567', '1,234e2', '1234,567', '1,234,567',
  # exponents
  '1e-3', '1E+21', '-1e3', '(1e3)', '1.23456e5', '+1e3', '1e308', '0e0',
  # fractions
  '0 1/2', '1 10/16', '1 12/25', '1 1/100', '1 1/1000', '12 3/4', '-1 1/2', '(1 1/2)', '$1 1/2', '1 5/4', '1 10/20', '0 100/3',
  # plain
  '(12.5)', '- 5', '1234567890123', '--5', '+-5', '-A1', '+A1', '-A1+2', '+5-3', '-(5)', '1.50', '€5.50', '€1 234')
 $rows = New-Object System.Collections.Generic.List[string]
 $rows.Add("route`tinput`tNumberFormat`tValue2type`tValue2`tText`tFormula")
 $n = 0
 foreach ($t in $texts) {
  $n++
  $rows.Add((Put @('Formula', $t) $wb.Worksheets.Item('Us').Cells.Item($n, 1) $t))
  $rows.Add((Put @('FormulaLocal', $t) $wb.Worksheets.Item('Local').Cells.Item($n, 1) $t -Local))
 }
 $rows | Set-Content "$Out\literals.tsv" -Encoding utf8

 # 2. formulas over formatted cells. In!A1:A14, values 1 to 14 steps apart, one format each; B1 General.
 $in = $wb.Worksheets.Item('In')
 $formats = [ordered]@{ A1 = 'm/d/yyyy'; A2 = 'h:mm'; A3 = 'm/d/yyyy h:mm'; A4 = '0%'; A5 = '0.00%'; A6 = '$#,##0.00'; A7 = '#,##0.00'; A8 = '0.00E+00'; A9 = '0.000'; A10 = '@'; A11 = 'd-mmm-yy'; A12 = '[h]:mm:ss'; A13 = '#,##0'; A14 = '"x"0' }
 foreach ($k in $formats.Keys) { $in.Range($k).NumberFormat = $formats[$k]; $in.Range($k).Value2 = 43833.25 }
 $in.Range('B1:B3').Value2 = 5
 $in.Range('C1').Formula = '=A1'   # a formula cell that took its format
 $in.Range('D1').NumberFormat = 'm/d/yyyy'  # an empty formatted cell
 $wb.Names.Add('Due', '=In!$A$1') | Out-Null
 $formulas = @(
  '=NOW()', '=TODAY()', '=now( )', '=NOW()+1', '=1+NOW()', '=TODAY()-7', '=TODAY()+1', '=TODAY()-TODAY()', '=TODAY()-In!A1', '=NOW()-TODAY()', '=TODAY()*2', '=-TODAY()', '=(TODAY())', '=+TODAY()', '=INT(NOW())', '=MOD(NOW(),1)', '=TODAY()+TIME(1,2,3)', '=TODAY()&""', '=TODAY()>1',
  '=DATE(2020,1,3)', '=DATE(2020,1,3)+1', '=DATE(2020,1,3)+TIME(1,2,3)', '=DATE(2020,1,3)-DATE(2020,1,1)', '=TIME(1,30,0)', '=TIME(1,30,0)*24', '=TIME(1,2,3)+TIME(1,1,1)', '=DATEVALUE("2020-01-03")', '=TIMEVALUE("1:30")', '=EDATE(In!A1,1)', '=EOMONTH(In!A1,0)', '=WORKDAY(In!A1,5)', '=YEAR(In!A1)', '=DAY(In!A1)', '=DAYS(In!A1,1)', '=HOUR(In!A2)', '=WEEKDAY(In!A1)', '=DATEDIF(1,In!A1,"d")',
  '=PMT(0.01,12,100)', '=PV(0.01,12,-10)', '=FV(0.01,12,-10)', '=NPV(0.1,1,2)', '=IPMT(0.01,1,12,100)', '=PPMT(0.01,1,12,100)', '=RATE(12,-10,100)', '=IRR({-10,6,6})', '=MIRR({-10,6,6},0.1,0.1)', '=XIRR({-10,11},{40000,40365})', '=XNPV(0.1,{-10,11},{40000,40365})', '=NPER(0.01,-10,100)', '=SLN(100,10,5)', '=SYD(100,10,5,1)', '=DB(100,10,5,1)', '=DDB(100,10,5,1)', '=VDB(100,10,5,0,1)', '=CUMIPMT(0.01,12,100,1,2,0)', '=EFFECT(0.1,4)', '=DOLLARDE(1.02,16)', '=PMT(0.01,12,100)+1', '=-PMT(0.01,12,100)', '=ROUND(PMT(0.01,12,100),2)', '=PMT(0.01,12,100)*2', '=IF(TRUE,PMT(0.01,12,100),0)', '=DOLLAR(5)',
  '=In!A1', '=In!A2', '=In!A3', '=In!A4', '=In!A5', '=In!A6', '=In!A7', '=In!A8', '=In!A9', '=In!A10', '=In!A11', '=In!A12', '=In!A13', '=In!A14', '=In!B1', '=In!C1', '=In!D1', '=Due', '=(In!A1)', '=+In!A1', '=-In!A1', '=--In!A1', '=In!A4%', '=5%', '=In!B1%', '=1/2', '=$A$1', '=1e3', '="1/3"+0',
  '=In!A1+1', '=1+In!A1', '=In!A1-1', '=In!A1*2', '=2*In!A1', '=In!A1/2', '=In!A1^2', '=In!A1+In!A1', '=In!A1-In!A1', '=In!A1-In!A11', '=In!A1+In!A2', '=In!A2+In!A1', '=In!A3-In!A1', '=In!A2-In!A2', '=In!A2*24', '=In!A1+In!B1', '=In!B1+In!A1', '=In!B1-In!A1', '=In!A4+1', '=1+In!A4', '=1-In!A4', '=In!A4*2', '=2*In!A4', '=In!B1*In!A4', '=In!A4*In!B1', '=In!A4*In!A4', '=In!A4+In!A4', '=In!A4/2', '=In!A4+In!A5', '=In!A5+In!A4', '=In!A6+1', '=In!A6*2', '=2*In!A6', '=In!A6*In!A4', '=In!A4*In!A6', '=In!A6/In!A6', '=In!A6-In!A6', '=In!A6+In!A7', '=In!A7+In!A6', '=In!A7*2', '=In!A7+1', '=In!A13+1', '=In!A13+In!A7', '=In!A8+1', '=In!A8*2', '=In!A9+1', '=In!A9*2', '=In!A9+In!A7', '=In!A14+1', '=In!A1+In!A4', '=In!A4+In!A1', '=In!A1*In!A4', '=In!A1&""', '=In!A1=1', '=In!A1>In!A2', '=5%+1', '=1+5%', '=In!B1+In!B2',
  '=SUM(In!A1:A1)', '=SUM(In!A1,1)', '=SUM(1,In!A1)', '=SUM(In!A6:A7)', '=SUM(In!A7:A6)', '=SUM(In!A4:A5)', '=SUM(In!B1:B3)', '=SUM(In!B1,In!A1)', '=AVERAGE(In!A4:A5)', '=AVERAGE(In!A1:A3)', '=MAX(In!A1:A3)', '=MIN(In!A1:A3)', '=MAX(In!A1,1)', '=COUNT(In!A1:A3)', '=COUNTA(In!A1:A3)', '=SUMIF(In!A6:A7,">0")', '=SUMIF(In!B1:B3,">0",In!A6:A8)', '=SUMPRODUCT(In!A6:A7)', '=SUMPRODUCT(In!A6:A7,In!B1:B2)', '=PRODUCT(In!A6:A7)', '=SUBTOTAL(9,In!A6:A7)', '=MEDIAN(In!A6:A7)', '=STDEV(In!A6:A7)', '=LARGE(In!A1:A3,1)',
  '=IF(TRUE,In!A1,0)', '=IF(FALSE,In!A1,0)', '=IF(TRUE,0,In!A1)', '=IF(In!A1>1,1,2)', '=IFERROR(In!A1,0)', '=CHOOSE(1,In!A1,In!A4)', '=CHOOSE(2,In!A1,In!A4)', '=INDEX(In!A1:A5,1)', '=INDEX(In!A1:A5,4)', '=VLOOKUP(43833.25,In!A1:B3,1,FALSE)', '=VLOOKUP(43833.25,In!A1:B3,2,FALSE)', '=XLOOKUP(5,In!B1:B3,In!A1:A3)', '=LOOKUP(5,In!B1:B3,In!A1:A3)', '=OFFSET(In!A1,0,0)', '=INDIRECT("In!A1")', '=MATCH(1,In!A1:A3)', '=ROUND(In!A6,0)', '=ROUND(In!A1,0)', '=ABS(In!A6)', '=INT(In!A3)', '=INT(In!A1)', '=MOD(In!A3,1)', '=SQRT(In!A6)', '=TEXT(In!A1,"0")', '=VALUE("5%")', '=VALUE("1/3/2020")', '=N(In!A1)', '=T(In!A1)', '=TRANSPOSE(In!A1)', '=LET(x,In!A1,x)', '=LET(x,1,x+In!A1)', '=LAMBDA(x,x)(In!A1)', '=SORT(In!A1:A3)', '=UNIQUE(In!A1:A3)', '=SEQUENCE(2,1,In!A1)', '=In!A1:A3', '=ISNUMBER(In!A1)', '=ROW(In!A1)')
 $rows = New-Object System.Collections.Generic.List[string]
 $rows.Add("property`tinput`tNumberFormat`tValue2type`tValue2`tText`tFormula")
 $n = 0
 $sheet = $wb.Worksheets.Item('Formulas')
 foreach ($f in $formulas) {
  $n++
  $rows.Add((Put @('Formula', $f) $sheet.Cells.Item($n * 4, 1) $f))
  try { $c = $sheet.Cells.Item($n * 4, 3); $c.Formula2 = $f; $rows.Add((Row @('Formula2', $f) $c)) } catch { $rows.Add("Formula2`t$f`tERROR: $($_.Exception.Message.Split("`n")[0])") }
 }
 $rows | Set-Content "$Out\formulas.tsv" -Encoding utf8

 # 3. a cell that has a format already; then a second entry over the first
 $sheet = $wb.Worksheets.Item('Existing')
 $rows = New-Object System.Collections.Generic.List[string]
 $rows.Add("how`tstart`tinput`tNumberFormat`tValue2type`tValue2`tText`tFormula")
 $n = 0
 foreach ($start in '0', '0.00', '#,##0', '0%', '0.00%', '$#,##0.00', 'm/d/yyyy', 'd-mmm', 'h:mm', '0.00E+00', '"x"0', '0.000', '@', 'General;General') {
  foreach ($t in '5', '50%', '1.5%', '1/2', '1 1/2', '3 Jan 2020', '1:30', '1:30 PM', '$5', '1,234.5', '1e3', '=TODAY()', '=In!A1', '=In!A4', '=PMT(0.01,12,100)') {
   $n++; $c = $sheet.Cells.Item($n, 1); $c.NumberFormat = $start
   $rows.Add((Put @('set', $start, $t) $c $t))
  }
 }
 foreach ($first in '50%', '1.5%', '1/2', '1:30', '3 Jan 2020', '$5', '1,234', '1e3', '1 1/2', '=TODAY()', '=In!A1', '=In!A6') {
  foreach ($t in '5', '50%', '1.5%', '1/2', '1:30', '3 Jan 2020', '$5', '1,234.5', '1e3', 'abc', '=TODAY()', '=In!A4', '=1+1') {
   $n++; $c = $sheet.Cells.Item($n, 1); $c.Formula = $first
   $rows.Add((Put @('entered', $first, $t) $c $t))
  }
 }
 $rows | Set-Content "$Out\existing.tsv" -Encoding utf8
 $wb.SaveAs("$Out\formats.xlsx", 51)
 $wb.Close($false)
} finally {
 try { $app.Quit() } catch { }
 Start-Sleep 2
 if ($excelId) { Stop-Process -Id $excelId -Force -ErrorAction SilentlyContinue }
}
