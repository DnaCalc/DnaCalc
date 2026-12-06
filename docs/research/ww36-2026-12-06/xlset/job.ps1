$ErrorActionPreference='Continue'
$d='C:\Work\DnaCalc\codex-runs\ww36\xlset'
$a=New-Object -ComObject Excel.Application; $a.DisplayAlerts=$false; $a.Visible=$false
function Raw($v){ if($v -eq $null){'EMPTY'} elseif($v -is [DBNull]){'NULL'} elseif($v -is [double]){ 'R8:{0:x16}' -f [BitConverter]::DoubleToInt64Bits($v) } elseif($v -is [int]){ 'ERR:0x{0:X8}' -f $v } elseif($v -is [string]){ "S:[$v]" } elseif($v -is [bool]){ "B:$v" } else { $v.GetType().Name+":$v" } }
function Snap($ws){
 $o=@()
 foreach($c in 'A1:E6'){ foreach($cell in $ws.Range($c).Cells){ $o+=($cell.Address($false,$false)+'='+(Raw $cell.Value2)+'~'+$cell.Formula+'~'+$cell.NumberFormat) } }
 foreach($c in 'G1','G2','G3','I1','I2','I3','J1'){ $cell=$ws.Range($c); $o+=($c+'='+(Raw $cell.Value2)+'~'+$cell.Formula2+'~'+$cell.HasArray) }
 $o -join ';'
}
$out="$d\xlset-observations.jsonl"; Remove-Item $out -ErrorAction SilentlyContinue
$build=$a.Version+' '+$a.Build+' '+(Get-CimInstance Win32_Processor|select -First 1 -Expand Name).Trim()
$wb0=$a.Workbooks.Add()
[void]$a.RegisterXLL("$d\ww36-xlset.xll")
function Seed($ws){
 $ws.Cells.Clear(); $ws.Unprotect()|Out-Null
 $n=1; for($r=1;$r -le 5;$r++){ for($c=1;$c -le 4;$c++){ $ws.Cells.Item($r,$c).Value2=[double]($r*10+$c) } }
 $ws.Range('B2').NumberFormat='0.00'; $ws.Range('C3').NumberFormat='0%'; $ws.Range('A1').NumberFormat='@'
 $ws.Range('E1').Formula='=SUM(A1:D5)'; $ws.Range('E2').Formula='=B2*2'
 $ws.Range('G1:G3').FormulaArray='=ROW(A1:A3)'
 $ws.Range('I1').Formula2='=SEQUENCE(3)'
 $ws.Range('A6').Select()
}
function Case($name,$ws,$fn,$ops,$mode,$prep){
 $a.Calculation= if($mode -eq 'auto'){-4105}else{-4135}
 Seed $ws; $a.Calculate()
 if($prep){ & $prep $ws }
 $ws.Activate()
 $lines=@("function $fn")+$ops
 [IO.File]::WriteAllLines("$d\command-probe-request.txt",[string[]]$lines)
 Remove-Item "$d\command-probe-result.txt" -ErrorAction SilentlyContinue
 $before=Snap $ws
 $row=[ordered]@{case=$name;mode=$mode;fn=$fn;ops=$ops;build=$build;before=$before}
 try{ $row.runReturn=Raw ($a.Run('MyCommandProbe')) }catch{ $row.exception=($_.Exception.Message -replace '\s+',' ') }
 if(Test-Path "$d\command-probe-result.txt"){ $row.excel12=(Get-Content -Raw "$d\command-probe-result.txt") } else { $row.noResult=$true }
 $row.afterNoCalc=Snap $ws
 try{ $row.undoAvailable=$a.CommandBars.Item('Worksheet Menu Bar').Controls.Item('Edit').Controls.Count }catch{}
 $a.Calculate(); $row.afterCalc=Snap $ws
 Add-Content $out ($row|ConvertTo-Json -Compress -Depth 5) -Encoding utf8NoBOM
}
function S($r1,$r2,$c1,$c2){ "sref`t$r1,$r2,$c1,$c2" }
function BitsN($x){ '{0:x16}' -f [BitConverter]::DoubleToInt64Bits([double]$x) }
$cases=@(
 @('one-cell number',16387,@((S 1 1 1 1),"bits`t$(BitsN 3.75)")),
 @('rect number',16387,@((S 1 2 1 2),"bits`t$(BitsN 7.5)")),
 @('omitted value',16387,@((S 1 1 1 1))),
 @('explicit missing value',16387,@((S 1 1 1 1),"miss`t")),
 @('text formula-like',16387,@((S 1 1 1 1),"text`t=1+1")),
 @('text plain',16387,@((S 1 1 1 1),"text`thello")),
 @('bool',16387,@((S 1 1 1 1),"bool`ttrue")),
 @('error #N/A',16387,@((S 1 1 1 1),"err`t42")),
 @('row vector into 1x3',16387,@((S 5 5 0 2),"multi`t1x3|n:$(BitsN 1.5)|t:x|b:true")),
 @('col vector into 3x1',16387,@((S 4 6 0 0),"multi`t3x1|n:$(BitsN 1.5)|t:x|b:true")),
 @('2x2 into 3x3',16387,@((S 3 5 0 2),"multi`t2x2|n:$(BitsN 1)|n:$(BitsN 2)|n:$(BitsN 3)|n:$(BitsN 4)")),
 @('3x3 into 1x2 oversized',16387,@((S 0 0 0 1),"multi`t3x3|n:$(BitsN 1)|n:$(BitsN 2)|n:$(BitsN 3)|n:$(BitsN 4)|n:$(BitsN 5)|n:$(BitsN 6)|n:$(BitsN 7)|n:$(BitsN 8)|n:$(BitsN 9)")),
 @('2x2 with nil element into 2x2',16387,@((S 0 1 0 1),"multi`t2x2|n:$(BitsN 1)|nil|nil|n:$(BitsN 4)")),
 @('disjoint mref scalar',16387,@("mref`tR1C1;R3C3","bits`t$(BitsN 9.25)")),
 @('target intersects CSE G2',16387,@((S 1 1 6 6),"bits`t$(BitsN 5)")),
 @('target intersects spill I2',16387,@((S 1 1 8 8),"bits`t$(BitsN 5)")),
 @('target dependent cell E2 (formula)',16387,@((S 1 1 4 4),"bits`t$(BitsN 5)")),
 @('target text-format A1 number',16387,@((S 0 0 0 0),"bits`t$(BitsN 5)"))
)
$sheets=@{}
foreach($mode in 'auto','manual'){
 foreach($c in $cases){
  $wb=$a.Workbooks.Add(); $ws=$wb.Worksheets.Item(1)
  Case $c[0] $ws $c[1] $c[2] $mode $null
  $wb.Close($false)
 }
 # protected sheet
 $wb=$a.Workbooks.Add(); $ws=$wb.Worksheets.Item(1)
 Case 'protected cell' $ws 16387 @((S 1 1 1 1),"bits`t$(BitsN 3.75)") $mode { param($w) $w.Protect()|Out-Null }
 $wb.Close($false)
}
$wb0.Close($false); $a.Quit()
'done'
