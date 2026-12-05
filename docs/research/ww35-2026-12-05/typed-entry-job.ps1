$ErrorActionPreference='Stop'
$out='C:\Work\DnaCalc\codex-runs\ww35'
$app=New-Object -ComObject Excel.Application
$xlpid=0
try {
 $sig=Add-Type -MemberDefinition '[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);' -Name W -Namespace N -PassThru
 [uint32]$xlpid=0; [void]$sig::GetWindowThreadProcessId([IntPtr]$app.Hwnd,[ref]$xlpid)
 $app.DisplayAlerts=$false; $app.Visible=$false
 $meta=[ordered]@{excel=$app.Version;build=$app.Build;pid=$xlpid;culture=(Get-Culture).Name;cpu=(Get-CimInstance Win32_Processor|Select -First 1 -Expand Name);dec=$app.International(3);thou=$app.International(4);date=$app.International(17);country=$app.International(2);sysSep=$app.UseSystemSeparators;listsep=$app.International(5);curr=$app.International(19)}
 $meta|ConvertTo-Json|Set-Content "$out\typed-entry-meta.json"
 $wb=$app.Workbooks.Add()
 $ws=$wb.Worksheets.Item(1)
 $texts=@('3-Jan','Jan-3','1/3','1-3','1/3/2020','3-1-2020','2020-01-03','1/2','1 1/2','12%','1.5%','12 %','-12%','%12','+abc','-abc','+1','-1','+1.5','-1.5','+','-','+ 1','1:30','1:30:45','13:45','1:30 PM','1:30 pm','1:30:45.5','0:0:0.5','25:00','1:60','12:30:45.5','24:00','$1,234.50','$5','-$5','($5)','5$','1234.5 $','EUR 5','€5','£5','1,234','1,2','1,234.5','(12)','12-','1e3','1E3','1.5E+3','0x10','00123','.5','5.','TRUE','true','#N/A','#DIV/0!',"'abc","'12",' 12 ','12 ','Jan 3','January 3, 2020','3 Jan 2020','Jan-20','Jan 2020','3/Jan','12/31/9999','1/1/1900','2/29/1900','1/0/1900','12:00 AM','1:30:45 PM','5 1/2','1/3/20','1.2.3','1,2,3','1 2','12:','1:','1:2:3:4','10%%','1e','e5','Infinity','NaN','1d3','1D3','1_000','١٢٣','12.34.56')
 $rows=New-Object System.Collections.Generic.List[string]
 $rows.Add("route`tinput`tNumberFormat`tValue2type`tValue2`tText`tHasFormula`tFormula")
 function Rec($route,$t,$cell){
  $nf=$cell.NumberFormat; $v=$cell.Value2; $ty= if($v -eq $null){'null'}else{$v.GetType().Name}
  if($v -is [int]){ $vs="err:$v" } else { $vs="$v" }
  $tx=$cell.Text; $hf=$cell.HasFormula; $f=$cell.Formula
  $rows.Add(($route,$t,$nf,$ty,$vs,$tx,$hf,$f -join "`t").Replace("`r",'\r').Replace("`n",'\n'))
 }
 foreach($route in 'Value','Formula','FormulaLocal','Value2'){
  foreach($t in $texts){
   $c=$ws.Range('A1'); $c.Clear(); $c.NumberFormat='General'
   try{ switch($route){'Value'{$c.Value=$t}'Formula'{$c.Formula=$t}'FormulaLocal'{$c.FormulaLocal=$t}'Value2'{$c.Value2=$t}} ; Rec $route $t $c }
   catch{ $rows.Add("$route`t$t`t`t`t`t`t`tERROR:$($_.Exception.Message.Split("`n")[0])") }
  }
 }
 $rows|Set-Content "$out\typed-entry.tsv" -Encoding utf8
 # legacy vs dynamic formulas
 $wb.Worksheets.Add([Type]::Missing,$wb.Worksheets.Item($wb.Worksheets.Count))|Out-Null
 $wb.Worksheets.Add([Type]::Missing,$wb.Worksheets.Item($wb.Worksheets.Count))|Out-Null
 $s1=$wb.Worksheets.Item(1);$s2=$wb.Worksheets.Item(2);$s3=$wb.Worksheets.Item(3)
 $s1.Cells.Clear()
 foreach($s in $s1,$s2,$s3){ for($i=1;$i -le 6;$i++){ $s.Cells.Item($i,1).Value2=[double]($i*$s.Index); $s.Cells.Item($i,2).Value2=[double]$i } }
 $forms=@('=SUM(OFFSET(A1,{0;1;2},0,2))','=SUBTOTAL(9,OFFSET(A1,{0;1;2},0,2))','=N(OFFSET(A1,{0;1},0))','=SUMIF(OFFSET(A1,{0;1;2},0,2),">1")','=COUNTIF(OFFSET(A1,{0;1;2},0,2),">1")','=SUMIF(OFFSET(A1,{0;1},0,2),">1",B1:B6)','=SUM(INDIRECT({"A1";"A2"}))','=SUM(INDIRECT("A1:A"&{2;3}))','=SUMPRODUCT(SUM(OFFSET(A1,{0;1;2},0,2)))','=SUMPRODUCT(N(OFFSET(A1,{0;1},0)))',
 '=IF(FALSE,SUM(Sheet1:Sheet3!A1),1)','=IF(TRUE,1,SUM(Sheet1:Sheet3!A1))','=COUNTIF(Sheet1:Sheet3!A1,"zzz")','=SUMIF(Sheet1:Sheet3!A1:A3,"zzz")','=SUMPRODUCT(SUM(Sheet1:Sheet3!A1:A3))','=SUMPRODUCT(SUM(A1:A3),{1;2})','=SUMPRODUCT(SUM({1,2;3,4}))','=SUMPRODUCT(SUM(Sheet1:Sheet3!A1))','=SUM(Sheet1:Sheet3!A1:A2)','=SUMPRODUCT(MAX(Sheet1:Sheet3!A1:A2),{1;2})')
 $r2=New-Object System.Collections.Generic.List[string]
 $r2.Add("formula`tFormula_after_Formula`tValue2_Formula`tText_Formula`tFormula2_after_Formula`tFormula_after_Formula2`tFormula2_after_Formula2`tValue2_Formula2`tHasArray_Formula2")
 $d=$wb.Worksheets.Item(2); $d2=$wb.Worksheets.Item(3)
 foreach($f in $forms){
  $row=@($f)
  try{ $c=$s1.Range('D1:D3'); $c.Clear(); $c=$s1.Range('D1'); $c.Formula=$f; $app.Calculate(); $row+=@($c.Formula,"$($c.Value2)",$c.Text,$c.Formula2) }catch{ $row+=@("ERR:$($_.Exception.Message.Split("`n")[0])",'','','') }
  try{ $c=$s1.Range('F1:F3'); $c.Clear(); $c=$s1.Range('F1'); $c.Formula2=$f; $app.Calculate(); $row+=@($c.Formula,$c.Formula2,"$($c.Value2)",$c.HasSpill) }catch{ $row+=@("ERR:$($_.Exception.Message.Split("`n")[0])",'','','') }
  $r2.Add(($row -join "`t"))
 }
 $r2|Set-Content "$out\legacy-array.tsv" -Encoding utf8
 $wb.Close($false)
} finally { try{$app.Quit()}catch{}; Start-Sleep 2; if($xlpid){ Stop-Process -Id $xlpid -Force -ErrorAction SilentlyContinue } }

