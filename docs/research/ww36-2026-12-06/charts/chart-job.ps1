$ErrorActionPreference='Continue'
$w='C:\Work\DnaCalc\codex-runs\ww36'; $scratch="$w\chart-scratch"; New-Item -ItemType Directory -Force $scratch|Out-Null
Add-Type -AssemblyName System.IO.Compression.FileSystem
$sig=Add-Type -MemberDefinition '[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);' -Name W -Namespace N -PassThru
$excel=New-Object -ComObject Excel.Application; $excel.DisplayAlerts=$false; $excel.Visible=$true
[uint32]$xp=0; [void]$sig::GetWindowThreadProcessId([IntPtr]$excel.Hwnd,[ref]$xp)
$B=[Reflection.BindingFlags]
function Get-P($o,$n,$a){ try{ $v=$o.GetType().InvokeMember($n,$B::GetProperty,$null,$o,$a); if($v -eq $null){'null'}else{ "$($v.GetType().Name):$v" } }catch{ $e=$_.Exception; if($e.InnerException){$e=$e.InnerException}; "ERR 0x{0:X8} {1}" -f $e.HResult,($e.Message -replace '\s+',' ') } }
function Set-P($o,$n,$a){ try{ [void]$o.GetType().InvokeMember($n,$B::SetProperty,$null,$o,$a); 'ok' }catch{ $e=$_.Exception; if($e.InnerException){$e=$e.InnerException}; "ERR 0x{0:X8} {1}" -f $e.HResult,($e.Message -replace '\s+',' ') } }
function ZipText($path,$entry){ try{ $z=[IO.Compression.ZipFile]::OpenRead($path); $e=$z.GetEntry($entry); if(-not $e){$z.Dispose();return $null}; $sr=New-Object IO.StreamReader($e.Open()); $t=$sr.ReadToEnd(); $sr.Close(); $z.Dispose(); $t }catch{ "ERR" } }
function AxisXml($path){ $z=[IO.Compression.ZipFile]::OpenRead($path); $names=$z.Entries|?{$_.FullName -match '^xl/charts/chart\d+\.xml$'}|%{$_.FullName}; $z.Dispose(); $r=@(); foreach($n in $names){ $t=ZipText $path $n; $r+="$n : "+(([regex]::Matches($t,'<c:(catAx|valAx|dateAx|serAx)>.*?</c:\1>')|%{ $m=$_.Value; $id=[regex]::Match($m,'<c:axId val="(\d+)"').Groups[1].Value; $del=[regex]::Match($m,'<c:delete val="(\d)"').Groups[1].Value; $pos=[regex]::Match($m,'<c:axPos val="(\w)"').Groups[1].Value; $cross=[regex]::Match($m,'<c:crossAx val="(\d+)"').Groups[1].Value; "$($_.Groups[1].Value)(id=$id delete=$del pos=$pos crossAx=$cross)" }) -join ' ')+" | plotAreaAxIds="+(([regex]::Matches($t,'<c:(?:barChart|lineChart|pieChart|scatterChart|areaChart)>.*?</c:(?:barChart|lineChart|pieChart|scatterChart|areaChart)>')|%{ ([regex]::Matches($_.Value,'<c:axId val="(\d+)"')|%{$_.Groups[1].Value}) -join ',' }) -join ';') }; $r -join "`n" }
$o=New-Object System.Collections.Generic.List[string]
function NewChart($book,$type,$secondary){ $ws=$book.Worksheets.Item(1); $ws.Range('A1').Value2='X'; $ws.Range('B1').Value2='Y'; $ws.Range('C1').Value2='Z'; for($i=2;$i -le 5;$i++){ $ws.Cells.Item($i,1).Value2=[double]$i; $ws.Cells.Item($i,2).Value2=[double]($i*2); $ws.Cells.Item($i,3).Value2=[double]($i*30) }
 $co=$ws.ChartObjects().Add(300,20,320,220); $ch=$co.Chart; $ch.ChartType=$type; $ch.SetSourceData($ws.Range('A1:B5')); if($secondary){ $s2=$ch.SeriesCollection().NewSeries(); $s2.Values=$ws.Range('C2:C5'); $s2.XValues=$ws.Range('A2:A5'); $s2.AxisGroup=2 }; $co }
