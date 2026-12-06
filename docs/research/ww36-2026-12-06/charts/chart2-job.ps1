$w='C:\Work\DnaCalc\codex-runs\ww36'
Add-Type -AssemblyName Microsoft.VisualBasic
$sig=Add-Type -MemberDefinition '[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);' -Name W -Namespace N -PassThru
$excel=New-Object -ComObject Excel.Application; $excel.DisplayAlerts=$false; $excel.Visible=$true
[uint32]$xp=0; [void]$sig::GetWindowThreadProcessId([IntPtr]$excel.Hwnd,[ref]$xp)
$B=[Reflection.BindingFlags]; $global:o=@()
function M($obj,$n){ try{ [void]$obj.GetType().InvokeMember($n,$B::InvokeMethod,$null,$obj,@()); 'ok' }catch{ $e=$_.Exception; if($e.InnerException){$e=$e.InnerException}; "ERR 0x{0:X8} {1}" -f $e.HResult,($e.Message -replace '\s+',' ') } }
function TN($x){ if($x -eq $null){'null'}else{ [Microsoft.VisualBasic.Information]::TypeName($x) } }
function Snap($lab,$r){ $global:o += "select`t$lab`t$r`tActiveChart=$(TN $excel.ActiveChart) Selection=$(TN $excel.Selection) ActiveSheet=$($excel.ActiveSheet.Name)" }
try{
 $book=$excel.Workbooks.Add(); $ws=$book.Worksheets.Item(1); $ws2=$book.Worksheets.Add([Type]::Missing,$ws); $ws.Activate()
 $ws.Range('A1').Value2='X'; $ws.Range('B1').Value2='Y'; for($i=2;$i -le 5;$i++){ $ws.Cells.Item($i,1).Value2=[double]$i; $ws.Cells.Item($i,2).Value2=[double]($i*2) }
 $co=$ws.ChartObjects().Add(300,20,320,220); $co.Chart.SetSourceData($ws.Range('A1:B5'))
 $ws.Range('A1').Select()|Out-Null; $r=M $co.Chart 'Select'; Snap 'Chart.Select (cell selected first)' $r
 $ws.Range('A1').Select()|Out-Null; $r=M $co.Chart 'Activate'; Snap 'Chart.Activate (cell selected first)' $r
 $ws.Range('A1').Select()|Out-Null; Snap 'cell selected again' 'n/a'
 $ws2.Activate(); $r=M $co.Chart 'Select'; Snap 'Chart.Select while Sheet2 active' $r
 $ws2.Activate(); $r=M $co.Chart 'Activate'; Snap 'Chart.Activate while Sheet2 active' $r
 $ws.Activate(); $co.Visible=$false; $r=M $co.Chart 'Select'; Snap 'Chart.Select Visible=False' $r; $r=M $co.Chart 'Activate'; Snap 'Chart.Activate Visible=False' $r
 $book.Close($false)
}catch{ $global:o+="ERROR $($_.Exception.Message)" }
finally{ $global:o|Set-Content "$w\chart-select2.tsv"; try{$excel.Quit()}catch{}; Start-Sleep 3; $pr=Get-Process -Id $xp -ea 0; if($pr){Stop-Process -Id $xp} }
