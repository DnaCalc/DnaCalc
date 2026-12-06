$d='C:\Work\DnaCalc\codex-runs\ww36\cs5'
function D([string]$h){ [BitConverter]::Int64BitsToDouble([Convert]::ToInt64($h,16)) }
function Raw($v){ if($v -is [double]){ 'R8:{0:x16}' -f [BitConverter]::DoubleToInt64Bits($v) } elseif($v -is [int]){ 'ERR:0x{0:X8}' -f $v } else { "$v" } }
$a=New-Object -ComObject Excel.Application; $a.DisplayAlerts=$false; $a.Visible=$false
$o=@("meta`t$($a.Version) $($a.Build)`t$((Get-Date).ToUniversalTime().ToString('o'))")
$wb=$a.Workbooks.Add(); $ws=$wb.Worksheets.Item(1)
$ws.Range('A1').Value2=(D '3fb999999999999a'); $ws.Range('B1').Value2=(D '7fdd65f0937da3fa'); $ws.Range('C1').Value2=1.0
foreach($f in 'GAMMA.DIST','GAMMADIST'){
 $t=Get-Date
 $ws.Range('D1').Formula="=$f(A1,B1,C1,TRUE)"; $a.Calculate()
 $o+="$f`t"+(Raw $ws.Range('D1').Value2)+"`t$([int]((Get-Date)-$t).TotalMilliseconds)ms"
 $o | Set-Content "$d\cs6.tsv"
}
$wb.Close($false); $a.Quit()