try{
 $o.Add("meta`texcel $($excel.Version) $($excel.Build)")
 foreach($t in @(@('column',51),@('pie',5),@('scatter',-4169))){
  $book=$excel.Workbooks.Add(); $co=NewChart $book $t[1] $false; $ch=$co.Chart
  foreach($ax in @(@('xlCategory',1),@('xlValue',2),@('xlSeriesAxis',3))){ foreach($g in @(@('primary',1),@('secondary',2))){ $o.Add("HasAxis`t$($t[0])`t$($ax[0]),$($g[0])`t"+(Get-P $ch 'HasAxis' @($ax[1],$g[1]))) } }
  $o.Add("HasAxis`t$($t[0])`tomitted group (xlCategory)`t"+(Get-P $ch 'HasAxis' @(1)))
  $o.Add("HasAxis`t$($t[0])`tno args`t"+(Get-P $ch 'HasAxis' @()))
  $o.Add("HasAxis`t$($t[0])`tinvalid type 9`t"+(Get-P $ch 'HasAxis' @(9,1)))
  $o.Add("HasAxis`t$($t[0])`tinvalid group 3`t"+(Get-P $ch 'HasAxis' @(1,3)))
  foreach($ax in 1,2){ $o.Add("Axes`t$($t[0])`tAxes($ax) primary`t"+(Get-P $ch 'Axes' @($ax,1))) }
  if($t[0] -eq 'column'){
   foreach($ax in @(@('xlCategory',1),@('xlValue',2))){
    foreach($val in $false,$true){ $o.Add("put`tcolumn`tHasAxis($($ax[0]),primary)=$val`t"+(Set-P $ch 'HasAxis' @($ax[1],1,$val))+" -> readback "+(Get-P $ch 'HasAxis' @($ax[1],1))+" ; Axes err: "+(Get-P $ch 'Axes' @($ax[1],1))) }
    [void](Set-P $ch 'HasAxis' @($ax[1],1,$false)); $p="$scratch\col-$($ax[0])-off.xlsx"; if(Test-Path $p){Remove-Item $p}; $book.SaveCopyAs($p); $o.Add("saved`tcolumn`t$($ax[0]) primary off`t"+(AxisXml $p)); $book.Close($false)
    $book=$excel.Workbooks.Open($p,0,$true); $ch2=$book.Worksheets.Item(1).ChartObjects(1).Chart; $o.Add("reopen`tcolumn`t$($ax[0]) primary after reopen`t"+(Get-P $ch2 'HasAxis' @($ax[1],1))); $book.Close($false)
    $book=$excel.Workbooks.Add(); $co=NewChart $book 51 $false; $ch=$co.Chart }
  }
  $book.Close($false) }
 # combination chart with series on each group
 $book=$excel.Workbooks.Add(); $co=NewChart $book 51 $true; $ch=$co.Chart
 foreach($ax in @(@('xlCategory',1),@('xlValue',2))){ foreach($g in @(@('primary',1),@('secondary',2))){ $o.Add("HasAxis`tcombo`t$($ax[0]),$($g[0])`t"+(Get-P $ch 'HasAxis' @($ax[1],$g[1]))) } }
 $p="$scratch\combo.xlsx"; if(Test-Path $p){Remove-Item $p}; $book.SaveCopyAs($p); $o.Add("saved`tcombo`tdefault`t"+(AxisXml $p)); $book.Close($false)
 $book=$excel.Workbooks.Open($p); $ch=$book.Worksheets.Item(1).ChartObjects(1).Chart
 foreach($step in @(@(1,2,$true),@(2,2,$true),@(1,2,$false),@(2,2,$false),@(1,1,$false),@(2,1,$false))){ $o.Add("put`tcombo`tHasAxis($($step[0]),$($step[1]))=$($step[2])`t"+(Set-P $ch 'HasAxis' @($step[0],$step[1],$step[2]))+" -> "+(Get-P $ch 'HasAxis' @(1,1))+","+(Get-P $ch 'HasAxis' @(2,1))+","+(Get-P $ch 'HasAxis' @(1,2))+","+(Get-P $ch 'HasAxis' @(2,2))) }
 $p="$scratch\combo-off.xlsx"; if(Test-Path $p){Remove-Item $p}; $book.SaveCopyAs($p); $o.Add("saved`tcombo`tall axes toggled off`t"+(AxisXml $p)); $book.Close($false)
 $book=$excel.Workbooks.Open($p,0,$true); $ch=$book.Worksheets.Item(1).ChartObjects(1).Chart; $o.Add("reopen`tcombo`tHasAxis 1,1 2,1 1,2 2,2`t"+(Get-P $ch 'HasAxis' @(1,1))+","+(Get-P $ch 'HasAxis' @(2,1))+","+(Get-P $ch 'HasAxis' @(1,2))+","+(Get-P $ch 'HasAxis' @(2,2))); $book.Close($false)
 # ActiveChart / Selection
 $book=$excel.Workbooks.Add(); $ws=$book.Worksheets.Item(1); $ws2=$book.Worksheets.Add([Type]::Missing,$ws); $ws.Activate()
 function TN($x){ if($x -eq $null){'null'}else{ try{ [Microsoft.VisualBasic.Information]::TypeName($x) }catch{ $x.GetType().Name } } }
 Add-Type -AssemblyName Microsoft.VisualBasic
 function Snap($lab){ $ac=$excel.ActiveChart; $sel=$excel.Selection; $o.Add("select`t$lab`tActiveChart="+(TN $ac)+" Selection="+(TN $sel)+" ActiveSheet="+$excel.ActiveSheet.Name) }
 $ws.Range('A1').Select()|Out-Null; Snap 'cell A1 selected'
 $co=NewChart $book 51 $false; Snap 'after ChartObjects.Add'
 $ws.Range('A1').Select()|Out-Null; Snap 'cell selected again'
 try{ [void]$co.Select(); Snap 'ChartObject.Select' }catch{ $o.Add("select`tChartObject.Select`tERR $($_.Exception.Message -replace '\s+',' ')") }
 try{ [void]$co.Chart.Select(); Snap 'Chart.Select' }catch{ $o.Add("select`tChart.Select`tERR $($_.Exception.Message -replace '\s+',' ')") }
 $ws.Range('A1').Select()|Out-Null
 try{ $co.Activate(); Snap 'ChartObject.Activate' }catch{ $o.Add("select`tChartObject.Activate`tERR $($_.Exception.Message -replace '\s+',' ')") }
 try{ $co.Chart.Activate(); Snap 'Chart.Activate' }catch{ $o.Add("select`tChart.Activate`tERR $($_.Exception.Message -replace '\s+',' ')") }
 $ws.Range('A1').Select()|Out-Null; Snap 'cell selected (before inactive sheet test)'
 $ws2.Activate(); try{ [void]$co.Select(); Snap 'ChartObject.Select while another sheet is active' }catch{ $o.Add("select`tChartObject.Select inactive sheet`tERR 0x{0:X8} $($_.Exception.Message -replace '\s+',' ')" -f $_.Exception.HResult) }
 try{ $co.Activate(); Snap 'ChartObject.Activate while another sheet is active' }catch{ $o.Add("select`tChartObject.Activate inactive sheet`tERR 0x{0:X8} $($_.Exception.Message -replace '\s+',' ')" -f $_.Exception.HResult) }
 $ws.Activate(); $co.Visible=$false; $o.Add("visible`tChartObject.Visible after =false`t$($co.Visible)")
 try{ [void]$co.Select(); Snap 'ChartObject.Select with Visible=False' }catch{ $o.Add("select`tChartObject.Select Visible=False`tERR 0x{0:X8} $($_.Exception.Message -replace '\s+',' ')" -f $_.Exception.HResult) }
 try{ $co.Activate(); Snap 'ChartObject.Activate with Visible=False' }catch{ $o.Add("select`tChartObject.Activate Visible=False`tERR 0x{0:X8} $($_.Exception.Message -replace '\s+',' ')" -f $_.Exception.HResult) }
 $p="$scratch\vis-off.xlsx"; if(Test-Path $p){Remove-Item $p}; $book.SaveCopyAs($p); $o.Add("saved`tVisible=False`tdrawing`t"+([regex]::Match((ZipText $p 'xl/drawings/drawing1.xml'),'<xdr:cNvPr [^>]*>').Value+' | '+[regex]::Match((ZipText $p 'xl/drawings/drawing1.xml'),'<xdr:graphicFrame[^>]*>').Value)); $book.Close($false)
 $book=$excel.Workbooks.Open($p,0,$true); $co2=$book.Worksheets.Item(1).ChartObjects(1); $o.Add("reopen`tVisible after reopen`t$($co2.Visible) name=$($co2.Name) count=$($book.Worksheets.Item(1).ChartObjects().Count)"); $book.Close($false)
 # SeriesCollection vs FullSeriesCollection
 $book=$excel.Workbooks.Add(); $ws=$book.Worksheets.Item(1); $ws.Range('A1:C1').Value2=[object[]]@('X','S1','S2'); for($i=2;$i -le 4;$i++){ $ws.Cells.Item($i,1).Value2=[double]$i; $ws.Cells.Item($i,2).Value2=[double]($i*2); $ws.Cells.Item($i,3).Value2=[double]($i*3) }
 $co=$ws.ChartObjects().Add(300,20,320,220); $ch=$co.Chart; $ch.ChartType=51; $ch.SetSourceData($ws.Range('A1:C4'))
 function SC($lab){ $names=@(); foreach($i in 1..$ch.SeriesCollection().Count){ $names+=$ch.SeriesCollection($i).Name }; $fn=@(); foreach($i in 1..$ch.FullSeriesCollection().Count){ $fn+=$ch.FullSeriesCollection($i).Name }; $o.Add("series`t$lab`tSeriesCollection.Count=$($ch.SeriesCollection().Count) [$($names -join ',')]  FullSeriesCollection.Count=$($ch.FullSeriesCollection().Count) [$($fn -join ',')]") }
 SC 'two series'
 try{ $ch.FullSeriesCollection(2).IsFiltered=$true; SC 'S2 IsFiltered=True' }catch{ $o.Add("series`tIsFiltered`tERR 0x{0:X8} $($_.Exception.Message -replace '\s+',' ')" -f $_.Exception.HResult) }
 try{ $o.Add("series`tSeriesCollection(2) after filter`t"+(Get-P $ch 'SeriesCollection' @(2))); $o.Add("series`tSeriesCollection('S2') after filter`t"+(Get-P $ch 'SeriesCollection' @('S2'))); $o.Add("series`tFullSeriesCollection('S2')`t"+(Get-P $ch 'FullSeriesCollection' @('S2'))) }catch{}
 $ch.FullSeriesCollection(2).IsFiltered=$false; $ws.Columns.Item(3).Hidden=$true; $ch.PlotVisibleOnly=$true; SC 'column C hidden, PlotVisibleOnly'
 $ws.Columns.Item(3).Hidden=$false; $ws.Rows.Item(3).Hidden=$true; SC 'row 3 hidden'
 $book.Close($false)
}catch{ $o.Add("ERROR`t$($_.Exception.Message) $($_.ScriptStackTrace)") }
finally{ $o|Set-Content "$w\chart-axes.tsv" -Encoding utf8; try{$excel.Quit()}catch{}; Start-Sleep 3; $pr=Get-Process -Id $xp -ea 0; if($pr){Stop-Process -Id $xp} }

