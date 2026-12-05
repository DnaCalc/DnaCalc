$ErrorActionPreference='Continue'
$w='C:\Work\DnaCalc\codex-runs\ww36'
$sig=Add-Type -MemberDefinition '[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);' -Name W -Namespace N -PassThru
$a=New-Object -ComObject Excel.Application; $a.DisplayAlerts=$false; $a.Visible=$false
[uint32]$xp=0; [void]$sig::GetWindowThreadProcessId([IntPtr]$a.Hwnd,[ref]$xp)
$rows=New-Object System.Collections.Generic.List[string]
function Raw($v){ if($v -eq $null){'VT_EMPTY(null)'} elseif($v -is [DBNull]){'VT_NULL'} elseif($v -is [double]){ 'R8:{0:x16}' -f [BitConverter]::DoubleToInt64Bits($v) } elseif($v -is [int]){ 'ERR/I4:0x{0:X8}' -f $v } elseif($v -is [string]){ "BSTR:[$v]" } elseif($v -is [bool]){ "BOOL:$v" } elseif($v -is [object[,]]){ '2D['+$v.GetLength(0)+'x'+$v.GetLength(1)+']:'+(($v|%{Raw $_}) -join ',') } else { $v.GetType().Name+":$v" } }
function Rec($sc,$mode,$what,$rng){
 $o=@()
 foreach($p in 'FormulaArray','Formula','Formula2','HasArray','Value2'){ try{ $o+="$p="+(Raw $rng.$p) }catch{ $o+="$p=ERR "+($_.Exception.Message -replace '\s+',' ') } }
 try{ $o+="CurrentArray="+$rng.CurrentArray.Address($false,$false) }catch{ $o+="CurrentArray=ERR "+($_.Exception.Message -replace '\s+',' ') }
 try{ $o+="HasSpill="+(Raw $rng.HasSpill) }catch{}
 $rows.Add("$sc`t$mode`t$what`t$($rng.Address($false,$false))`t"+($o -join ' | '))
}
try{
 $rows.Add("scenario`tmode`tstage`trange`tresult")
 $rows.Add("meta`t`t`t`t$($a.Version) $($a.Build) $((Get-CimInstance Win32_Processor|select -First 1 -Expand Name).Trim()) $((Get-Culture).Name)")
 foreach($mode in 'auto','manual'){
  $wb=$a.Workbooks.Add(); $ws=$wb.Worksheets.Item(1)
  $a.Calculation= if($mode -eq 'auto'){-4105}else{-4135}
  $k=1; foreach($v in 1,4,9,16){ $ws.Cells.Item($k,1).Value2=[double]$v; $k++ }
  $ws.Range('B2:B5').FormulaArray='=SQRT(A1:A4)'
  foreach($stage in 'before-calc','after-calc'){
   if($stage -eq 'after-calc'){ $a.Calculate() }
   Rec 'P09-CSE' $mode "$stage full" $ws.Range('B2:B5')
   Rec 'P09-CSE' $mode "$stage member B3" $ws.Range('B3')
   Rec 'P09-CSE' $mode "$stage member B2" $ws.Range('B2')
   Rec 'P09-CSE' $mode "$stage partial B2:B3" $ws.Range('B2:B3')
   Rec 'P09-CSE' $mode "$stage no-array C1" $ws.Range('C1')
  }
  # implicit intersection SQRT written legacy
  $ws.Range('D2').Formula='=SQRT(A1:A4)'; $a.Calculate(); Rec 'P09-legacy' $mode 'D2 Formula =SQRT(A1:A4)' $ws.Range('D2')
  $ws.Range('D3').Formula2='=SQRT(A1:A4)'; $a.Calculate(); Rec 'P09-dyn' $mode 'D3 Formula2 =SQRT(A1:A4)' $ws.Range('D3')
  $wb.Close($false)
 }

 # E7 obstruction
 $wb=$a.Workbooks.Add(); $a.Calculation=-4105; $ws=$wb.Worksheets.Item(1); $k=1; foreach($v in 1,4,9){ $ws.Cells.Item($k,1).Value2=[double]$v; $k++ }
 $ws.Range('I3').Value2='blocker'; $ws.Range('I2').Formula2='=A1:A3'; $a.Calculate()
 Rec 'E7-blocked' 'auto' 'I2 =A1:A3 over occupied I3' $ws.Range('I2'); Rec 'E7-blocked' 'auto' 'I3' $ws.Range('I3')
 $ws.Range('K2').Formula2='=A1:A3'; $a.Calculate(); Rec 'E7-control' 'auto' 'K2 unblocked' $ws.Range('K2'); Rec 'E7-control' 'auto' 'K3' $ws.Range('K3')
 $wb.Close($false)
 # Formula2 readback after legacy entry
 $wb=$a.Workbooks.Add(); $ws=$wb.Worksheets.Item(1); $ws.Name='Sheet1'; $k=1; foreach($v in 1,4,9,16){ $ws.Cells.Item($k,1).Value2=[double]$v; $k++ }
 [void]$wb.Names.Add('SampleRange','=Sheet1!$A$1:$A$4')
 $forms=@('=A1:A1','=Sheet1!A1:A4','=SampleRange','=SUM(A1:A3)+A1','=SQRT(ABS(A1:A4))','=INDEX(A1:A4,0)','=A1:A4','=ABS(A1)+SUM(A1:A4)','=IF(A1:A4>1,1,0)','=SUM(INDEX(A1:A4,0))','=B1#','=@A1:A4','=Sheet1!A1','=TRANSPOSE(A1:A4)','=MAX(SQRT(A1:A4))','=SampleRange*2','=ROW(A1:A4)')
 $r=1; $ws.Range('C1:C20').Clear()
 foreach($f in $forms){
  $c=$ws.Range("F$r")
  try{ $c.Formula=$f; $a.Calculate(); $ft=$null; $t=$ws.Range("H$r"); $t.Formula2="=FORMULATEXT(F$r)"; $a.Calculate()
   $rows.Add("legacy-entry`tauto`t$f`tF$r`tFormula=[$($c.Formula)] | Formula2=[$($c.Formula2)] | Formula2Local=[$($c.Formula2Local)] | FORMULATEXT=[$($t.Value2)] | HasSpill=$($c.HasSpill) | V2=$(Raw $c.Value2)") }
  catch{ $rows.Add("legacy-entry`tauto`t$f`tF$r`tERR "+($_.Exception.Message -replace '\s+',' ')) }
  $r++ }
 # explicit @ and # via Formula2, save, reopen
 $ws.Range('B1').Formula2='=A1:A4'
 $dyn=@('=@A1:A4','=B1#','=@Sheet1!A1:A4','=SUM(@A1:A4)','=A1:A4')
 $r=30; foreach($f in $dyn){ $ws.Range("F$r").Formula2=$f; $r++ }
 $p="$w\af3-scratch.xlsx"; if(Test-Path $p){Remove-Item $p}
 $wb.SaveAs($p,51); $wb.Close($false)
 $wb=$a.Workbooks.Open($p); $ws=$wb.Worksheets.Item(1)
 for($r=30;$r -lt 35;$r++){ $c=$ws.Range("F$r"); $rows.Add("explicit-reopen`tauto`tF$r`tF$r`tFormula=[$($c.Formula)] | Formula2=[$($c.Formula2)] | V2=$(Raw $c.Value2)") }
 $wb.Close($false)
}catch{ $rows.Add("ERROR`t`t`t`t$($_.Exception.Message) $($_.ScriptStackTrace)") }
finally{ $rows|Set-Content "$w\af3-readback.tsv" -Encoding utf8; try{$a.Quit()}catch{}; Start-Sleep 3; $pr=Get-Process -Id $xp -ea 0; if($pr){Stop-Process -Id $xp} }
