$ErrorActionPreference='Continue'
$w='C:\Work\DnaCalc\codex-runs\ww36'; $scratch="$w\cmh1-scratch"; New-Item -ItemType Directory -Force $scratch|Out-Null
Add-Type -AssemblyName System.IO.Compression.FileSystem
$sig=Add-Type -MemberDefinition '[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);' -Name W -Namespace N -PassThru
$excel=New-Object -ComObject Excel.Application; $excel.DisplayAlerts=$false; $excel.Visible=$false
[uint32]$xp=0; [void]$sig::GetWindowThreadProcessId([IntPtr]$excel.Hwnd,[ref]$xp)
function Raw($v){ if($v -eq $null){'null'} elseif($v -is [double]){ 'R8:{0:x16}({1})' -f [BitConverter]::DoubleToInt64Bits($v),$v } elseif($v -is [int]){ "I4:$v" } else { $v.GetType().Name+":[$v]" } }
function ZipText($path,$entry){ try{ $z=[IO.Compression.ZipFile]::OpenRead($path); $e=$z.GetEntry($entry); if(-not $e){$z.Dispose();return $null}; $sr=New-Object IO.StreamReader($e.Open()); $t=$sr.ReadToEnd(); $sr.Close(); $z.Dispose(); return $t }catch{ return "ERR $($_.Exception.Message)" } }
function ZipNames($path){ try{ $z=[IO.Compression.ZipFile]::OpenRead($path); $n=$z.Entries|%{$_.FullName}; $z.Dispose(); $n }catch{@()} }
try{
 "excel $($excel.Version) $($excel.Build)" | Set-Content "$w\cmh1-meta.txt"
 # ---- A) Interior PatternColor / PatternColorIndex
 $out=New-Object System.Collections.Generic.List[string]
 $cases=@(@{fill=$null;property='PatternColor';value=255},@{fill=65280;property='PatternColor';value=255},@{fill=$null;property='PatternColorIndex';value=3},@{fill=65280;property='PatternColorIndex';value=3},@{fill=65280;property='PatternColorIndex';value=-4105},@{fill=65280;property='PatternColorIndex';value=-4142},@{fill=$null;property='PatternColorIndex';value=-4105},@{fill=$null;property='PatternColorIndex';value=-4142})
 function ReadI($cell){ $i=$cell.Interior; ('Pattern={0} Color={1} ColorIndex={2} PatternColor={3} PatternColorIndex={4}' -f (Raw $i.Pattern),(Raw $i.Color),(Raw $i.ColorIndex),(Raw $i.PatternColor),(Raw $i.PatternColorIndex)) }
 for($n=0;$n -lt $cases.Count;$n++){ $c=$cases[$n]; $p=$c.property; $book=$excel.Workbooks.Add(); $cell=$book.Worksheets.Item(1).Range('A1')
  if($c.fill -ne $null){ $cell.Interior.Color=$c.fill }
  $before=ReadI $cell; $res=''
  try{ $cell.Interior.$p=$c.value; $after=ReadI $cell; $path="$scratch\interior-$n.xlsx"; if(Test-Path $path){Remove-Item $path}; $book.SaveAs($path,51); $book.Close($false); $book=$excel.Workbooks.Open($path,0,$true); $re=ReadI ($book.Worksheets.Item(1).Range('A1')); $fills=[regex]::Match((ZipText $path 'xl/styles.xml'),'<fills.*?</fills>').Value; $res="after: $after`n  reopened: $re`n  fills: $fills" }
  catch{ $res="ERR HResult=0x{0:X8} {1}" -f $_.Exception.HResult,($_.Exception.Message -replace '\s+',' ') }
  finally{ try{$book.Close($false)}catch{} }
  $out.Add("case $n fill=$($c.fill) $p=$($c.value)`n  before: $before`n  $res") }
 $out|Set-Content "$w\cmh1-interior.txt"
 # ---- B) ColumnWidth / RowHeight
 $o2=New-Object System.Collections.Generic.List[string]
 $o2.Add("normalFont`tkind`tinput`tget_after_set`tColumns.Width/RowHeight`thidden`tnote")
 foreach($f in @(@('Aptos Narrow',11),@('Calibri',11),@('Arial',10),@('Times New Roman',12))){
  $book=$excel.Workbooks.Add(); $ws=$book.Worksheets.Item(1)
  try{ $st=$book.Styles.Item('Normal'); $st.Font.Name=$f[0]; $st.Font.Size=$f[1] }catch{ $o2.Add("$($f[0])`tfont`tERR`t$($_.Exception.Message)"); }
  $tag="$($f[0]) $($f[1])"
  foreach($v in 0,0.125,0.5,0.99,1,8.43,8.5,255,255.01){ $col=$ws.Columns.Item(3)
   try{ $col.ColumnWidth=[double]$v; $g=$col.ColumnWidth; $o2.Add("$tag`tColumnWidth`t$v`t$(Raw $g)`tWidth=$(Raw $col.Width)`tHidden=$($col.Hidden)`t") }catch{ $o2.Add("$tag`tColumnWidth`t$v`tERR 0x{0:X8} $($_.Exception.Message -replace '\s+',' ')`t`t`t" -f $_.Exception.HResult) } }
  foreach($v in 0,0.1,0.5,1,12.75,15,409,409.5,409.51,410){ $row=$ws.Rows.Item(3)
   try{ $row.RowHeight=[double]$v; $g=$row.RowHeight; $o2.Add("$tag`tRowHeight`t$v`t$(Raw $g)`t`tHidden=$($row.Hidden)`t") }catch{ $o2.Add("$tag`tRowHeight`t$v`tERR 0x{0:X8} $($_.Exception.Message -replace '\s+',' ')`t`t`t" -f $_.Exception.HResult) } }
  # hidden/re-show
  $col=$ws.Columns.Item(5); $col.ColumnWidth=12; $col.Hidden=$true; $o2.Add("$tag`thide`tcol E width12 hidden`tColumnWidth=$(Raw $col.ColumnWidth)`tWidth=$(Raw $col.Width)`tHidden=$($col.Hidden)`t"); $col.Hidden=$false; $o2.Add("$tag`treshow`tcol E`tColumnWidth=$(Raw $col.ColumnWidth)`tWidth=$(Raw $col.Width)`tHidden=$($col.Hidden)`t")
  $col=$ws.Columns.Item(6); $col.ColumnWidth=0; $o2.Add("$tag`tzero`tcol F width0`tColumnWidth=$(Raw $col.ColumnWidth)`t`tHidden=$($col.Hidden)`t"); $col.Hidden=$false; $o2.Add("$tag`tzero-reshow`tcol F Hidden=false`tColumnWidth=$(Raw $col.ColumnWidth)`t`tHidden=$($col.Hidden)`t")
  $row=$ws.Rows.Item(7); $row.RowHeight=20; $row.Hidden=$true; $o2.Add("$tag`trow-hide`trow 7 h20 hidden`tRowHeight=$(Raw $row.RowHeight)`t`tHidden=$($row.Hidden)`t"); $row.Hidden=$false; $o2.Add("$tag`trow-reshow`trow 7`tRowHeight=$(Raw $row.RowHeight)`t`tHidden=$($row.Hidden)`t")
  # mixed / multi-area
  $ws.Columns.Item(8).ColumnWidth=10; $ws.Columns.Item(9).ColumnWidth=20
  $o2.Add("$tag`tmixed`tH:I`tColumnWidth=$(Raw $ws.Range('H:I').ColumnWidth)`tWidth=$(Raw $ws.Range('H:I').Width)`t`t")
  $o2.Add("$tag`tmulti-area`tH:H,J:J`tColumnWidth=$(Raw $ws.Range('H:H,J:J').ColumnWidth)`t`t`t")
  $ws.Rows.Item(10).RowHeight=20; $ws.Rows.Item(11).RowHeight=30
  $o2.Add("$tag`tmixed-rows`t10:11`tRowHeight=$(Raw $ws.Range('10:11').RowHeight)`tHeight=$(Raw $ws.Range('10:11').Height)`t`t")
  $o2.Add("$tag`tmulti-area-rows`t10:10,12:12`tRowHeight=$(Raw $ws.Range('10:10,12:12').RowHeight)`t`t`t")
  $book.Close($false) }
 $o2|Set-Content "$w\cmh1-colwidth.tsv"
 # ---- C) MergeArea
 $o3=New-Object System.Collections.Generic.List[string]
 $book=$excel.Workbooks.Add(); $ws=$book.Worksheets.Item(1)
 foreach($pass in 'plain','merged'){
  if($pass -eq 'merged'){ $ws.Range('B2:C3').Merge(); $ws.Range('E5:F6').Merge() }
  foreach($addr in 'B2','B2:C3','B2:D4','B2:C3,E5:F6','E5','A1:B2'){
   $r="$pass $addr : "
   try{ $a=$ws.Range($addr).MergeArea; $r+="ok Address=$($a.Address($false,$false)) Nothing=$($a -eq $null)" }catch{ $r+="ERR 0x{0:X8} {1} Nothing=true" -f $_.Exception.HResult,($_.Exception.Message -replace '\s+',' ') }
   try{ $r+=" | MergeCells=$(Raw $ws.Range($addr).MergeCells)" }catch{ $r+=" | MergeCells ERR" }
   $o3.Add($r) } }
 $book.Close($false); $o3|Set-Content "$w\cmh1-mergearea.txt"
 # ---- D) hyperlinks and worksheet copy
 $o4=New-Object System.Collections.Generic.List[string]
 $src=$excel.Workbooks.Add(-4167); $first=$src.Worksheets.Item(1); $second=$src.Worksheets.Add([Type]::Missing,$first); $first.Name='Source'; $second.Name='Other'
 $first.Range('D1').Value2='keep me'
 [void]$first.Hyperlinks.Add($first.Range('A1'),'',"'Source'!D1",'',"self"); [void]$first.Hyperlinks.Add($first.Range('A2'),'',"'Other'!D1",'',"other"); [void]$first.Hyperlinks.Add($first.Range('A3'),'https://example.invalid/report#total','','',"web"); [void]$first.Hyperlinks.Add($first.Range('A4'),'other.xlsx','','',"relative")
 [void]$first.Hyperlinks.Add($first.Range('A5'),'','','tip text','withtip')
 function DumpLinks($label,$sheet){ foreach($l in $sheet.Hyperlinks){ $o4.Add("$label | Address=[$($l.Address)] SubAddress=[$($l.SubAddress)] Text=[$($l.TextToDisplay)] ScreenTip=[$($l.ScreenTip)] Range=$($l.Range.Address($false,$false))") }; $o4.Add("$label | count=$($sheet.Hyperlinks.Count) sheet=$($sheet.Name)") }
 DumpLinks 'source-before-copy' $first
 $first.Copy([Type]::Missing,$first); $copy=$src.ActiveSheet; DumpLinks 'copy-after-itself' $copy
 $first.Copy(); $nb=$excel.ActiveWorkbook; $nbs=$nb.ActiveSheet; DumpLinks 'copy-to-new-workbook' $nbs
 $p1="$scratch\hl-source.xlsx"; $p2="$scratch\hl-newwb.xlsx"; foreach($p in $p1,$p2){ if(Test-Path $p){Remove-Item $p} }
 $nb.SaveAs($p2,51); $nb.Close($false); $src.SaveAs($p1,51); $src.Close($false)
 foreach($p in $p1,$p2){ $b=$excel.Workbooks.Open($p,0,$true); foreach($s in $b.Worksheets){ DumpLinks "reopen $(Split-Path $p -Leaf)/$($s.Name)" $s }; $b.Close($false)
  foreach($n in (ZipNames $p)|?{ $_ -match 'worksheets/(_rels/)?sheet\d+\.xml(\.rels)?$' }){ $t=ZipText $p $n; if($n -match '\.rels$'){ $o4.Add("PART $(Split-Path $p -Leaf):$n => "+(([regex]::Matches($t,'<Relationship [^>]*Hyperlink[^>]*/>')|%{$_.Value}) -join ' ')) } else { $o4.Add("PART $(Split-Path $p -Leaf):$n => "+(([regex]::Matches($t,'<hyperlink [^>]*/>')|%{$_.Value}) -join ' ')) } } }
 $o4|Set-Content "$w\cmh1-hyperlinks.txt"
}catch{ "ERROR $($_.Exception.Message) $($_.ScriptStackTrace)" | Add-Content "$w\cmh1-error.txt" }
finally{ try{$excel.Quit()}catch{}; Start-Sleep 3; $pr=Get-Process -Id $xp -ea 0; if($pr){Stop-Process -Id $xp} }
