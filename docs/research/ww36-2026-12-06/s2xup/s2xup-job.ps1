$ErrorActionPreference='Continue'
$w='C:\Work\DnaCalc\codex-runs\ww36\s2xup'
$out=New-Object System.Collections.Generic.List[string]
function L($s){ $out.Add($s) }
Add-Type -AssemblyName System.IO.Compression.FileSystem
function SheetView($p){ $c="$p.copy.xlsx"; if(Test-Path $c){rm $c}; $script:cur.SaveCopyAs($c); $p=$c; $z=[IO.Compression.ZipFile]::OpenRead($p); try{ $e=$z.Entries|?{$_.FullName -eq 'xl/worksheets/sheet1.xml'}; $r=New-Object IO.StreamReader($e.Open()); $t=$r.ReadToEnd(); $r.Close(); ([regex]::Matches($t,'<sheetViews>.*?</sheetViews>')|%{$_.Value}) -join '' } finally{$z.Dispose()} }
$a=New-Object -ComObject Excel.Application; $a.DisplayAlerts=$false; $a.Visible=$true
L "meta`t$($a.Version) $($a.Build)"
try{
 # 1 zoom per view
 $wb=$a.Workbooks.Add(); $win=$wb.Windows.Item(1)
 $win.View=1; $win.Zoom=125; $win.View=3; $win.Zoom=140; $win.View=2; $win.Zoom=80
 $p="$w\zoom1.xlsx"; if(Test-Path $p){rm $p}; $wb.SaveAs($p,51); $script:cur=$wb; L "zoom1 saved in PBP: $(SheetView $p)"
 $wb.Close($false)
 $wb=$a.Workbooks.Open($p); $script:cur=$wb; $win=$wb.Windows.Item(1)
 L "zoom1 reopen: initial View=$($win.View) Zoom=$($win.Zoom)"
 foreach($v in 1,3,2){ $win.View=$v; L "zoom1 reopen view $v Zoom=$($win.Zoom)" }
 $win.View=2; $win.Zoom=60; $win.View=1; L "zoom1 after PBP=60 then Normal: Zoom=$($win.Zoom)"
 $wb.Save(); L "zoom1 saved again (Normal): $(SheetView $p)"
 foreach($v in 1,3,2){ $win.View=$v; L "zoom1 after resave view $v Zoom=$($win.Zoom)" }
 $wb.Close($false)
 # 12 replace with tilde
 foreach($pair in @(@('~*','/'),@('~?','/'),@('~~','/'))){
  $wb=$a.Workbooks.Add(); $ws=$wb.Worksheets.Item(1)
  $ws.Range('A1').Value2='slot*code'; $ws.Range('B1').Value2='slotXcode'; $ws.Range('C1').Formula='="slot*code"'
  $ws.Range('A2').Value2='slot?code'; $ws.Range('B2').Value2='slot~code'; $ws.Range('C2').Value2='a*b*c'
  $r=$ws.Range('A1:C2').Replace($pair[0],$pair[1],2,1,$false)
  $vals=@(); foreach($c in $ws.Range('A1:C2').Cells){ $vals+=$c.Address($false,$false)+'='+$c.Formula }
  L ("replace what=$($pair[0]) with=$($pair[1]) lookat=part ret=$r -> "+($vals -join ' | '))
  $wb.Close($false)
 }
 foreach($la in 1,2){
  $wb=$a.Workbooks.Add(); $ws=$wb.Worksheets.Item(1)
  $ws.Range('A1').Value2='axbxc'; $ws.Range('A2').Value2='ab'; $ws.Range('A3').Value2='x1y2z'; $ws.Range('A4').Value2='abcabc'
  [void]$ws.Range('A1:A4').Replace('a*b','[R]',$la,1,$false)
  $v1=@($ws.Range('A1:A4').Cells|%{$_.Formula}) -join ' | '
  $ws.Range('B1').Value2='x1y2z'; $ws.Range('B2').Value2='qq'; $ws.Range('B3').Value2='a1b'
  [void]$ws.Range('B1:B3').Replace('?','[R]',$la,1,$false)
  $v2=@($ws.Range('B1:B3').Cells|%{$_.Formula}) -join ' | '
  $ws.Range('C1').Value2='abab'; [void]$ws.Range('C1').Replace('a*','[R]',$la,1,$false)
  L "replace-span lookat=$la ('*' a*b over 4 cells): $v1 ; ('?' over 3): $v2 ; abab a*: $($ws.Range('C1').Formula)"
  $wb.Close($false)
 }
 # 3 autofill series
 foreach($seed in @(@(1),@(1,2),@(1,2,4),@('d'),@('blank'))){
  $wb=$a.Workbooks.Add(); $ws=$wb.Worksheets.Item(1)
  $n=0
  if($seed[0] -eq 'd'){ $ws.Range('A1').Value2=46000; $ws.Range('A1').NumberFormat='yyyy-mm-dd'; $n=1 } elseif($seed[0] -eq 'blank'){ $ws.Range('A2').Value2=5; $n=2 } else { $k=1; foreach($s in $seed){ $ws.Cells.Item($k,1).Value2=[double]$s; $k++ }; $n=$seed.Count }
  foreach($ty in 0,-4105,1,2,3,4,5,-4132,10){}
  $res=@()
  foreach($ty in @(@(-4105,'xlFillDefault'),@(1,'xlFillCopy'),@(2,'xlFillSeries'),@(4,'xlLinearTrend'),@(5,'xlGrowthTrend'))){
   $ws.Range('C1:C20').Clear()|Out-Null
   $src=$ws.Range("A1:A$n"); $dst=$ws.Range("A1:A$($n+4)")
   try{ $ws.Range("A1:A$n").Copy($ws.Range('C1'))|Out-Null; $s2=$ws.Range("C1:C$n"); [void]$s2.AutoFill($ws.Range("C1:C$($n+4)"),$ty[0]); $res+=($ty[1]+': '+((1..($n+4)|%{[string]$ws.Cells.Item($_,3).Text}) -join ',')) }catch{ $res+=($ty[1]+': ERR '+($_.Exception.Message -replace '\s+',' ')) }
  }
  L ("autofill seed=$($seed -join '/') n=$n :: "+($res -join ' ;; '))
  $wb.Close($false)
 }
 # 2 show objects
 $wb=$a.Workbooks.Add(); $ws=$wb.Worksheets.Item(1)
 $co=$ws.ChartObjects().Add(10,10,150,100); $sh=$ws.Shapes.AddShape(1,200,10,50,50)
 foreach($v in -4104,-4108,-4142){ try{ $wb.DisplayDrawingObjects=$v; L "showobjects set $v -> read $($wb.DisplayDrawingObjects) chart.Visible=$($co.Visible) shape.Visible=$($sh.Visible)" }catch{ L "showobjects set $v ERR $($_.Exception.Message -replace '\s+',' ')" }
  $p="$w\showobj$v.xlsx"; if(Test-Path $p){rm $p}; $wb.SaveAs($p,51); $cp="$p.copy.xlsx"; if(Test-Path $cp){rm $cp}; $wb.SaveCopyAs($cp); $z=[IO.Compression.ZipFile]::OpenRead($cp); $e=$z.Entries|?{$_.FullName -eq 'xl/workbook.xml'}; $r=New-Object IO.StreamReader($e.Open()); $t=$r.ReadToEnd(); $r.Close(); $z.Dispose(); L "  saved workbookPr: $(([regex]::Match($t,'<workbookPr[^>]*>')).Value)"; }
 $wb.Close($false)
}catch{ L "FATAL $($_.Exception.Message)" }
$out|Set-Content "$w\s2xup.tsv" -Encoding utf8
$a.Quit()




