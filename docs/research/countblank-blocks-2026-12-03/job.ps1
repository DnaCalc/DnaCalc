$ErrorActionPreference='Stop'
$o='C:\Work\DnaCalc\codex-runs\ww33\probes\en11'; $log="$o\answers.txt"
$xl=New-Object -ComObject Excel.Application; $xl.Visible=$false; $xl.DisplayAlerts=$false
$p=0; Add-Type -Name W -Namespace N7 -MemberDefinition '[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(System.IntPtr h, out uint p);'; [void][N7.W]::GetWindowThreadProcessId([IntPtr]$xl.Hwnd,[ref]$p)
"excel pid $p build $($xl.Build)" | Set-Content $log
$ns=@(399,401,402,403,415,416,417,799,801,803,815,816,1200,1201,1203,1216)
function Fresh($wb,$name){ $s=$wb.Worksheets.Add([Type]::Missing,$wb.Worksheets.Item($wb.Worksheets.Count)); $s.Name=$name; $s.Range('A1').Value2=1; $s.Range('A5000').Value2=1; $s }
function Meas($wb,$name){
  $r=$wb.Worksheets.Item('R'); $r.Cells.Clear()|Out-Null
  for($i=0;$i -lt $ns.Count;$i++){ $n=$ns[$i]; $r.Cells.Item($i+1,1).Formula="=COUNTBLANK('$name'!A1:C$n)-(3*$n-COUNTA('$name'!A1:C$n))" }
  $xl.CalculateFull()
  $out=@(); for($i=0;$i -lt $ns.Count;$i++){ $out+="$($ns[$i]):$($r.Cells.Item($i+1,1).Value2)" }
  $out -join ' '
}
function Say($t){ $t | Add-Content $log }
try{
 $wb=$xl.Workbooks.Add(); $wb.Worksheets.Item(1).Name='R'
 $s=Fresh $wb 'S0'; Say "S0 untouched: $(Meas $wb 'S0')"
 $s=Fresh $wb 'S1'; $s.Range('B402').Value2=1; $s.Range('B402').ClearContents()|Out-Null; Say "S1 set+ClearContents B402: $(Meas $wb 'S1')"
 $s=Fresh $wb 'S2'; $s.Range('B402').Value2=1; $s.Range('B402').Clear()|Out-Null; Say "S2 set+Clear B402: $(Meas $wb 'S2')"
 $s=Fresh $wb 'S3'; $s.Range('B402').Value2=1; $s.Range('B402').Delete(-4162)|Out-Null; Say "S3 set+Delete(shift up) B402: $(Meas $wb 'S3')"
 $s=Fresh $wb 'S4'; $s.Range('B402').Interior.Color=255; Say "S4 fill only B402: $(Meas $wb 'S4')"
 $s=Fresh $wb 'S5'; $s.Rows(402).RowHeight=30; Say "S5 row 402 height only: $(Meas $wb 'S5')"
 $s=Fresh $wb 'S6'; $s.Range('B402').NumberFormat='0.00'; Say "S6 numfmt only B402: $(Meas $wb 'S6')"
 $s=Fresh $wb 'S7'; $s.Range('B402').Value2=1; $s.Range('B402').ClearContents()|Out-Null; $s.Rows(100).Insert()|Out-Null; Say "S7 set+clear B402 then insert row 100 (block moves to 403?): $(Meas $wb 'S7')"
 $s=Fresh $wb 'S8'; $s.Range('B402').Value2=1; $s.Range('B402').ClearContents()|Out-Null; $s.Rows(100).Delete()|Out-Null; Say "S8 set+clear B402 then delete row 100: $(Meas $wb 'S8')"
 $s=Fresh $wb 'S9'; $s.Range('B402').Value2=1; $s.Range('B402').ClearContents()|Out-Null; $s.Columns(1).Insert()|Out-Null; Say "S9 set+clear B402 then insert column A: $(Meas $wb 'S9')"
 $s=Fresh $wb 'S10'; $s.Range('B402').Value2=1; $s.Range('B402').ClearContents()|Out-Null; $s.Rows('1:16').Insert()|Out-Null; Say "S10 set+clear B402 then insert 16 rows at top: $(Meas $wb 'S10')"
 $s=Fresh $wb 'S11'; $s.Range('B402').Value2=1; $s.Range('B402').ClearContents()|Out-Null; $s.Range('A1:C3').Copy($s.Range('A802'))|Out-Null; Say "S11 set+clear B402 then copy A1:C3 to A802: $(Meas $wb 'S11')"
 $s=Fresh $wb 'S12'; $s.Range('B402').Value2=1; $s.Range('B402').ClearContents()|Out-Null; $s.Range('A1').Value2=5; $s.Range('A2').Value2=3; $s.Range('A1:C500').Sort($s.Range('A1'),1)|Out-Null; Say "S12 set+clear B402 then sort A1:C500: $(Meas $wb 'S12')"
 $s=Fresh $wb 'S13'; $s.Range('B402').Value2=1; $s.Range('B402').ClearContents()|Out-Null; $s.Range('A1').Value2=1; $s.Range('A1:A600').FillDown()|Out-Null; Say "S13 set+clear B402 then FillDown A1:A600: $(Meas $wb 'S13')"
 $s=Fresh $wb 'S14'; $s.Range('B802').Value2=''; Say "S14 B802 set to empty string via Value2 (no value stored?): $(Meas $wb 'S14')"
 $s=Fresh $wb 'S15'; $s.Range('B402').Value2=1; $s.Range('B402').ClearContents()|Out-Null; $s.Range('B402:B402').EntireRow.Delete()|Out-Null; Say "S15 set+clear B402 then delete entire row 402: $(Meas $wb 'S15')"
 $wb.SaveAs("$o\en11.xlsx",51)
 Say "saved en11.xlsx; closing and reopening"
 $wb.Close($false)
 $wb=$xl.Workbooks.Open("$o\en11.xlsx")
 foreach($nm in 'S0','S1','S2','S4','S5','S7'){ Say "reopen $nm : $(Meas $wb $nm)" }
 $wb.Close($false)
}catch{ Say "ERR $_ at $($_.InvocationInfo.ScriptLineNumber)" }
finally{ try{$xl.Quit()}catch{}; Start-Sleep 2; if(Get-Process -Id $p -EA 0){Stop-Process -Id $p -Force} }

