$ErrorActionPreference='Stop'
$out='C:\Work\DnaCalc\codex-runs\ww35'
$ci=[Globalization.CultureInfo]::InvariantCulture
$app=New-Object -ComObject Excel.Application
[uint32]$xlpid=0
$log=New-Object System.Collections.Generic.List[string]
function L($s){ $script:log.Add($s) }
try {
 $sig=Add-Type -MemberDefinition '[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);' -Name W6 -Namespace N6 -PassThru
 [void]$sig::GetWindowThreadProcessId([IntPtr]$app.Hwnd,[ref]$xlpid)
 $app.DisplayAlerts=$false
 L "excel $($app.Version) build $($app.Build) pid $xlpid culture $((Get-Culture).Name)"
 $wb=$app.Workbooks.Add(); $ws=$wb.Worksheets.Item(1)
 # 1. Ctrl+6 cycle
 L "DisplayDrawingObjects initial: $($wb.DisplayDrawingObjects)"
 $app.Visible=$true
 for($i=1;$i -le 4;$i++){
  try{ $wb.Activate(); $ws.Activate(); $app.SendKeys('^6',$true); Start-Sleep -Milliseconds 800; L "after SendKeys ^6 #$($i): DisplayDrawingObjects=$($wb.DisplayDrawingObjects)" }catch{ L "SendKeys #$i error: $($_.Exception.Message.Split("`n")[0])" }
 }
 foreach($v in -4104,2,3){ try{ $wb.DisplayDrawingObjects=$v; L "set $v read $($wb.DisplayDrawingObjects)" }catch{ L "set $v error $($_.Exception.Message.Split("`n")[0])" } }
 $wb.DisplayDrawingObjects=-4104
 $app.Visible=$false
 # 3. trend with one numeric seed / zero / negative
 function Fill($label,$seed,$type,$n){
  $ws.Cells.Clear()
  foreach($k in 0..($seed.Count-1)){ $ws.Cells.Item($k+1,1).Value2=[double]$seed[$k] }
  $src=$ws.Range($ws.Cells.Item(1,1),$ws.Cells.Item($seed.Count,1)); $dst=$ws.Range($ws.Cells.Item(1,1),$ws.Cells.Item($seed.Count+$n,1))
  try{ [void]$src.AutoFill($dst,$type); $vals=@(); foreach($k in 1..($seed.Count+$n)){ $c=$ws.Cells.Item($k,1); $v=$c.Value2; if($v -is [double]){ $vals+=('{0:x16}={1}' -f [BitConverter]::DoubleToInt64Bits($v),$v.ToString('R',$ci)) } else { $vals+="[$($c.Text)]" } }; L "$label : $($vals -join ' | ')" }
  catch{ L "$label : ERROR $($_.Exception.Message.Split("`n")[0])" }
 }
 foreach($t in @(@('xlLinearTrend',9),@('xlGrowthTrend',10),@('xlFillSeries',2),@('xlFillCopy',1))){
  Fill "single seed 5 $($t[0])" @(5) $t[1] 3
  Fill "zero seed $($t[0])" @(0) $t[1] 3
  Fill "negative seed -5 $($t[0])" @(-5) $t[1] 3
  Fill "seed {10,20} $($t[0])" @(10,20) $t[1] 3
  Fill "seed {10,20,40} $($t[0])" @(10,20,40) $t[1] 3
  Fill "seed {1,4,9} $($t[0])" @(1,4,9) $t[1] 3
  Fill "seed {2,0} $($t[0])" @(2,0) $t[1] 3
  Fill "seed {-2,-4} $($t[0])" @(-2,-4) $t[1] 3
  Fill "seed {-2,4} $($t[0])" @(-2,4) $t[1] 3
 }
 # 4. Series dialog (Range.DataSeries) with Trend
 foreach($ty in @(@('xlLinear',-4132),@('xlGrowth',2))){ foreach($tr in $false,$true){
  $ws.Cells.Clear(); foreach($k in 1..3){ $ws.Cells.Item($k,1).Value2=[double](@(1,3,9)[$k-1]) }
  $rg=$ws.Range('A1:A6'); try{ [void]$rg.DataSeries(1,[int]$ty[1],1,[Type]::Missing,[Type]::Missing,$tr)  # xlColumns=2? use rowcol param
   $vals=@(); foreach($k in 1..6){ $v=$ws.Cells.Item($k,1).Value2; $vals+=$(if($v -is [double]){$v.ToString('R',$ci)}else{"[$($ws.Cells.Item($k,1).Text)]"}) }; L "DataSeries cols? rowcol=1 $($ty[0]) trend=$tr on A1:A6 {1,3,9}: $($vals -join ' | ')" }catch{ L "DataSeries $($ty[0]) trend=$tr ERROR $($_.Exception.Message.Split("`n")[0])" }
 }}
 foreach($ty in @(@('xlLinear',-4132),@('xlGrowth',2))){ foreach($tr in $false,$true){
  $ws.Cells.Clear(); foreach($k in 1..3){ $ws.Cells.Item($k,1).Value2=[double](@(1,3,9)[$k-1]) }
  $rg=$ws.Range('A1:A6'); try{ [void]$rg.DataSeries(2,[int]$ty[1],1,[Type]::Missing,[Type]::Missing,$tr)
   $vals=@(); foreach($k in 1..6){ $v=$ws.Cells.Item($k,1).Value2; $vals+=$(if($v -is [double]){$v.ToString('R',$ci)}else{"[$($ws.Cells.Item($k,1).Text)]"}) }; L "DataSeries rowcol=2 $($ty[0]) trend=$tr on A1:A6 {1,3,9}: $($vals -join ' | ')" }catch{ L "DataSeries rowcol=2 $($ty[0]) trend=$tr ERROR $($_.Exception.Message.Split("`n")[0])" }
 }}
 $wb.Close($false)
} finally { $log|Set-Content "$out\sk31-readings.txt" -Encoding utf8; try{$app.Quit()}catch{}; Start-Sleep 2; if($xlpid){ Stop-Process -Id $xlpid -Force -ErrorAction SilentlyContinue } }

