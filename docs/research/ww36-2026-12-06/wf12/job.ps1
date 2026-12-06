param([string]$Arms='benign,protected')
$d='C:\Work\DnaCalc\codex-runs\ww36\wf12'
$a=New-Object -ComObject Excel.Application; $a.DisplayAlerts=$false; $a.Visible=$false
function Raw($v){ if($v -eq $null){'EMPTY'} elseif($v -is [double]){ 'R8:{0:x16}' -f [BitConverter]::DoubleToInt64Bits($v) } elseif($v -is [int]){ 'ERR:0x{0:X8}' -f $v } elseif($v -is [string]){ "S:[$v]" } else { "$v" } }
$o=New-Object System.Collections.Generic.List[string]
$o.Add("meta`t$($a.Version) $($a.Build)`targs=$Arms")
$handlers=@{
 benign="Private Sub Worksheet_Change(ByVal Target As Range)`r`nLogText = LogText & ""change("" & Target.Address & ""):A1="" & Range(""A1"").Value2 & "";""`r`nEnd Sub`r`nPrivate Sub Worksheet_Calculate()`r`nLogText = LogText & ""calc;""`r`nEnd Sub`r`n";
 fault="Private Sub Worksheet_Change(ByVal Target As Range)`r`nLogText = LogText & ""change-enter;""`r`nOn Error GoTo h`r`nErr.Raise 5, ""wf12"", ""fault after edit""`r`nExit Sub`r`nh:`r`nLogText = LogText & ""handled=" + "" + """ & Err.Number & "";""`r`nEnd Sub`r`n";
 faultunhandled="Private Sub Worksheet_Change(ByVal Target As Range)`r`nLogText = LogText & ""change-enter;""`r`nErr.Raise 5`r`nEnd Sub`r`n"
}
$std="Public LogText As String`r`nPublic Function GetLog() As String`r`nGetLog = LogText`r`nEnd Function`r`n"
foreach($arm in $Arms.Split(',')){
 foreach($mode in 'auto','manual'){
  $wb=$a.Workbooks.Add(); $ws=$wb.Worksheets.Item(1); $a.Calculation= if($mode -eq 'auto'){-4105}else{-4135}
  $m=$wb.VBProject.VBComponents.Add(1); $m.CodeModule.AddFromString($std)
  $h= if($arm -eq 'protected'){ $handlers.benign } else { $handlers[$arm] }
  $wb.VBProject.VBComponents.Item($ws.CodeName).CodeModule.AddFromString($h)
  $ws.Range('A1').Value2=1.0; $ws.Range('B1').Formula='=A1*2'; $a.Calculate()
  if($arm -eq 'protected'){ $ws.Range('A1').Locked=$true; $null=$ws.Protect() }
  $a.EnableEvents=$true
  $pre="A1=$(Raw $ws.Range('A1').Value2) B1=$(Raw $ws.Range('B1').Value2) calc=$mode events=$($a.EnableEvents)"
  $res='ok'
  try{ $ws.Range('A1').Value2=5.0 }catch{ $res='EXC 0x{0:X8} {1}' -f $_.Exception.HResult,($_.Exception.Message -replace '\s+',' ') }
  $mid="A1=$(Raw $ws.Range('A1').Value2) B1=$(Raw $ws.Range('B1').Value2)"
  $a.Calculate()
  $post="A1=$(Raw $ws.Range('A1').Value2) B1=$(Raw $ws.Range('B1').Value2)"
  $log=try{ $a.Run("'$($wb.Name)'!GetLog") }catch{ "RUNERR "+$_.Exception.Message }
  $o.Add("$arm`t$mode`tbefore[$pre]`tsetter=$res`tafter-set[$mid]`tafter-calc[$post]`tlog=$log")
  $o | Set-Content "$d\wf12-$($Arms -replace ',','_').tsv"
  $wb.Close($false)
 }
}
$a.Quit()
