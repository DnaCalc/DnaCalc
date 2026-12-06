$d='C:\Work\DnaCalc\codex-runs\ww36\pg45'
$a=New-Object -ComObject Excel.Application; $a.DisplayAlerts=$false; $a.Visible=$false
$o=New-Object System.Collections.Generic.List[string]
function Try1($k,[scriptblock]$s){ try{ $v=& $s; $o.Add("$k`t$v") }catch{ $o.Add(("$k`tEXC 0x{0:X8} {1}" -f $_.Exception.HResult,($_.Exception.Message -replace '\s+',' '))) } }
$o.Add("meta`t$($a.Version) $($a.Build)`tprinter=$($a.ActivePrinter)")
$wb=$a.Workbooks.Add(); $ws=$wb.Worksheets.Item(1)
Try1 'PaperSize' { $ws.PageSetup.PaperSize=1; $ws.PageSetup.PaperSize }
for($r=1;$r -le 150;$r++){ $ws.Cells.Item($r,1).Value2="row $r" }
$ps=$ws.PageSetup
Try1 'HPageBreaks.Count' { $ws.HPageBreaks.Count }
Try1 'Pages.Count 3-page' { $ps.Pages.Count }
foreach($i in 0,1,2,3,4){ Try1 "Pages.Item($i).LeftHeader.Text" { $ps.Pages.Item($i).LeftHeader.Text } }
Try1 'Pages(1) default' { $ps.Pages.Item(1).CenterFooter.Text }
$ws2=$wb.Worksheets.Add(); Try1 'blank sheet Pages.Count' { $ws2.PageSetup.Pages.Count }
$ws2.Range('A1').Value2='x'; Try1 'single-cell sheet Pages.Count' { $ws2.PageSetup.Pages.Count }
foreach($dfp in $false,$true){ foreach($oe in $false,$true){
 $ps.DifferentFirstPageHeaderFooter=[int]$dfp*-1; $ps.OddAndEvenPagesHeaderFooter=[int]$oe*-1
 Try1 "flags dfp=$dfp oe=$oe FirstPage.Left" { $ps.FirstPage.LeftHeader.Text='F'; $ps.EvenPage.LeftHeader.Text='E'; $ps.CenterHeader='C'; "first=$($ps.FirstPage.LeftHeader.Text) even=$($ps.EvenPage.LeftHeader.Text) center=$($ps.CenterHeader) p1=$($ps.Pages.Item(1).LeftHeader.Text) p2=$($ps.Pages.Item(2).LeftHeader.Text) p3=$($ps.Pages.Item(3).LeftHeader.Text)" }
}}
Try1 'HeaderFooter.Text put/get' { $ps.FirstPage.CenterFooter.Text='Foo &P'; $ps.FirstPage.CenterFooter.Text }
$ps.DifferentFirstPageHeaderFooter=-1; $ps.OddAndEvenPagesHeaderFooter=-1
Try1 'save' { $wb.SaveAs("$d\pg45.xlsx",51); 'ok' }
# breaks
$ws=$wb.Worksheets.Item(2); 
Try1 'HPageBreaks auto count' { $ws.HPageBreaks.Count }
Try1 'HPageBreaks(1).Type' { $ws.HPageBreaks.Item(1).Type }
Try1 'HPageBreaks(1).Location' { $ws.HPageBreaks.Item(1).Location.Address() }
Try1 'HPageBreaks(1).Extent' { $ws.HPageBreaks.Item(1).Extent }
Try1 'set Type manual on auto' { $ws.HPageBreaks.Item(1).Type=-4135; $ws.HPageBreaks.Item(1).Type }
Try1 'auto break Delete' { $ws.HPageBreaks.Item(1).Delete(); "count=$($ws.HPageBreaks.Count)" }
Try1 'add manual HPageBreak at A20' { $null=$ws.HPageBreaks.Add($ws.Range('A20')); "count=$($ws.HPageBreaks.Count)" }
Try1 'manual break Type' { $n=$ws.HPageBreaks.Count; (1..$n|%{ "$_="+$ws.HPageBreaks.Item($_).Type+"@"+$ws.HPageBreaks.Item($_).Location.Address() }) -join ',' }
Try1 'manual Delete' { for($i=1;$i -le $ws.HPageBreaks.Count;$i++){ if($ws.HPageBreaks.Item($i).Type -eq -4135){ $ws.HPageBreaks.Item($i).Delete(); break } }; "count=$($ws.HPageBreaks.Count)" }
Try1 'VPageBreaks count' { $ws.VPageBreaks.Count }
Try1 'add VPageBreak at C1 then trailing col break at XFD1' { $null=$ws.VPageBreaks.Add($ws.Range('C1')); $null=$ws.VPageBreaks.Add($ws.Range('XFD1')); "count=$($ws.VPageBreaks.Count)" }
Try1 'VPageBreak extents' { (1..$ws.VPageBreaks.Count|%{ "$_ type="+$ws.VPageBreaks.Item($_).Type+" ext="+$ws.VPageBreaks.Item($_).Extent+" at="+$ws.VPageBreaks.Item($_).Location.Address() }) -join ';' }
Try1 'ResetAllPageBreaks' { $ws.ResetAllPageBreaks(); "h=$($ws.HPageBreaks.Count) v=$($ws.VPageBreaks.Count)" }
$wb.Close($false)
$w2=$a.Workbooks.Open("$d\pg45.xlsx")
Try1 'reopen flags' { $p=$w2.Worksheets.Item(2).PageSetup; "dfp=$($p.DifferentFirstPageHeaderFooter) oe=$($p.OddAndEvenPagesHeaderFooter) first=$($p.FirstPage.LeftHeader.Text) even=$($p.EvenPage.LeftHeader.Text)" }
$w2.Close($false)
$o | Set-Content "$d\pg45.tsv"
$a.Quit()
