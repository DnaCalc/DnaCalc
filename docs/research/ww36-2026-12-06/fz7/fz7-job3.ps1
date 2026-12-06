function B($d){ if($d -is [double]){ '{0:x16}' -f [BitConverter]::DoubleToInt64Bits($d) } else { "ERR:$d" } }
function D($h){ [BitConverter]::Int64BitsToDouble([Convert]::ToInt64($h,16)) }
$a=New-Object -ComObject Excel.Application; $a.DisplayAlerts=$false; $a.Visible=$false
$o=@("meta`t$($a.Version) $($a.Build)")
$wb=$a.Workbooks.Add(); $ws=$wb.Worksheets.Item(1)
$rate=D '3fec2f8d87d65c3c'
$rows=@(@(59,'40b95630dc3d074b',2,'4165592cb9c077d8'),@(59,'41295630dc3d074b',2,'41d5592cb9c077d8'),@(59,'41295630dc3d074b',1,'41d5592cb9c077d8'),@(424,'41295630dc3d074b',2,'41d556648dd2e9be'))
$i=1
foreach($r in $rows){ foreach($basis in 0,1,2,3,4){
 $ws.Cells.Item($i,1).Value2=[double]$r[0]; $ws.Cells.Item($i,2).Value2=60.0; $ws.Cells.Item($i,3).Value2=715620.0; $ws.Cells.Item($i,4).Value2=$rate; $ws.Cells.Item($i,5).Value2=(D $r[1]); $ws.Cells.Item($i,6).Value2=[double]$r[2]
 $ws.Cells.Item($i,7).Value2=[double]$basis
 $ws.Cells.Item($i,8).Formula="=ACCRINT(A$i,B$i,C$i,D$i,E$i,F$i,G$i,TRUE)"; $i++ } }
$a.Calculate(); $i=1
foreach($r in $rows){ foreach($basis in 0,1,2,3,4){ $o+="accrint`tissue=$($r[0])`tpar=$($r[1])`tfreq=$($r[2])`tbasis=$basis`texcel=$(B $ws.Cells.Item($i,8).Value2)`ttest=$($r[3])"; $i++ } }
$o | Set-Content 'C:\Work\DnaCalc\codex-runs\ww36\fz7-accrint.tsv'; $wb.Close($false); $a.Quit()
