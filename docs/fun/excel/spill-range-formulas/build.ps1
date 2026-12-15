# Build "Spill Range (no VBA).xlsx" in an Excel Application the caller owns. Dot-source, then: Build-SpillFormulas $app $outPath
# Our own code (DNA Calc). No macros: the workbook is formulas, conditional formats and two cell checkboxes.
function Rgb([string]$h) { [Convert]::ToInt32($h.Substring(4,2) + $h.Substring(2,2) + $h.Substring(0,2), 16) }
$Ink = Rgb '1D2733'; $Muted = Rgb '66727F'; $Grid = Rgb 'E2E6EB'; $Paper = Rgb 'FBFCFD'; $White = Rgb 'FFFFFF'
$Green = Rgb '1E7B4B'; $Blue = Rgb '1F6FD1'; $Err = Rgb 'B4232A'
$PieceInk = 'p3','p1','p4','p5','p3','p0','p2' | ForEach-Object { Rgb (@{ p0='8FD3A8'; p1='FFE58A'; p2='F7A7A8'; p3='9CC3EC'; p4='C9B2EC'; p5='FFC98A' }[$_]) }

function Build-SpillFormulas($app, [string]$out) {
  $wb = $app.Workbooks.Add(-4167)
  $s = $wb.Worksheets.Item(1); $s.Name = 'Spill Range'
  $e = $wb.Worksheets.Add([Type]::Missing, $s); $e.Name = 'Engine'
  $app.Iteration = $true; $app.MaxIterations = 1; $app.MaxChange = 0.001
  $app.Calculation = -4135

  # names
  $name = $null; $body = @()
  foreach ($line in @(Get-Content (Join-Path $PSScriptRoot 'names.txt') -Encoding utf8) + '') {
    if ($line.StartsWith('#')) { continue }
    if ($line -match '^(\S+) :=$') { $name = $Matches[1]; $body = @(); continue }
    if ($line -eq '') {
      if ($name) { try { [void]$wb.Names.Add($name, '=' + ($body -join "`n")) } catch { throw "name ${name}: $($_.Exception.Message)" } }
      $name = $null; continue
    }
    $body += $line
  }

  # look
  foreach ($w in $s, $e) { $w.Cells.Interior.Color = $Paper; $w.Cells.Font.Name = 'Segoe UI'; $w.Cells.Font.Size = 10; $w.Cells.Font.Color = $Ink }
  $s.Rows('1:20').RowHeight = 24
  $s.Columns('A:J').ColumnWidth = 5.14; $s.Columns('K').ColumnWidth = 1.29; $s.Columns('L:Q').ColumnWidth = 4.43
  $well = $s.Range('A1:J20')
  $well.Interior.ColorIndex = -4142; $well.Font.Name = 'Consolas'; $well.HorizontalAlignment = -4152; $well.VerticalAlignment = -4108; $s.Range('A1:J1').ShrinkToFit = $true
  function Box($addr) { $g = $s.Range($addr); $g.Interior.Color = $White; foreach ($i in 7..10) { $g.Borders.Item($i).LineStyle = 1; $g.Borders.Item($i).Weight = 2; $g.Borders.Item($i).Color = $Grid } }
  function Text($addr, $f, $font, $size, $bold, $colour) {
    $g = $s.Range($addr); $g.Merge(); $g.HorizontalAlignment = -4131; $g.VerticalAlignment = -4108; $g.IndentLevel = 1
    $g.Font.Name = $font; $g.Font.Size = $size; $g.Font.Bold = $bold; $g.Font.Color = $colour
    $g.Cells.Item(1, 1).Formula2 = $f
  }
  Text 'L1:Q2' 'Spill Range' 'Segoe UI Black' 26 $false $Ink
  $s.Range('L1').IndentLevel = 0; $s.Range('L1').Characters(7, 5).Font.Color = $Blue
  Box 'L3:Q7'; Box 'L9:Q11'; Box 'L13:Q15'; Box 'L17:Q17'; Box 'L18:Q18'
  Text 'L3:Q3' 'NEXT FORMULA' 'Segoe UI Semibold' 8 $false $Muted
  Text 'L9:Q9' 'SCORE' 'Segoe UI Semibold' 8 $false $Muted
  Text 'L13:Q13' "ROWS SUMMED $([char]183) LEVEL" 'Segoe UI Semibold' 8 $false $Muted

  # engine: the clock, the cursor and one cell that refers to itself
  $e.Columns('A').ColumnWidth = 16; $e.Columns('B').ColumnWidth = 22; $e.Columns('C').ColumnWidth = 58; $e.Columns('D').ColumnWidth = 3; $e.Columns('E:N').ColumnWidth = 3.6
  $rows = @(
    @(1, 'Engine', '', 'The whole game without VBA. Each F9 recalculates B5 once (iterative calculation, 1 iteration).'),
    @(2, 'Clock', '=NOW()', 'Pieces fall by real time, so holding F9 does not change the speed.'),
    @(3, 'Cursor row', '=CELL("row")', 'With no reference CELL reports the selected cell. Moving it up turns the piece, down drops it.'),
    @(4, 'Cursor column', '=CELL("col")', 'The piece moves to the selected column.'),
    @(5, 'State', '', 'The only circular reference: the next state is worked out from this cell''s own last value.'),
    @(6, 'Blocked', '=SEQUENCE(2)', 'A real #SPILL!: B7 is in the way. The game shows this error when a new piece has no room.'),
    @(7, '', 'in the way', ''),
    @(9, 'Names', '', 'Formulas > Name Manager lists the LAMBDAs: Piece.*, Well.*, State.* and View.*.'))
  foreach ($x in $rows) { $e.Cells.Item($x[0], 1).Value2 = $x[1]; if ($x[2]) { $e.Cells.Item($x[0], 2).Formula2 = $x[2] }; $e.Cells.Item($x[0], 3).Value2 = $x[3] }
  $e.Range('A1:A9').Font.Bold = $true; $e.Range('B2').NumberFormat = 'hh:mm:ss.00'; $e.Range('B2:B7').HorizontalAlignment = -4131
  $e.Range('C1:C9').WrapText = $true; $e.Range('C1:C9').Font.Color = $Muted; $e.Range('A1:C9').VerticalAlignment = -4160

  $e.Range('E5').Value2 = 'What each cell of the well shows: 1-7 landed, 11-17 falling, 20 landing place, 30 being summed, 40 #SPILL!'
  $e.Range('E5:N5').Merge(); $e.Range('E5').WrapText = $true; $e.Rows(5).RowHeight = 54; $e.Range('E5').Font.Color = $Muted; $e.Range('E5').VerticalAlignment = -4160

  # checkboxes
  $s.Range('L17:L18').Value2 = $false; $s.Range('L17').Value2 = $true
  $script:checkbox = 'ok'
  try { $s.Range('L17:L18').CellControl.SetCheckbox() } catch { $script:checkbox = $_.Exception.Message }
  $s.Range('L17:L18').HorizontalAlignment = -4108
  Text 'M17:Q17' 'Outlines: show the landing' 'Segoe UI' 8 $false $Ink
  Text 'M18:Q18' 'New sheet: click to start again' 'Segoe UI' 8 $false $Ink
  $s.Range('M17').IndentLevel = 0; $s.Range('M18').IndentLevel = 0

  $e.Range('B5').Formula2 = "=State.Next(B5,'Spill Range'!L18,B3,B4,B2)"
  $e.Range('B5').WrapText = $false
  # below and right of B5: a circular calculation runs top to bottom, and this must see the new state
  $e.Range('E6').Formula2 = "=View.Map(B5,'Spill Range'!L17)"
  $s.Range('A1').Formula2 = '=View.Cells(Engine!B5,Engine!B6)'
  $st = 'TEXTSPLIT(Engine!B5,"|")'
  Text 'L4:Q4' "=LET(h,$st,Piece.Formula(Piece.Kind(--INDEX(h,2),INDEX(h,3)+1),0,INDEX(h,3)+1))" 'Consolas' 8 $false $Muted
  $s.Range('L4:Q4').WrapText = $true
  $s.Range('M5').Formula2 = '=View.Next(Engine!B5)'; $s.Range('M5:P7').NumberFormat = ';;;'
  Text 'L10:Q10' "=--INDEX($st,4)" 'Consolas' 15 $true $Ink; $s.Range('L10').NumberFormat = '#,##0'
  Text 'L11:Q11' '="bits "&View.Bits(L10)' 'Consolas' 9 $false $Muted
  Text 'L14:Q14' "=LET(h,$st,INDEX(h,5)&`" $([char]183) `"&1+INT(INDEX(h,5)/8))" 'Consolas' 15 $true $Ink
  Text 'L15:Q15' "=INDEX($st,12)" 'Consolas' 9 $false $Muted
  $l = [char]0x2190; $u = [char]0x2191; $r = [char]0x2192; $d = [char]0x2193
  $help = "Hold F9 to run. Arrow keys steer, then F9: $l $r move, $u turns, $d drops a row, Ctrl+$d drops it all. Select outside the well to pause."
  Text 'L19:Q21' ('=IFERROR(LET(h,' + $st + ',k,Piece.Kind(--INDEX(h,2),--INDEX(h,3)),IF(INDEX(h,11)="3","#SPILL! Spill range isn''t blank. "&Piece.Formula(k,0,INDEX(h,3))&" at "&CHAR(65+INDEX(h,7))&"1 wanted cells that were already full. Tick New sheet.","' + $help + '")),"Turn on File > Options > Formulas > Enable iterative calculation, with 1 iteration, then press F9.")') 'Segoe UI' 8 $false $Muted
  $s.Range('L19').WrapText = $true; $s.Range('L19').VerticalAlignment = -4160; $s.Rows(21).RowHeight = 24

  # colours
  $s.Activate(); $s.Range('A1').Select() | Out-Null
  function Cf($rng, $f, [scriptblock]$fmt) { $c = $rng.FormatConditions.Add(2, 0, $f); $c.StopIfTrue = $false; & $fmt $c }
  Cf $well '=Engine!E6=40' { param($c) $c.Font.Color = $Err; $c.Font.Bold = $true }
  Cf $well '=Engine!E6=30' { param($c) $c.Interior.Color = $Green; $c.Font.Color = $White }
  Cf $well '=INT(Engine!E6/10)=1' { param($c) $c.Font.Bold = $true }
  foreach ($k in 0, 1, 2, 3, 5, 6) {
    $t = if ($k) { "=OR(Engine!E6=$(1+$k),Engine!E6=$(11+$k))" } else { '=OR(Engine!E6=1,Engine!E6=5,Engine!E6=11,Engine!E6=15)' }
    Cf $well $t { param($c) $c.Interior.Color = $PieceInk[$k] }
  }
  Cf $well '=Engine!E6=20' { param($c) foreach ($i in -4131, -4152, -4160, -4107) { $b = $c.Borders.Item($i); $b.LineStyle = -4115; $b.Color = $Muted } }
  $nx = $s.Range('M5:P7'); $nx.Cells.Item(1, 1).Select() | Out-Null
  foreach ($k in 0..6) { Cf $nx "=M5=$(11+$k)" { param($c) $c.Interior.Color = $PieceInk[$k] } }
  Cf $nx '=M5>0' { param($c) foreach ($i in -4131, -4152, -4160, -4107) { $b = $c.Borders.Item($i); $b.LineStyle = 1; $b.Color = $Grid } }

  $app.ActiveWindow.Zoom = 100
  $s.Range('D10').Select() | Out-Null
  $app.Calculation = -4105
  $app.Calculate()
  if (Test-Path $out) { Remove-Item $out }
  $wb.SaveAs($out, 51)
  return $wb
}
