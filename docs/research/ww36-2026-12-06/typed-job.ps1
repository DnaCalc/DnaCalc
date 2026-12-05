$ErrorActionPreference='Continue'
$w='C:\Work\DnaCalc\codex-runs\ww36'
$sig=Add-Type -MemberDefinition '[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);' -Name W -Namespace N -PassThru
$a=New-Object -ComObject Excel.Application; $a.DisplayAlerts=$false; $a.Visible=$false
[uint32]$xp=0; [void]$sig::GetWindowThreadProcessId([IntPtr]$a.Hwnd,[ref]$xp)
$rows=New-Object System.Collections.Generic.List[string]
$rows.Add("layout`tcell`twritten`tHasFormula`tValue2type`tValue2(summary)`tsame")
try{
 $rows.Add("meta`tExcel`t$($a.Version) $($a.Build)")
 $na=[Runtime.InteropServices.ErrorWrapper]::new([int](2042 -bor 0x800A0000 -band 0xFFFFFFFF))
 $long='x'*32767
 $items=[ordered]@{
  'A1'=@('number',[BitConverter]::Int64BitsToDouble(0x400921fb54442d18))
  'B1'=@('number',[BitConverter]::Int64BitsToDouble(0x8000000000000000))
  'C1'=@('error',$na)
  'D1'=@('bool',$true)
  'E1'=@('bool',$false)
  'A2'=@('blank',$null)
  'B2'=@('text','=1+1')
  'C2'=@('text','+1')
  'D2'=@('text','-1')
  'E2'=@('text','@SUM(1)')
  'A3'=@('text','"quoted" text')
  'B3'=@('text',"line1`nline2`r`nline3")
  'C3'=@('text',$long)
  'D3'=@('text',' =1+1')
  'E3'=@('text',"'leading apostrophe")
 }
 function Check($ws,$layout,$addr,$want,$kind){
  $c=$ws.Range($addr); $v=$c.Value2; $hf=$c.HasFormula
  if($kind -eq 'error'){ $same = ($v -is [int]) -and ($v -eq 2042) } elseif($kind -eq 'blank'){ $same = ($v -eq $null) } elseif($kind -eq 'number'){ $same = ($v -is [double]) -and ([BitConverter]::DoubleToInt64Bits($v) -eq [BitConverter]::DoubleToInt64Bits([double]$want)) } else { $same = ($v -ceq $want) -and ($v.GetType() -eq $want.GetType()) }
  $ty= if($v -eq $null){'null'}else{$v.GetType().Name}
  $sum= if($v -is [string]){ if($v.Length -gt 40){"len=$($v.Length)"}else{ ($v -replace "`r",'\r' -replace "`n",'\n') } } elseif($v -is [double]){ '{0:x16}' -f [BitConverter]::DoubleToInt64Bits($v) } else { "$v" }
  $rows.Add("$layout`t$addr`t$kind`t$hf`t$ty`t$sum`t$same")
 }
 # dense layout: rectangle A1:E3 as one Value2 block, text cells formatted "@" first (worker route)
 $wb=$a.Workbooks.Add(-4167); $ws=$wb.Worksheets.Item(1)
 $blk=New-Object 'object[,]' 3,5
 $ws.Range('B2:E2,A3:E3').NumberFormat='@'   # texts: B2..E2 and A3..E3 (D3 etc.); worker formats only text cells
 $ws.Range('A1:E1').NumberFormat='General'
 $map=@{A=0;B=1;C=2;D=3;E=4}
 foreach($k in $items.Keys){ $col=$map[[string]$k[0]]; $row=[int]$k.Substring(1)-1; $blk[$row,$col]=$items[$k][1] }
 $ws.Range('A1:E3').Value2=$blk
 foreach($k in $items.Keys){ Check $ws 'dense' $k $items[$k][1] $items[$k][0] }
 $ws.Range('G1').Formula2='=1+1'; $rows.Add("dense`tG1`tformula positive control`t$($ws.Range('G1').HasFormula)`t$($ws.Range('G1').Value2.GetType().Name)`t$($ws.Range('G1').Value2)`t")
 # sparse far-corner: single-cell writes (worker route for rectangles > 1,000,000 cells)
 $ws2=$wb.Worksheets.Add([Type]::Missing,$ws)
 foreach($k in $items.Keys){ $t=$ws2.Range($k); if($items[$k][0] -eq 'text'){$t.NumberFormat='@'}; $t.Value2=$items[$k][1] }
 $far=$ws2.Range('XFD1048576'); $far.NumberFormat='@'; $far.Value2='=far+corner'
 foreach($k in $items.Keys){ Check $ws2 'sparse' $k $items[$k][1] $items[$k][0] }
 Check $ws2 'sparse' 'XFD1048576' '=far+corner' 'text'
 $farE=$ws2.Range('XFC1048575'); $farE.Value2=$na; Check $ws2 'sparse' 'XFC1048575' 2042 'error'
 $wb.Close($false)
}catch{ $rows.Add("ERROR`t$($_.Exception.Message)`t$($_.ScriptStackTrace)") }
finally{ $rows|Set-Content "$w\typed-writer.tsv" -Encoding utf8; try{$a.Quit()}catch{}; Start-Sleep 3; $pr=Get-Process -Id $xp -ea 0; if($pr){Stop-Process -Id $xp} }
