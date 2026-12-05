$ErrorActionPreference='Continue'
$w='C:\Work\DnaCalc\codex-runs\ww36'
$sig=Add-Type -MemberDefinition '[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);' -Name W -Namespace N -PassThru
$a=New-Object -ComObject Excel.Application; $a.DisplayAlerts=$false; $a.Visible=$false
[uint32]$xp=0; [void]$sig::GetWindowThreadProcessId([IntPtr]$a.Hwnd,[ref]$xp)
try{
$fmts=@('General','0','0.0','0.00','0.000','0%','0.00%','0.00E+00','#\ ?/?','#\ ??/??','yyyy-mm-dd','h:mm:ss','0.00;-0.00;"zero"','#,##0.0')
$consts=@(0.125,2.5,-2.5,1.005,123.456789,0.3333333333333333,45123.6789,1234567.891)
$wb=$a.Workbooks.Add(); $s1=$wb.Worksheets.Item(1); $s1.Name='S1'; $s2=$wb.Worksheets.Add([Type]::Missing,$s1); $s2.Name='S2'
$n=$fmts.Count*$consts.Count
function Bits($v){ if($v -is [double]){ '{0:x16}' -f [BitConverter]::DoubleToInt64Bits($v) } elseif($v -is [int]){ "err:$v" } else { "t:$v" } }
$rows=New-Object System.Collections.Generic.List[string]
$rows.Add("stage`trow`tformat`tconst`tA_NF`tA_text`tA_bits`tB_text`tB_bits`tS2_text`tS2_bits")
$meta=[ordered]@{excel=$a.Version;build=$a.Build;cpu=(Get-CimInstance Win32_Processor|select -First 1 -Expand Name);culture=(Get-Culture).Name}
$meta|ConvertTo-Json|Set-Content "$w\pad-meta.json"
$r=1
foreach($f in $fmts){ foreach($c in $consts){ try{ $s1.Cells.Item($r,1).NumberFormat=$f; $s1.Cells.Item($r,2).NumberFormat=$f; $s2.Cells.Item($r,1).NumberFormat=$f }catch{ $rows.Add("nfERR`t$f`t$($_.Exception.Message)") }; $s1.Cells.Item($r,1).Value2=[double]$c; $s1.Cells.Item($r,2).Formula="=A$r/3"; $s2.Cells.Item($r,1).Formula="=S1!B$r*3"; $r++ } }
function Snap($stage){ for($i=1;$i -le $n;$i++){ $A=$s1.Cells.Item($i,1);$B=$s1.Cells.Item($i,2);$C=$s2.Cells.Item($i,1); $rows.Add(($stage,$i,$A.NumberFormat,"",$A.NumberFormat,$A.Text,(Bits $A.Value2),$B.Text,(Bits $B.Value2),$C.Text,(Bits $C.Value2) -join "`t")) } }
$a.Calculate()
Snap 's0-before'
$wb.PrecisionAsDisplayed=$true
$rows.Add("meta`tPrecisionAsDisplayed after set`t$($wb.PrecisionAsDisplayed)")
Snap 's1-after-enable'
$a.CalculateFull(); Snap 's2-after-calculatefull'
$r=1; foreach($f in $fmts){ foreach($c in $consts){ $s1.Cells.Item($r,1).Value2=[double]($c*1.37+0.00049999); $r++ } }
$a.Calculate(); Snap 's3-new-constants'
$r=1; for($k=0;$k -lt $fmts.Count;$k++){ $nf=$fmts[($k+1)%$fmts.Count]; foreach($c in $consts){ try{ $s1.Cells.Item($r,1).NumberFormat=$nf; $s1.Cells.Item($r,2).NumberFormat=$nf; $s2.Cells.Item($r,1).NumberFormat=$nf }catch{ $rows.Add("nfERR`t$nf`t$($_.Exception.Message)") }; $r++ } }
$a.Calculate(); Snap 's4-formats-shifted'
$p1="$w\pad-scratch.xlsx"; if(Test-Path $p1){Remove-Item $p1}
$wb.SaveAs($p1,51); $wb.Close($false)
$z=[IO.Compression.ZipFile]::OpenRead($p1) 2>$null
Add-Type -AssemblyName System.IO.Compression.FileSystem
$z=[IO.Compression.ZipFile]::OpenRead($p1); $e=$z.GetEntry('xl/workbook.xml'); $sr=New-Object IO.StreamReader($e.Open()); $xml=$sr.ReadToEnd(); $sr.Close(); $z.Dispose()
$m=[regex]::Match($xml,'<calcPr[^>]*/>'); $rows.Add("meta`tcalcPr after save (PAD true)`t$($m.Value)")
$wb=$a.Workbooks.Open($p1); $s1=$wb.Worksheets.Item('S1'); $s2=$wb.Worksheets.Item('S2')
$rows.Add("meta`tPrecisionAsDisplayed after reopen`t$($wb.PrecisionAsDisplayed)")
Snap 's5-after-reopen'
$wb.PrecisionAsDisplayed=$false
$rows.Add("meta`tPrecisionAsDisplayed after disable`t$($wb.PrecisionAsDisplayed)")
Snap 's6-after-disable'
$a.CalculateFull(); Snap 's7-disable-calculatefull'
$p2="$w\pad-scratch2.xlsx"; if(Test-Path $p2){Remove-Item $p2}
$wb.SaveAs($p2,51); $wb.Close($false)
$z=[IO.Compression.ZipFile]::OpenRead($p2); $e=$z.GetEntry('xl/workbook.xml'); $sr=New-Object IO.StreamReader($e.Open()); $xml=$sr.ReadToEnd(); $sr.Close(); $z.Dispose()
$rows.Add("meta`tcalcPr after save (PAD false)`t$([regex]::Match($xml,'<calcPr[^>]*/>').Value)")
}catch{ $rows.Add("ERROR`t$($_.Exception.Message)`t$($_.ScriptStackTrace)") }
finally{ $rows|Set-Content "$w\pad-matrix.tsv" -Encoding utf8; try{$a.Quit()}catch{}; Start-Sleep 3; $pr=Get-Process -Id $xp -ea 0; if($pr){Stop-Process -Id $xp} }


