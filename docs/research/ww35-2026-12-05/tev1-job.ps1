$ErrorActionPreference='Stop'
$out='C:\Work\DnaCalc\codex-runs\ww35'
$ci=[Globalization.CultureInfo]::InvariantCulture
$app=New-Object -ComObject Excel.Application
[uint32]$xlpid=0
try {
 $sig=Add-Type -MemberDefinition '[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);' -Name W4 -Namespace N4 -PassThru
 [void]$sig::GetWindowThreadProcessId([IntPtr]$app.Hwnd,[ref]$xlpid)
 $app.DisplayAlerts=$false
 $meta=[ordered]@{excel=$app.Version;build=$app.Build;pid=$xlpid;culture=(Get-Culture).Name;cpu=(Get-CimInstance Win32_Processor|Select -First 1 -Expand Name)}
 $meta|ConvertTo-Json|Set-Content "$out\tev1-meta.json"
 $wb=$app.Workbooks.Add()
 while($wb.Worksheets.Count -lt 2){[void]$wb.Worksheets.Add([Type]::Missing,$wb.Worksheets.Item($wb.Worksheets.Count))}
 $off=$wb.Worksheets.Item(1);$off.Name='Off';$on=$wb.Worksheets.Item(2);$on.Name='On'
 $ops=@('A1','A2','A3','A4','A5','A6','A7','A8','A9','A10','"abc"','"5"','T(A1)','TEXT(5,"0")','LEFT("abc",2)','nmAbc','nmNum','INDEX({"abc",1},1)','INDEX({"5",1},1)')
 $tpl=@('{0}+5','5+{0}','{0}-1','{0}*2','{0}/2','{0}^2','{0}&"x"','{0}=0','{0}<>0','{0}<1','{0}>1','{0}<=0','{0}>=0','-{0}','+{0}','{0}%','--{0}','N({0})','VALUE({0})','SUM({0},5)','IF({0},1,2)','AND({0},TRUE)','OR({0},FALSE)','PRODUCT({0},2)','MAX({0},1)','COUNT({0})','AVERAGE({0},3)','{0}+{0}')
 $forms=New-Object System.Collections.Generic.List[string]
 foreach($o in $ops){ foreach($t in $tpl){ $forms.Add('='+($t -f $o)) } }
 foreach($f in '=SUM(A1:A5)','=SUM(A1:A10)','=AVERAGE(A1:A10)','=PRODUCT(A1:A5)','=MAX(A1:A10)','=COUNT(A1:A10)','=A1:A2+1','=SUM(A1:A2+1)','=SUMPRODUCT(A1:A2+1)','=SUMPRODUCT(A1:A2,A4:A5)','=SUM(A1:A2*1)','=A2="5"','=A2=5','=A2>1','="a"<5','=5<"a"','=A1&A5','=--A1','=--A2','=-A8','=--A8','=--A10','=A10+1','=1+A10','=SUM("5",1)','=SUM(A2,1)','=SUM(A2:A2)'){ $forms.Add($f) }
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
 Dump 'live' "$out\tev1-matrix-live.tsv"
 $wb.SaveAs("$out\tev1-scratch.xlsx",51); $wb.Close($false)
 $wb=$app.Workbooks.Open("$out\tev1-scratch.xlsx"); $app.CalculateFullRebuild()
 "reopen flags off=$($wb.Worksheets.Item('Off').TransitionExpEval) on=$($wb.Worksheets.Item('On').TransitionExpEval)" | Set-Content "$out\tev1-reopen.txt"
 Dump 'reopen' "$out\tev1-matrix-reopen.tsv"
 $wb.Close($false)
} finally { try{$app.Quit()}catch{}; Start-Sleep 2; if($xlpid){ Stop-Process -Id $xlpid -Force -ErrorAction SilentlyContinue } }

