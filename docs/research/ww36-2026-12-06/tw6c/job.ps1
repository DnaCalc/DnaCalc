$d='C:\Work\DnaCalc\codex-runs\ww36\tw6c'
$a=New-Object -ComObject Excel.Application; $a.DisplayAlerts=$false; $a.Visible=$false
$o=New-Object System.Collections.Generic.List[string]
function Try1($k,[scriptblock]$s){ try{ $v=& $s; $o.Add("$k`t$v") }catch{ $o.Add(("$k`tEXC 0x{0:X8} {1}" -f $_.Exception.HResult,($_.Exception.Message -replace '\s+',' '))) } }
$o.Add("meta`t$($a.Version) $($a.Build)")
$wb=$a.Workbooks.Add(); $null=$wb.Worksheets.Add([Type]::Missing,$wb.Worksheets.Item(1)); $wb.Worksheets.Item(1).Name='S1'; $wb.Worksheets.Item(2).Name='S2'
$tw=$wb.VBProject.VBComponents.Item('ThisWorkbook').CodeModule
$tw.AddFromString("Public Sub R2()`r`nRange(""A1"").Value2 = 42`r`nEnd Sub`r`nPublic Function R2f() As String`r`nR2f = Range(""A1"").Address(External:=True)`r`nEnd Function`r`n")
$m=$wb.VBProject.VBComponents.Add(1); $m.CodeModule.AddFromString("Public Result As String`r`nPublic Sub CallTW()`r`nOn Error Resume Next`r`nThisWorkbook.R2`r`nResult = ""err="" & Err.Number & "" "" & Err.Description & "" tw2="" & ThisWorkbook.R2f()`r`nEnd Sub`r`nPublic Function GetResult() As String`r`nGetResult = Result`r`nEnd Function`r`n")
foreach($act in 'S1','S2'){
  $wb.Worksheets.Item($act).Activate(); $wb.Worksheets.Item('S1').Range('A1').ClearContents()|Out-Null; $wb.Worksheets.Item('S2').Range('A1').ClearContents()|Out-Null
  Try1 "ThisWorkbook module unqualified Range, active=$act" { $a.Run("'$($wb.Name)'!CallTW")|Out-Null; $r=$a.Run("'$($wb.Name)'!GetResult"); "$r S1!A1=$($wb.Worksheets.Item('S1').Range('A1').Value2) S2!A1=$($wb.Worksheets.Item('S2').Range('A1').Value2)" }
}
$o | Set-Content "$d\tw6c.tsv"
# 6i: retained workbook with a sheet named History
$wb.Close($false)
$b=$a.Workbooks.Add(); $b.Worksheets.Item(1).Range('A1').Value2='hello'; $b.SaveAs("$d\hist-src.xlsx",51); $b.Close($false)
Add-Type -AssemblyName System.IO.Compression.FileSystem
Copy-Item "$d\hist-src.xlsx" "$d\hist.xlsx" -Force
$z=[IO.Compression.ZipFile]::Open("$d\hist.xlsx",'Update'); $e=$z.GetEntry('xl/workbook.xml'); $sr=New-Object IO.StreamReader($e.Open()); $x=$sr.ReadToEnd(); $sr.Close(); $x=$x -replace 'name="Sheet1"','name="History"'; $e.Delete(); $ne=$z.CreateEntry('xl/workbook.xml'); $w=New-Object IO.StreamWriter($ne.Open()); $w.Write($x); $w.Close(); $z.Dispose()
Try1 'open workbook with sheet History' { $h=$a.Workbooks.Open("$d\hist.xlsx"); $n=$h.Worksheets.Item(1).Name; $v=$h.Worksheets.Item(1).Range('A1').Value2; $h.Close($false); "opened sheetname=$n A1=$v" }
Try1 'open then Save' { $h=$a.Workbooks.Open("$d\hist.xlsx"); $h.SaveAs("$d\hist2.xlsx",51); $n=$h.Worksheets.Item(1).Name; $h.Close($false); "saved name=$n" }
$o | Set-Content "$d\tw6c.tsv"
$a.Quit()
