$ErrorActionPreference='Continue'
$d='C:\Work\DnaCalc\codex-runs\ww36\xlc9'
$a=New-Object -ComObject Excel.Application; $a.DisplayAlerts=$false; $a.Visible=$false
function Raw($v){ if($v -eq $null){'EMPTY'} elseif($v -is [DBNull]){'NULL'} elseif($v -is [double]){ 'R8:{0:x16}' -f [BitConverter]::DoubleToInt64Bits($v) } elseif($v -is [int]){ 'ERR:0x{0:X8}' -f $v } elseif($v -is [string]){ "S:[$v]" } elseif($v -is [bool]){ "B:$v" } else { $v.GetType().Name+":$v" } }
function Snap($ws){
 $o=@()
 foreach($c in 'A1:E6'){ foreach($cell in $ws.Range($c).Cells){ $o+=($cell.Address($false,$false)+'='+(Raw $cell.Value2)+'~'+$cell.Formula+'~'+$cell.NumberFormat) } }
 foreach($c in 'G1','G2','G3','I1','I2','I3','J1'){ $cell=$ws.Range($c); $o+=($c+'='+(Raw $cell.Value2)+'~'+$cell.Formula2+'~'+$cell.HasArray) }
 $o -join ';'
}
$out="$d\xlc9-observations.jsonl"; Remove-Item $out -ErrorAction SilentlyContinue
$build=$a.Version+' '+$a.Build+' '+(Get-CimInstance Win32_Processor|select -First 1 -Expand Name).Trim()
$wb0=$a.Workbooks.Add()
[void]$a.RegisterXLL("$d\ww36-xlset.xll")
function Seed($ws){
 $ws.Parent.Parent.CutCopyMode=$false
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
 $lines=@($(if($fn -is [string] -and $fn -like "o*"){ $fn.Substring(1) } else { "function $fn" }))+$ops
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
 @('INSERT omitted, nothing pending','o55',@()),
 @('INSERT omitted, copy pending A1:B1','o55',@(),{param($w) $w.Range('A1:B1').Copy()|Out-Null }),
 @('INSERT omitted, cut pending A1:B1','o55',@(),{param($w) $w.Range('A1:B1').Cut()|Out-Null }),
 @('INSERT shift 1 over copy pending','o55',@("number`t1"),{param($w) $w.Range('A1:B1').Copy()|Out-Null }),
 @('SELECT same-sheet R2C2','o109',@("text`tR2C2")),
 @('SELECT other-sheet Sheet2!R1C1','o109',@("text`tSheet2!R1C1"),{param($w) $n=$w.Parent.Worksheets.Add([Type]::Missing,$w); $n.Name='Sheet2'; $w.Activate() }),
 @('SELECT workbook-qualified','o109',@("text`t[Book1]Sheet1!R2C2")),
 @('SELECT 3-D text Sheet1:Sheet2!R1C1','o109',@("text`tSheet1:Sheet2!R1C1"),{param($w) $n=$w.Parent.Worksheets.Add([Type]::Missing,$w); $n.Name='Sheet2'; $w.Activate() }),
 @('WORKBOOK.INSERT 1','o354',@("number`t1")),
 @('WORKBOOK.INSERT omitted','o354',@()),
 @('CALCULATE.DOCUMENT','o167',@()),
 @('FORMULA intl','o96 intl',@("text`t=RC[-1]+1","text`tR1C6")),
 @('FORMULA prompt','o96 prompt',@("text`t=RC[-1]+1","text`tR1C6")),
 @('FORMULA intl+prompt','o96 intl+prompt',@("text`t=RC[-1]+1","text`tR1C6")),
 @('SELECT intl','o109 intl',@("text`tR3C3")),
 @('CLEAR intl','o52 intl',@("number`t1"),{param($w) $w.Range('B2').Select()|Out-Null }),
 @('ECHO prompt','o141 prompt',@("bool`ttrue")),
 @('DEFINE.NAME intl','o61 intl',@("text`tN9","text`t=R1C1")),
 @('RUN missing name','o17',@("text`tNoSuchMacro"))
)
$sheets=@{}
foreach($mode in 'auto','manual'){
 foreach($c in $cases){
  $wb=$a.Workbooks.Add(); $ws=$wb.Worksheets.Item(1)
  Case $c[0] $ws $c[1] $c[2] $mode $c[3]
  $wb.Close($false)
 }
}
$wb0.Close($false); $a.Quit()
'done'
