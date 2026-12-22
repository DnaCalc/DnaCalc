# The second round of job.ps1's questions (dc-lsljd): formulas over cells that hold Excel's built-in formats.
# In job.ps1 the date, time and currency cells had custom formats, so they said little about the built-in ones.
# Here each cell takes its format from a typed text, in any region. A job for tools/excel-session, as job.ps1.
# Writes beside $Result:
#   formulas2.tsv   formulas through Range.Formula
#   existing2.tsv   entries over formats the first round did not ask, and n/d in number cells
#   protected.tsv   texts put in unlocked cells of a protected sheet, by a program
#   formats2.xlsx   the cells of formulas2 and existing2, for the stored format ids
param([Parameter(Mandatory)]$OwnedExcel, [Parameter(Mandatory)][string]$Result)
$ErrorActionPreference = 'Stop'
$app = $OwnedExcel
$Out = Split-Path $Result
$wb = $null
try {
 $app.DisplayAlerts = $false
 $wb = $app.Workbooks.Add()
 while ($wb.Worksheets.Count -lt 4) { [void]$wb.Worksheets.Add([Type]::Missing, $wb.Worksheets.Item($wb.Worksheets.Count)) }
 $names = 'In', 'Formulas', 'Existing', 'Protected'
 for ($i = 0; $i -lt 4; $i++) { $wb.Worksheets.Item($i + 1).Name = $names[$i] }

 function Row($label, $cell) {
  $v = $cell.Value2
  $type = if ($null -eq $v) { 'null' } else { $v.GetType().Name }
  $shown = if ($v -is [double]) { $v.ToString('R', [Globalization.CultureInfo]::InvariantCulture) } else { "$v" }
  ($label + @($cell.NumberFormat, $type, $shown, $cell.Text, $cell.Formula)) -join "`t"
 }
 function Put($label, $cell, $text) {
  try { $cell.Formula = $text; Row $label $cell }
  catch { ($label + "ERROR: $($_.Exception.Message.Split("`n")[0])") -join "`t" }
 }

 # One column for each kind of format, three cells deep.
 $in = $wb.Worksheets.Item('In')
 $kinds = [ordered]@{ A = '1/3/2020'; B = '1/3/2020 1:30'; C = '1:30'; D = '1 PM'; E = '$1.5'; F = '$5'; G = '5%'; H = '1 1/2'; I = '3 Jan 2020'; J = '3-Jan'; K = 'Jan 2020'; L = '1:30:45'; M = '1:30.5'; N = '1,234'; O = '1,234.5'; P = '25:00'; Q = '5'; R = '1.5%'; S = '1e3' }
 foreach ($k in $kinds.Keys) { foreach ($r in 1, 2, 3) { $in.Range("$k$r").Formula = $kinds[$k] } }
 $in.Range('T1:T3').NumberFormat = '0'; $in.Range('T1:T3').Value2 = 5
 $in.Range('U1:U3').NumberFormat = '0.00'; $in.Range('U1:U3').Value2 = 5
 $in.Range('V1:V3').NumberFormat = '@'; $in.Range('V1:V3').Value2 = 'x'
 $in.Range('W1').Formula = '=A1'
 $in.Range('X1').Formula = '1/3/2020'; $in.Range('X1').ClearContents() | Out-Null  # empty, date format
 $wb.Names.Add('Due', '=In!$A$1') | Out-Null
 $wb.Names.Add('Rate', '=In!$G$1') | Out-Null

 $formulas = New-Object System.Collections.Generic.List[string]
 foreach ($k in 'A','B','C','D','E','F','G','H','I','J','K','L','M','N','O','P','R','S','T','U','V') {
  foreach ($t in '=In!#1', '=+In!#1', '=-In!#1', '=(In!#1)', '=In!#1+1', '=1+In!#1', '=In!#1-1', '=1-In!#1', '=In!#1*2', '=2*In!#1', '=In!#1/2', '=In!#1%', '=In!#1^2', '=In!#1-In!#2', '=In!#1+In!#2', '=In!#1*In!#2', '=In!#1/In!#2', '=In!#1+In!Q1', '=In!#1-In!Q1', '=In!Q1+In!#1', '=In!Q1-In!#1', '=SUM(In!#1:#3)', '=ROUND(In!#1,0)', '=In!#1&""') {
   $formulas.Add($t.Replace('#', $k))
  }
 }
 $pairs = 'A','B','C','E','G','H','N','S','T','V'
 foreach ($a in $pairs) { foreach ($b in $pairs) { if ($a -ne $b) { $formulas.Add("=In!${a}1+In!${b}1"); $formulas.Add("=In!${a}1-In!${b}1") } } }
 # Which functions pass on the format of what they read. # is a column.
 $functions = 'ABS(#1)', 'INT(#1)', 'TRUNC(#1)', 'TRUNC(#1,0)', 'ROUND(#1,2)', 'ROUNDUP(#1,0)', 'ROUNDDOWN(#1,0)', 'MROUND(#1,1)', 'CEILING(#1,1)', 'FLOOR(#1,1)', 'EVEN(#1)', 'ODD(#1)', 'SIGN(#1)', 'SQRT(#1)', 'EXP(#1)', 'LN(#1)', 'SIN(#1)', 'POWER(#1,2)', 'MOD(#1,1)', 'QUOTIENT(#1,2)', 'PRODUCT(#1:#3)', 'PRODUCT(#1,2)', 'SUMSQ(#1:#3)',
  'SUM(#1:#3)', 'SUM(#1)', 'SUM(#1,1)', 'SUM(1,#1)', 'SUM(Q1,#1)', 'SUM(Q1:Q3,#1:#3)', 'SUM(Q1:#3)', 'SUM(#1,Q1)', 'SUM(#1:#3,G1)', 'SUM(G1,#1)', 'SUM(#1+1)', 'SUM(#1*2)', 'SUM(-#1)', 'SUM((#1,#2))', 'SUM(SUM(#1))', 'SUM(ABS(#1))', 'SUM(#:#)', 'SUM(1:3)',
  'AVERAGE(#1:#3)', 'AVERAGE(1,#1)', 'AVERAGEA(#1:#3)', 'MAX(#1:#3)', 'MAX(1,#1)', 'MAXA(#1:#3)', 'MIN(#1:#3)', 'MINA(#1:#3)', 'MEDIAN(#1:#3)', 'MODE(#1:#3)', 'LARGE(#1:#3,1)', 'SMALL(#1:#3,1)', 'STDEV(#1:#3)', 'VAR(#1:#3)', 'STDEV.S(#1:#3)', 'GEOMEAN(#1:#3)', 'PERCENTILE(#1:#3,0.5)', 'QUARTILE(#1:#3,1)', 'RANK(#1,#1:#3)', 'COUNT(#1:#3)', 'COUNTA(#1:#3)', 'COUNTIF(#1:#3,">0")',
  'SUMIF(#1:#3,">0")', 'SUMIF(Q1:Q3,">0",#1:#3)', 'SUMIF(#1:#3,">0",Q1:Q3)', 'SUMIFS(#1:#3,Q1:Q3,">0")', 'AVERAGEIF(#1:#3,">0")', 'AVERAGEIF(Q1:Q3,">0",#1:#3)', 'AVERAGEIFS(#1:#3,Q1:Q3,">0")', 'MAXIFS(#1:#3,Q1:Q3,">0")', 'SUMPRODUCT(#1:#3)', 'SUMPRODUCT(#1:#3,Q1:Q3)', 'SUBTOTAL(9,#1:#3)', 'SUBTOTAL(1,#1:#3)', 'AGGREGATE(9,0,#1:#3)', 'DSUM(#1:#3,1,Q1:Q2)',
  'IF(TRUE,#1,0)', 'IF(TRUE,0,#1)', 'IF(#1>0,#1,#2)', 'IFERROR(#1,0)', 'IFNA(#1,0)', 'IFS(TRUE,#1)', 'SWITCH(1,1,#1)', 'CHOOSE(1,#1,Q1)', 'AND(#1)', 'N(#1)', 'T(#1)', 'VALUE(#1)', 'TEXT(#1,"0")', 'NA()', 'ISNUMBER(#1)',
  'INDEX(#1:#3,1)', 'INDEX(#1:#3,1,1)', 'VLOOKUP(#1,#1:#3,1,FALSE)', 'VLOOKUP(5,Q1:U3,2,FALSE)', 'HLOOKUP(#1,#1:#3,1,FALSE)', 'LOOKUP(#1,#1:#3)', 'XLOOKUP(5,Q1:Q3,#1:#3)', 'MATCH(#1,#1:#3,0)', 'OFFSET(#1,0,0)', 'INDIRECT("In!#1")', 'TRANSPOSE(#1:#3)', 'SORT(#1:#3)', 'UNIQUE(#1:#3)', 'FILTER(#1:#3,Q1:Q3>0)', 'SEQUENCE(2,1,#1)', 'TAKE(#1:#3,1)', 'VSTACK(#1,#2)', 'LET(x,#1,x)', 'LET(x,1,#1)', 'LET(x,1,#1+x)', 'LAMBDA(x,x)(#1)', 'REDUCE(0,#1:#3,LAMBDA(a,b,a+b))',
  'EDATE(#1,1)', 'EOMONTH(#1,0)', 'WORKDAY(#1,1)', 'YEAR(#1)', 'DATE(YEAR(#1),1,1)', 'DATEVALUE("2020-01-03")', 'RAND()+#1', 'IPMT(#1,1,12,100)', 'PMT(0.01,12,#1)', '#1:#3'
 foreach ($k in 'A', 'C', 'E', 'G', 'N') {
  foreach ($f in $functions) {
   # Every cell is on the sheet In.
   $formulas.Add('=' + [regex]::Replace($f.Replace('#', $k), '(?<![A-Za-z!".:])([A-U]\d(:[A-U]\d)?|[A-U]:[A-U]|1:3)(?![\w(])', 'In!$1'))
  }
 }
 foreach ($f in '=Due', '=Rate', '=Due+1', '=Rate+1', '=SUM(Due)', '=In!W1', '=In!X1', '=SUM(In!A:A)', '=In!$A$1', '=In!A1:A3+1', '=SUM(In!A1:A3+1)', '=NOW()-1', '=NOW()-NOW()', '=NOW()-In!A1', '=In!A1-NOW()', '=TODAY()-In!A1', '=In!A1-TODAY()', '=TIME(1,2,3)-TIME(1,1,1)', '=TODAY()-TIME(1,1,1)', '=TIME(1,1,1)+TODAY()', '=1-TIME(1,1,1)', '=PMT(0.01,12,100)-PMT(0.02,12,100)', '=PMT(0.01,12,100)+In!G1', '=In!G1+PMT(0.01,12,100)', '=PMT(0.01,12,100)/2', '=PMT(0.01,12,100)+TODAY()', '=IRR({-10,6,6})+1', '=1+IRR({-10,6,6})', '=IRR({-10,6,6})-IRR({-10,6,6})', '=ROUND(TODAY(),0)', '=ROUND(1,TODAY())', '=ABS(TODAY())', '=SUM(TODAY())', '=SUM(TODAY(),1)', '=SUM(1,TODAY())', '=MAX(TODAY(),1)', '=MAX(1,TODAY())', '=MIN(TODAY())', '=AVERAGE(TODAY())', '=IF(TRUE,TODAY(),0)', '=IF(TRUE,TODAY())', '=IFERROR(TODAY(),0)', '=CHOOSE(1,TODAY())', '=EDATE(TODAY(),1)', '=EOMONTH(TODAY(),0)', '=DATE(YEAR(TODAY()),1,1)', '=YEAR(TODAY())', '=MONTH(TODAY())', '=WEEKDAY(TODAY())', '=TODAY()/2', '=TODAY()^1', '=TODAY()%', '=(TODAY()+1)*1', '=(TODAY()-1)+1', '=TODAY()-(TODAY()-1)', '=TODAY()-TODAY()+1', '=1+TODAY()-TODAY()', '=INT(TODAY())', '=TRUNC(NOW())', '=MOD(TODAY(),7)', '=ROUND(NOW(),0)', '=ROUNDUP(NOW(),0)', '=ROUND(TIME(1,2,3),2)', '=LET(x,TODAY(),x)', '=LET(x,1,TODAY())', '=LAMBDA(x,TODAY())(1)', '=TEXT(TODAY(),"d")+1', '=N(TODAY())', '=SUM(PMT(0.01,12,100))', '=ABS(PMT(0.01,12,100))', '=-PMT(0.01,12,100)*2', '=ISPMT(0.01,1,12,100)', '=CUMPRINC(0.01,12,100,1,2,0)', '=RRI(12,1,2)', '=PDURATION(0.1,1,2)', '=FVSCHEDULE(1,{0.1})', '=NOMINAL(0.1,4)', '=PRICE(40000,42000,0.05,0.06,100,2)', '=YIELD(40000,42000,0.05,95,100,2)', '=DISC(40000,40365,97,100)', '=INTRATE(40000,40365,97,100)', '=RECEIVED(40000,40365,97,0.05)', '=ACCRINT(40000,40100,40200,0.1,1000,2)', '=TBILLPRICE(40000,40100,0.05)', '=TBILLYIELD(40000,40100,97)', '=COUPNCD(40000,42000,2)', '=COUPPCD(40000,42000,2)', '=AMORLINC(100,40000,40100,10,1,0.1)', '=RATE(12,-10,100)*12', '=RATE(12,-10,100)+1', '=DOLLARFR(1.125,16)', '=WORKDAY.INTL(TODAY(),1)', '=NETWORKDAYS(TODAY(),TODAY())', '=ISOWEEKNUM(TODAY())', '=PERCENTRANK({1,2,3},2)', '=PERCENTRANK.INC({1,2,3},2)', '=TODAY()=1', '=NOT(TODAY())', '={1,2}', '=TODAY()+{1,2}', '=SUM(TODAY()+{1,2})') { $formulas.Add($f) }

 $rows = New-Object System.Collections.Generic.List[string]
 $rows.Add("property`tinput`tNumberFormat`tValue2type`tValue2`tText`tFormula")
 $sheet = $wb.Worksheets.Item('Formulas')
 $n = 0
 foreach ($f in $formulas) {
  $n++
  $rows.Add((Put @('Formula', $f) $sheet.Cells.Item($n, 1) $f))
 }
 # What spills or needs its own notation, through Formula2.
 $n = 0
 foreach ($f in '=In!A1:A3', '=In!E1:E3', '=In!G1:G3', '=SORT(In!A1:A3)', '=TRANSPOSE(In!E1:E3)', '=In!A1:A3+1', '=TODAY()+{1,2}', '=SEQUENCE(2,1,TODAY())', '=FILTER(In!G1:G3,In!Q1:Q3>0)', '=@In!A1:A3') {
  $n++; $c = $sheet.Cells.Item($n * 5, 4)
  try { $c.Formula2 = $f; $rows.Add((Row @('Formula2', $f) $c)); $rows.Add((Row @('Formula2 below', $f) $sheet.Cells.Item($n * 5 + 1, 4))) }
  catch { $rows.Add("Formula2`t$f`tERROR: $($_.Exception.Message.Split("`n")[0])") }
 }
 $rows | Set-Content "$Out\formulas2.tsv" -Encoding utf8

 $sheet = $wb.Worksheets.Item('Existing')
 $rows = New-Object System.Collections.Generic.List[string]
 $rows.Add("how`tstart`tinput`tNumberFormat`tValue2type`tValue2`tText`tFormula")
 $n = 0
 foreach ($first in '1/3/2020 1:30', '1 PM', '1:30:45', '1:30.5', '25:00', 'Jan 2020', '1/3/2020', '1 10/16', '$1.5', '1,234.5') {
  foreach ($t in '5', '50%', '1/2', '1 1/2', '1 10/16', '1:30', '1:30 PM', '1:30:45', '25:00', '3 Jan 2020', '1/3/2020', '1/3/2020 1:30', 'Jan 2020', '$5', '$1.5', '1,234.5', '1e3', '=TODAY()', '=NOW()', '=TIME(1,2,3)', '=PMT(0.01,12,100)', '=In!A1', '=In!C1', '=In!E1', '=In!G1', '=In!N1', '=In!S1', '=In!T1', '=In!V1', '=IRR({-10,6,6})') {
   $n++; $c = $sheet.Cells.Item($n, 1); $c.Formula = $first
   $rows.Add((Put @('entered', $first, $t) $c $t))
  }
 }
 foreach ($start in 'General', '0.00', '0%', '0.00E+00', '# ?/?', '?/?', '"x"0', '0" d"', 'yyyy', 'yyyy;0', '0;yyyy', '"d"', '0.00;General') {
  foreach ($t in '1/2', '13/2', '-1/2', '+1/2', '(1/2)', '1/2%', '$1/2', ' 1/2 ', '100/200', '1/2000', '1/0', '0/5', '1/3/2020', '1-2', '2020/1', 'Jan 2', '1.5/2', '32000/2', '40000/2') {
   $n++; $c = $sheet.Cells.Item($n, 1)
   try { $c.NumberFormat = $start } catch { $rows.Add("set`t$start`t$t`tFORMAT REFUSED"); continue }
   $rows.Add((Put @('set', $start, $t) $c $t))
  }
 }
 foreach ($t in '€1,234', '1:30:45.5 PM', '2020-01-03 0:90', '2020-01-03 25:00:00.5', '3-Jan 1:30:45.5', '1:30:', '0:90.5', '1:90:30.5', '1:30:90.5', '2020-01-03 1:30.5', '1 1/2 %', '1,234 1/2', '1 1/2e2') {
  $n++; $rows.Add((Put @('literal', 'General', $t) $sheet.Cells.Item($n, 1) $t))
 }
 $rows | Set-Content "$Out\existing2.tsv" -Encoding utf8

 $sheet = $wb.Worksheets.Item('Protected')
 $rows = New-Object System.Collections.Generic.List[string]
 $rows.Add("start`tinput`tNumberFormat`tValue2type`tValue2`tText`tFormula")
 $sheet.Range('A1:A60').Locked = $false
 $sheet.Range('A21:A40').Formula = '50%'
 $sheet.Protect() | Out-Null
 $n = 0
 foreach ($t in '50%', '1/2', '3 Jan 2020', '1:30', '1,234', '1e3', '=TODAY()') {
  $n++
  $rows.Add((Put @('General', $t) $sheet.Cells.Item($n, 1) $t))
  $rows.Add((Put @('0%', $t) $sheet.Cells.Item($n + 20, 1) $t))
 }
 $sheet.Unprotect() | Out-Null
 $rows | Set-Content "$Out\protected.tsv" -Encoding utf8
 $wb.SaveAs("$Out\formats2.xlsx", 51)
 '"done"' | Set-Content $Result
} finally {
 if ($wb) { $wb.Close($false) }
}
