$ErrorActionPreference='Continue'
$d='C:\Work\DnaCalc\codex-runs\ww36\ds57'
$a=New-Object -ComObject Excel.Application; $a.DisplayAlerts=$false; $a.Visible=$false
$o=New-Object System.Collections.Generic.List[string]
function Try1($k,[scriptblock]$s){ try{ $v=& $s; $o.Add("$k`t$v") }catch{ $o.Add(("$k`tEXC 0x{0:X8} {1}" -f $_.Exception.HResult,($_.Exception.Message -replace '\s+',' '))) } }
function Prop($obj,$n){ try{ $v=[System.__ComObject].InvokeMember($n,[Reflection.BindingFlags]::GetProperty,$null,$obj,$null); "$v" }catch{ 'EXC 0x{0:X8}' -f $_.Exception.InnerException.HResult } }
$o.Add("meta`t$($a.Version) $($a.Build)")
$wb=$a.Workbooks.Add()
Try1 'initial sheets' { $wb.Sheets.Count }
$null=$wb.Sheets.Add([Type]::Missing,$wb.Sheets.Item($wb.Sheets.Count))
Try1 'worksheets' { $wb.Worksheets.Count }
$cs=$wb.Charts.Add(); $cs.Name='ChartS'
$ds=$wb.DialogSheets.Add(); 
Try1 'dialogsheet add name' { $ds.Name }
Try1 'sheets count' { $wb.Sheets.Count }
for($i=1;$i -le $wb.Sheets.Count;$i++){ $s=$wb.Sheets.Item($i); $n=$s.Name; Try1 "Sheets($i)" { "$n type=$(Prop $s 'Type') codename=$(Prop $s 'CodeName') visible=$(Prop $s 'Visible') index=$(Prop $s 'Index')" } }
Try1 'Sheets(name)' { $wb.Sheets.Item($ds.Name).Name }
Try1 'DialogSheets.Count' { $wb.DialogSheets.Count }
Try1 'DialogSheets(1)' { $wb.DialogSheets.Item(1).Name }
Try1 'DialogSheets(2)' { $wb.DialogSheets.Item(2).Name }
Try1 'DialogSheets(name)' { $wb.DialogSheets.Item($ds.Name).Name }
Try1 'DialogSheets(0)' { $wb.DialogSheets.Item(0).Name }
Try1 'Worksheets(dialogname)' { $wb.Worksheets.Item($ds.Name).Name }
Try1 'Charts(dialogname)' { $wb.Charts.Item($ds.Name).Name }
Try1 'activate dialog' { $ds.Activate(); $x=$a.ActiveSheet; "active name=$(Prop $x 'Name') type=$(Prop $x 'Type')" }
Try1 'ActiveSheet.Type' { $x=$a.ActiveSheet; "$(Prop $x 'Name') type=$(Prop $x 'Type')" }
Try1 'ActiveDialog' { try{ $a.ActiveDialog.Name }catch{ 'none' } }
Try1 'ActiveWorkbook.ActiveSheet' { $wb.ActiveSheet.Name }
Try1 'rename' { $ds.Name='Dlg One'; $ds.Name }
Try1 'rename duplicate' { $ds.Name='Sheet1'; $ds.Name }
Try1 'rename invalid [' { $ds.Name='a[b'; $ds.Name }
Try1 'rename empty' { $ds.Name=''; $ds.Name }
Try1 'rename long 32' { $ds.Name=('x'*32); $ds.Name }
Try1 'rename long 31' { $ds.Name=('x'*31); $ds.Name }
Try1 'rename history' { $ds.Name='History'; $ds.Name }
$ds.Name='Dlg One'
foreach($v in 0,2,-1){ Try1 "visible put $v" { $ds.Visible=$v; "now=$(Prop $ds 'Visible')" } }
Try1 'visible put 1 (invalid)' { $ds.Visible=1; "now=$(Prop $ds 'Visible')" }
Try1 'visible after true' { $ds.Visible=$true; $ds.Visible }
Try1 'hide active/activate hidden' { $ds.Visible=0; $ds.Activate(); "$($a.ActiveSheet.Name) vis=$($ds.Visible)" }
Try1 'very hidden activate' { $ds.Visible=2; $ds.Activate(); "$($a.ActiveSheet.Name)" }
$ds.Visible=-1
Try1 'save' { $wb.SaveAs("$d\ds57.xlsx",51); 'saved' }
Try1 'delete dialog' { $ds.Delete(); "count=$($wb.Sheets.Count) dialogs=$($wb.DialogSheets.Count)" }
Try1 'delete until one left (hide all worksheets then delete charts)' { $wb.Charts.Item(1).Delete(); 'ok' }
Try1 'hide all visible' { $vis=@(); foreach($s in $wb.Sheets){ $vis+=$s }; foreach($s in $vis){ $s.Visible=0 }; 'ok' }
$wb.Close($false)
$wb2=$a.Workbooks.Open("$d\ds57.xlsx")
Try1 'reopen sheets' { $s=@(); foreach($x in $wb2.Sheets){ $s+="$($x.Name):$($x.Type)" }; $s -join ',' }
Try1 'reopen dialogsheets' { $wb2.DialogSheets.Count }
$wb2.Close($false)
$o | Set-Content "$d\ds57.tsv"
$a.Quit()
