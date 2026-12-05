$ErrorActionPreference='Stop'
$out='C:\Work\DnaCalc\codex-runs\ww35'
$ci=[Globalization.CultureInfo]::InvariantCulture
$app=New-Object -ComObject Excel.Application
[uint32]$xlpid=0
try {
 $sig=Add-Type -MemberDefinition '[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);' -Name W5 -Namespace N5 -PassThru
 [void]$sig::GetWindowThreadProcessId([IntPtr]$app.Hwnd,[ref]$xlpid)
 $app.DisplayAlerts=$false
 $meta=[ordered]@{excel=$app.Version;build=$app.Build;pid=$xlpid;culture=(Get-Culture).Name;cpu=(Get-CimInstance Win32_Processor|Select -First 1 -Expand Name)}
 $meta|ConvertTo-Json|Set-Content "$out\tev1b-meta.json"
 $wb=$app.Workbooks.Add()
 while($wb.Worksheets.Count -lt 2){[void]$wb.Worksheets.Add([Type]::Missing,$wb.Worksheets.Item($wb.Worksheets.Count))}
 $off=$wb.Worksheets.Item(1);$off.Name='Off';$on=$wb.Worksheets.Item(2);$on.Name='On'
 $forms=New-Object System.Collections.Generic.List[string]; foreach($l in Get-Content 'C:\Work\DnaCalc\codex-runs\ww35\probes\tev1b-forms.txt'){ if($l){$forms.Add($l)} }
 foreach($s in $off,$on){
  $s.Range('A1').Value2='abc'; $s.Range('A2').NumberFormat='@'; $s.Range('A2').Value2='5'; $s.Range('A4').Value2=$true; $s.Range('A5').Value2=[double]7
  $s.Range('A6').Formula='=""'; $s.Range('A7').Formula='=NA()'; $s.Range('A8').NumberFormat='@'; $s.Range('A8').Value2=' 5 '; $s.Range('A9').NumberFormat='@'; $s.Range('A9').Value2='1e2'; $s.Range('A10').NumberFormat='@'; $s.Range('A10').Value2='2020-01-01'
  [void]$s.Names.Add('nmAbc',"='$($s.Name)'!`$A`$1"); [void]$s.Names.Add('nmNum',"='$($s.Name)'!`$A`$2")
 }
 $on.TransitionExpEval=$true
 $meta2=@{offFlag=$off.TransitionExpEval;onFlag=$on.TransitionExpEval}
 $i=0
 foreach($f in $forms){ $i++; $row=$i; foreach($s in $off,$on){ $c=$s.Cells.Item($row,3); try{ if($f -match '^=(A1:A2\+1|SUM\(A1:A2\+1\)|SUMPRODUCT|SUM\(A1:A2\*1\))'){ $c.Formula=$f } else { $c.Formula=$f } }catch{ $c.Value2="ENTRYERR" } } }
 $app.CalculateFullRebuild()
 function Enc($v){ if($v -is [double]){ '{0:x16}' -f [BitConverter]::DoubleToInt64Bits($v) } elseif($v -is [int]){ "err:{0:X8}" -f $v } elseif($v -is [bool]){ "bool:$v" } elseif($v -eq $null){'empty'} else { "str:[$v]" } }
 function Dump($tag,$path){
  $lines=New-Object System.Collections.Generic.List[string]
  $lines.Add("n`tformula`tflag_off_formula`tflag_off_value`tflag_off_text`tflag_on_formula`tflag_on_value`tflag_on_text")
  $o=$wb.Worksheets.Item('Off');$n=$wb.Worksheets.Item('On')
  for($r=1;$r -le $forms.Count;$r++){ $a=$o.Cells.Item($r,3);$b=$n.Cells.Item($r,3)
   $lines.Add(("$r`t$($forms[$r-1])`t$($a.Formula)`t$(Enc $a.Value2)`t$($a.Text)`t$($b.Formula)`t$(Enc $b.Value2)`t$($b.Text)")) }
  $lines|Set-Content $path -Encoding utf8
 }
 Dump 'live' "$out\tev1b-matrix-live.tsv"
 $wb.SaveAs("$out\tev1b-scratch.xlsx",51); $wb.Close($false)
 $wb=$app.Workbooks.Open("$out\tev1b-scratch.xlsx"); $app.CalculateFullRebuild()
 "reopen flags off=$($wb.Worksheets.Item('Off').TransitionExpEval) on=$($wb.Worksheets.Item('On').TransitionExpEval)" | Set-Content "$out\tev1b-reopen.txt"
 Dump 'reopen' "$out\tev1b-matrix-reopen.tsv"
 $wb.Close($false)
} finally { try{$app.Quit()}catch{}; Start-Sleep 2; if($xlpid){ Stop-Process -Id $xlpid -Force -ErrorAction SilentlyContinue } }


