$ErrorActionPreference='Stop'
$out='C:\Work\DnaCalc\codex-runs\ww35'
$app=New-Object -ComObject Excel.Application
[uint32]$xlpid=0
try {
 $sig=Add-Type -MemberDefinition '[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);' -Name W2 -Namespace N2 -PassThru
 [void]$sig::GetWindowThreadProcessId([IntPtr]$app.Hwnd,[ref]$xlpid)
 $app.DisplayAlerts=$false
 $wb=$app.Workbooks.Add(); $ws=$wb.Worksheets.Item(1); $ps=$wb.Worksheets.Add()
 $sets=New-Object System.Collections.Generic.List[object]
 $ci=[Globalization.CultureInfo]::InvariantCulture
 foreach($e in -11,-12,-13,-14,-15,-16,-17,-18,-20,-22,-25,-28,-30,-33,-35,-38,-40,-43,-45,-46,-47,-48){
  $h1=[Math]::Ceiling($e/2.0); $h2=$e-$h1
  $a=[double]::Parse("1e$h1",$ci); $b=[double]::Parse("1e$h2",$ci)
  $sets.Add(@{id="e$e-ab";vals=@($a,$b)}); $sets.Add(@{id="e$e-ba";vals=@($b,$a)})
  $sets.Add(@{id="e$e-ab-30";vals=@($a,$b,1e30)}); $sets.Add(@{id="e$e-ba-30";vals=@($b,$a,1e30)}); $sets.Add(@{id="e$e-30-ab";vals=@(1e30,$a,$b)})
 }
 # literal ones from the input
 $sets.Add(@{id='L1e-5,1e-6';vals=@(1e-5,1e-6)});$sets.Add(@{id='L1e-10x3';vals=@(1e-10,1e-10,1e-10)});$sets.Add(@{id='L1e-10x3-30';vals=@(1e-10,1e-10,1e-10,1e30)})
 $sets.Add(@{id='Lbound-live';vals=@(9.374999999999999e-11,1.0)});$sets.Add(@{id='Lbound-dead';vals=@(1.2000000000000002e-48,1.0)});$sets.Add(@{id='Lbound-dead-30';vals=@(1.2000000000000002e-48,1e30)})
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
 $lines|Set-Content "$out\pvt3-product.tsv" -Encoding utf8
 $wb.Close($false)
} finally { try{$app.Quit()}catch{}; Start-Sleep 2; if($xlpid){ Stop-Process -Id $xlpid -Force -ErrorAction SilentlyContinue } }
