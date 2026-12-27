Attribute VB_Name = "ChartLineQuestions"
Option Explicit
Private story As String
Private Sub Note(ByVal what As String, ByVal answer As String)
 Print #8, story & vbTab & what & vbTab & Replace(Replace(answer, vbCr, "<cr>"), vbLf, "<lf>")
End Sub
Private Function Failed() As String
 Failed = "error " & Err.Number & " " & Err.Description
End Function
Private Function Fact(ByVal o As Object, ByVal member As String) As String
 Dim v As Variant
 On Error GoTo No
 v = CallByName(o, member, VbGet)
 If VarType(v) = vbSingle Or VarType(v) = vbDouble Then Fact = Format$(v, "0.####") Else Fact = CStr(v)
 Exit Function
No:
 Fact = Failed()
End Function
' What the outline of a part answers, by its older and by its newer object.
Private Function Outline(ByVal o As Object) As String
 Dim b As Object, l As Object
 On Error GoTo No
 Set b = o.Border: Set l = o.Format.Line
 Outline = "Border " & Fact(b, "Color") & "/" & Fact(b, "ColorIndex") & "/" & Fact(b, "Weight") & "/" & Fact(b, "LineStyle")
 Outline = Outline & ", Line " & Fact(l, "Visible") & "/" & Fact(l, "Weight") & "/" & Fact(l, "DashStyle") & "/" & Fact(l.ForeColor, "RGB")
 Exit Function
No:
 Outline = Outline & Failed()
End Function
Private Function Inside(ByVal o As Object) As String
 On Error GoTo No
 Inside = "Interior " & Fact(o.Interior, "Color") & "/" & Fact(o.Interior, "ColorIndex") & "/" & Fact(o.Interior, "Pattern")
 Inside = Inside & ", Fill " & Fact(o.Format.Fill, "Visible") & "/" & Fact(o.Format.Fill.ForeColor, "RGB")
 Exit Function
No:
 Inside = Inside & Failed()
End Function
' The error of the statement before, which the functions above would clear.
Private Function Caught() As String
 If Err.Number <> 0 Then Caught = Failed() & ", "
 Err.Clear
End Function
Private Sub Told(ByVal what As String, ByVal why As String, ByVal rest As String)
 Note what, why & rest
 Err.Clear
End Sub
Private Sub AskLines(ByVal o As Object, ByVal bars As Boolean)
 Dim answer As Variant
 On Error Resume Next
 Note "names", TypeName(o) & ", " & Fact(o, "Name") & ", in " & TypeName(o.Parent) & ", by " & Fact(o, "Creator"): Err.Clear
 Note "at first", Outline(o): Err.Clear
 If bars Then Note "inside at first", Inside(o): Err.Clear
 o.Border.Color = RGB(0, 0, 255): Told "Border.Color", Caught(), Outline(o)
 o.Border.Weight = xlMedium: Told "Border.Weight", Caught(), Outline(o)
 o.Border.LineStyle = xlDash: Told "Border.LineStyle", Caught(), Outline(o)
 o.Border.LineStyle = xlNone: Told "Border.LineStyle = xlNone", Caught(), Outline(o)
 o.Format.Line.Visible = msoTrue: Told "Format.Line.Visible", Caught(), Outline(o)
 o.Format.Line.ForeColor.RGB = RGB(255, 0, 0): Told "Format.Line.ForeColor", Caught(), Outline(o)
 o.Format.Line.Weight = 2.25: Told "Format.Line.Weight", Caught(), Outline(o)
 o.Format.Line.DashStyle = msoLineSysDot: Told "Format.Line.DashStyle", Caught(), Outline(o)
 If bars Then
  o.Interior.Color = RGB(0, 128, 0): Told "Interior.Color", Caught(), Inside(o)
  o.Format.Fill.ForeColor.RGB = RGB(10, 20, 30): Told "Format.Fill.ForeColor", Caught(), Inside(o)
  o.Format.Fill.Visible = msoFalse: Told "Format.Fill.Visible = False", Caught(), Inside(o)
  o.Interior.ColorIndex = 6: Told "Interior.ColorIndex", Caught(), Inside(o)
 End If
 answer = o.Select: Told "Select", Caught(), CStr(answer) & " " & TypeName(Selection)
