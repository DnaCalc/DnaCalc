$ErrorActionPreference='Continue'
$d='C:\Work\DnaCalc\codex-runs\ww36\cs5'
function D([string]$h){ [BitConverter]::Int64BitsToDouble([Convert]::ToInt64($h,16)) }
function Bits([double]$x){ '{0:x16}' -f [BitConverter]::DoubleToInt64Bits($x) }
function Raw($v){ if($v -is [double]){ 'R8:'+(Bits $v) } elseif($v -is [int]){ 'ERR:0x{0:X8}' -f $v } else { "$v" } }
$a=New-Object -ComObject Excel.Application; $a.DisplayAlerts=$false; $a.Visible=$false
$cpu=(Get-CimInstance Win32_Processor|select -First 1 -Expand Name).Trim()
$o=@("meta`t$($a.Version) $($a.Build)`t$cpu`t$((Get-Date).ToUniversalTime().ToString('o'))")
$wf=$a.WorksheetFunction
$cases=@(@('3fe32c09f9d77836','000a02412eb8c3c4','08bfdc83fbaccb2a','alpha'),@('3fe901f92a46d06a','0989e131c53bcb94','000735e047b4956b','beta'))
foreach($c in $cases){
 foreach($sub in 'orig','+0','0010000000000000'){
  $p=D $c[0]; $al=D $c[1]; $be=D $c[2]
  if($sub -ne 'orig'){ $rep= if($sub -eq '+0'){0.0}else{D $sub}; if($c[3] -eq 'alpha'){$al=$rep}else{$be=$rep} }
  foreach($fn in 'Gamma_Inv','GammaInv'){
   $t=Get-Date
   try{ $r=$wf.$fn($p,$al,$be); $res=Raw $r }catch{ $res='EXC '+('{0:X8}' -f $_.Exception.HResult)+' '+($_.Exception.Message -replace '\s+',' ') }
   $o+="$fn`tp=$(Bits $p) alpha=$(Bits $al) beta=$(Bits $be)`tchanged=$($c[3]) sub=$sub`t$res`t$([int]((Get-Date)-$t).TotalMilliseconds)ms"
  }
 }
}
# sheet transport for the same rows
$wb=$a.Workbooks.Add(); $ws=$wb.Worksheets.Item(1)
$ws.Range('A1').Value2=(D '3fe32c09f9d77836'); $ws.Range('B1').Value2=(D '000a02412eb8c3c4'); $ws.Range('C1').Value2=(D '08bfdc83fbaccb2a')
$o+="sheet readback`tA1..C1 bits "+(Bits $ws.Range('A1').Value2)+' '+(Bits $ws.Range('B1').Value2)+' '+(Bits $ws.Range('C1').Value2)
$ws.Range('D1').Formula='=GAMMA.INV(A1,B1,C1)'; $a.Calculate(); $o+="sheet GAMMA.INV`t"+(Raw $ws.Range('D1').Value2)
$o | Set-Content "$d\cs5.tsv"
$wb.Close($false); $a.Quit()
