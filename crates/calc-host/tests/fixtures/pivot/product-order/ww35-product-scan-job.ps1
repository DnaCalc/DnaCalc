$ErrorActionPreference='Stop'
$out='C:\Work\DnaCalc\codex-runs\ww35'
$app=New-Object -ComObject Excel.Application
[uint32]$xlpid=0
try {
 $sig=Add-Type -MemberDefinition '[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);' -Name W3 -Namespace N3 -PassThru
 [void]$sig::GetWindowThreadProcessId([IntPtr]$app.Hwnd,[ref]$xlpid)
 $app.DisplayAlerts=$false
 $wb=$app.Workbooks.Add(); $ws=$wb.Worksheets.Item(1); $ps=$wb.Worksheets.Add()
 $sets=New-Object System.Collections.Generic.List[object]
 $ci=[Globalization.CultureInfo]::InvariantCulture
 $grid=@(); for($x=-13.0;$x -ge -16.0;$x-=0.1){$grid+=[Math]::Round($x,1)}; for($x=-27.0;$x -ge -31.0;$x-=0.1){$grid+=[Math]::Round($x,1)}
 foreach($e in $grid){
  $a=[Math]::Pow(10,$e/2+0.5); $b=[Math]::Pow(10,$e/2-0.5); $m=[Math]::Pow(10,$e/2)
  $t=('{0:0.0}' -f $e).Replace(',','.')
  $sets.Add(@{id="x$t-mm";vals=@($m,$m)}); $sets.Add(@{id="x$t-ab";vals=@($a,$b)}); $sets.Add(@{id="x$t-ba";vals=@($b,$a)})
  $sets.Add(@{id="x$t-mm-1";vals=@($m,$m,1.0)}); $sets.Add(@{id="x$t-mm-30";vals=@($m,$m,1e30)}); $sets.Add(@{id="x$t-ab-30";vals=@($a,$b,1e30)}); $sets.Add(@{id="x$t-ba-30";vals=@($b,$a,1e30)})
 }
 $ws.Cells.Item(1,1).Value2='set';$ws.Cells.Item(1,2).Value2='v'
 $r=2; foreach($s in $sets){ foreach($v in $s.vals){ $ws.Cells.Item($r,1).Value2=[string]$s.id; $ws.Cells.Item($r,2).Value2=[double]$v; $r++ } }
 $last=$r-1
 $pc=$wb.PivotCaches().Create(1,"'$($ws.Name)'!R1C1:R${last}C2")
 $pt=$pc.CreatePivotTable("'$($ps.Name)'!R3C1",'pt')
 $pt.PivotFields('set').Orientation=1
 $df=$pt.AddDataField($pt.PivotFields('v'),'P',-4149)
 $pt.RefreshTable()|Out-Null; $app.Calculate()
 $lines=New-Object System.Collections.Generic.List[string]
 $lines.Add("id`torder_values`tproduct_bits`tproduct_value")
 $rng=$pt.TableRange1
 foreach($row in 1..$rng.Rows.Count){ $k=$rng.Cells.Item($row,1).Value2; $v=$rng.Cells.Item($row,2).Value2
  if($v -is [double]){ $bits='{0:x16}' -f [BitConverter]::DoubleToInt64Bits($v); $vs=$v.ToString('R',$ci)} else {$bits='';$vs="$v"}
  $ord=($sets|?{$_.id -eq $k}|%{ ($_.vals|%{$_.ToString('R',$ci)}) -join ' ' })
  $lines.Add("$k`t$ord`t$bits`t$vs") }
 $lines|Set-Content "$out\pvt3-product-scan.tsv" -Encoding utf8
 $wb.Close($false)
} finally { try{$app.Quit()}catch{}; Start-Sleep 2; if($xlpid){ Stop-Process -Id $xlpid -Force -ErrorAction SilentlyContinue } }