End Sub
Private Sub AskGroups()
 Dim w As Workbook, t As Worksheet, c As Chart, g As ChartGroup, i As Long, answer As Variant
 Set w = Workbooks.Add: Set t = w.Worksheets(1)
 For i = 1 To 4: t.Cells(i, 1).Value = "n" & i: t.Cells(i, 2).Value = i * 2: t.Cells(i, 3).Value = 9 - i * 2: Next
 Set c = t.ChartObjects.Add(200, 10, 360, 240).Chart: c.ChartType = xlLine: c.SetSourceData t.Range("A1:C4"): Set g = c.ChartGroups(1)
 g.HasDropLines = True: story = "drop lines": AskLines g.DropLines, False
 g.HasHiLoLines = True: story = "high-low lines": AskLines g.HiLoLines, False
 g.HasUpDownBars = True: story = "up bars": AskLines g.UpBars, True
 story = "down bars": Note "after the up bars", Outline(g.DownBars) & ", " & Inside(g.DownBars): AskLines g.DownBars, True
 story = "groups"
 On Error Resume Next
 Note "gap at first", Fact(g, "GapWidth"): Err.Clear
 g.HasDropLines = False: g.HasDropLines = True: Told "drop lines taken away and put back", Caught(), Outline(g.DropLines)
 answer = g.HiLoLines.Delete: Told "HiLoLines.Delete", Caught(), CStr(answer) & " " & g.HasHiLoLines
 g.HasHiLoLines = True: Told "high-low lines put back", Caught(), Outline(g.HiLoLines)
 answer = g.UpBars.Delete: Told "UpBars.Delete", Caught(), CStr(answer) & " " & g.HasUpDownBars
 g.HasUpDownBars = True: Told "bars put back", Caught(), Outline(g.UpBars) & ", " & Inside(g.UpBars)
 g.HasUpDownBars = False
 c.ChartType = xlColumnClustered: Told "DropLines of columns", Caught(), ""
 Note "DropLines of columns", TypeName(c.ChartGroups(1).DropLines) & " " & Failed(): Err.Clear
 On Error GoTo 0
 Set c = t.ChartObjects.Add(200, 260, 360, 240).Chart: c.ChartType = xlLine: c.SetSourceData t.Range("A1:C4"): Set g = c.ChartGroups(1)
 g.HasDropLines = True: g.DropLines.Border.Color = RGB(255, 0, 0): g.HasUpDownBars = True: g.UpBars.Interior.Color = RGB(0, 200, 0): g.DownBars.Format.Fill.ForeColor.RGB = RGB(200, 0, 0)
 g.HasHiLoLines = True: g.HiLoLines.Format.Line.Weight = 3
 w.SaveAs ThisWorkbook.Path & Application.PathSeparator & "ChartLines.xlsx", 51: w.Close False
End Sub
Private Function Labels(ByVal a As Axis) As String
 Labels = "Offset " & Fact(a.TickLabels, "Offset") & ", Alignment " & Fact(a.TickLabels, "Alignment") & ", MultiLevel " & Fact(a.TickLabels, "MultiLevel")
End Function
Private Sub AskLabels()
 Dim w As Workbook, t As Worksheet, c As Chart, a As Axis, i As Long, k As Long, one As Variant
 Set w = Workbooks.Add: Set t = w.Worksheets(1)
 For i = 1 To 4: t.Cells(i, 1).Value = IIf(i Mod 2 = 1, "g" & i, ""): t.Cells(i, 2).Value = "n" & i: t.Cells(i, 3).Value = i * 2: Next
 For k = 1 To 2
  Set c = t.ChartObjects.Add(200, 10 + 260 * (k - 1), 360, 240).Chart: c.ChartType = xlColumnClustered: c.SetSourceData t.Range(IIf(k = 1, "B1:C4", "A1:C4"))
  story = "axis labels, " & IIf(k = 1, "one level", "two levels")
  Set a = c.Axes(xlCategory)
  On Error Resume Next
  Note "at first", Labels(a): Err.Clear
  a.TickLabels.Offset = 250: Told "Offset = 250", Caught(), Labels(a)
  a.TickLabels.Offset = 0: Told "Offset = 0", Caught(), Labels(a)
  a.TickLabels.Offset = 1000: Told "Offset = 1000", Caught(), Labels(a)
  a.TickLabels.Offset = 1001: Told "Offset = 1001", Caught(), Labels(a)
  a.TickLabels.Offset = -1: Told "Offset = -1", Caught(), Labels(a)
  For Each one In Array(xlLeft, xlRight, xlCenter, xlGeneral, xlJustify)
   a.TickLabels.Alignment = one: Told "Alignment = " & one, Caught(), Labels(a)
  Next
  a.TickLabels.MultiLevel = False: Told "MultiLevel = False", Caught(), Labels(a)
  a.TickLabels.MultiLevel = True: Told "MultiLevel = True", Caught(), Labels(a)
  Note "of the value axis", Labels(c.Axes(xlValue)): Err.Clear
  c.Axes(xlValue).TickLabels.Offset = 50: Told "Offset of the value axis", Caught(), Labels(c.Axes(xlValue))
  c.Axes(xlValue).TickLabels.Alignment = xlLeft: Told "Alignment of the value axis", Caught(), Labels(c.Axes(xlValue))
  c.Axes(xlValue).TickLabels.MultiLevel = False: Told "MultiLevel of the value axis", Caught(), Labels(c.Axes(xlValue))
  a.TickLabels.Offset = 300: a.TickLabels.Alignment = xlRight: a.TickLabels.MultiLevel = False: Err.Clear
  On Error GoTo 0
 Next
 w.SaveAs ThisWorkbook.Path & Application.PathSeparator & "AxisLabels.xlsx", 51: w.Close False
End Sub
' ClearFormats of trendlines and error bars.
Private Sub AskClear()
 Dim w As Workbook, t As Worksheet, c As Chart, s As Series, o As Object, i As Long, k As Long, answer As Variant
 Set w = Workbooks.Add: Set t = w.Worksheets(1)
 For i = 1 To 4: t.Cells(i, 1).Value = "n" & i: t.Cells(i, 2).Value = i * 2: Next
 Set c = t.ChartObjects.Add(200, 10, 360, 240).Chart: c.ChartType = xlColumnClustered: c.SetSourceData t.Range("A1:B4"): Set s = c.SeriesCollection(1)
 s.Trendlines.Add xlLinear: s.HasErrorBars = True
 For k = 1 To 2
  story = "ClearFormats, " & IIf(k = 1, "trendline", "error bars")
  If k = 1 Then Set o = s.Trendlines(1) Else Set o = s.ErrorBars
  On Error Resume Next
  Note "at first", Outline(o): Err.Clear
  o.Format.Line.ForeColor.RGB = RGB(255, 0, 0): o.Format.Line.Weight = 3: o.Format.Line.DashStyle = msoLineSysDot: Told "painted", Caught(), Outline(o)
  answer = Empty: answer = o.ClearFormats: Told "ClearFormats", Caught(), TypeName(answer) & " " & CStr(answer) & ", " & Outline(o)
  On Error GoTo 0
 Next
 w.Close False
End Sub
Private Sub Part(ByVal which As Long)
 On Error GoTo Stopped
 If which = 1 Then AskGroups
 If which = 2 Then AskLabels
 If which = 3 Then AskClear
 Exit Sub
Stopped:
 Note "stopped", Failed()
End Sub
Public Sub AskChartLines()
 Dim i As Long
 Open ThisWorkbook.Path & Application.PathSeparator & "chart-line-questions.tsv" For Output As #8 Len = 1
 Application.DisplayAlerts = False
 For i = 1 To 3: Part i: Next
 Application.DisplayAlerts = True
 Close #8
End Sub
