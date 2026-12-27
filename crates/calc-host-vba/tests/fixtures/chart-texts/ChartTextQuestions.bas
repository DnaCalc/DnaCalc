Attribute VB_Name = "ChartTextQuestions"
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
Private Function Letters(ByVal o As Object) As String
 On Error GoTo No
 Letters = "Font " & Fact(o.Font, "Name") & "/" & Fact(o.Font, "Size") & "/" & Fact(o.Font, "Bold") & "/" & Fact(o.Font, "Italic") & "/" & Fact(o.Font, "Color") & "/" & Fact(o.Font, "ColorIndex")
 Exit Function
No:
 Letters = Letters & Failed()
End Function
Private Function AllLetters(ByVal l As Object) As String
 Dim i As Long
 For i = 1 To l.LegendEntries.Count: AllLetters = AllLetters & IIf(i > 1, "; ", "") & Letters(l.LegendEntries(i)): Next
End Function
Private Sub AskEntries()
 Dim w As Workbook, t As Worksheet, c As Chart, e As Object, i As Long, answer As Variant
 Set w = Workbooks.Add: Set t = w.Worksheets(1)
 For i = 1 To 4: t.Cells(i + 1, 1).Value = "n" & i: t.Cells(i + 1, 2).Value = i: t.Cells(i + 1, 3).Value = i * 2: t.Cells(i + 1, 4).Value = 9 - i: Next
 t.Range("B1:D1").Value = Array("one", "two", "three")
 Set c = t.ChartObjects.Add(250, 10, 360, 240).Chart: c.ChartType = xlColumnStacked: c.SetSourceData t.Range("A1:D5"): c.HasLegend = True
 story = "legend entries"
 On Error Resume Next
 Note "at first", AllLetters(c.Legend): Err.Clear
 Set e = c.Legend.LegendEntries(2)
 Note "parent", TypeName(e.Parent) & ", " & TypeName(e.Font) & " in " & TypeName(e.Font.Parent) & ", " & TypeName(e.Format): Err.Clear
 e.Font.Bold = True: e.Font.Size = 14: e.Font.Color = RGB(255, 0, 0): Told "Font of the second", Caught(), AllLetters(c.Legend)
 c.Legend.Font.Size = 8: Told "Legend.Font.Size", Caught(), AllLetters(c.Legend)
 c.Legend.Font.Color = RGB(0, 0, 255): Told "Legend.Font.Color", Caught(), AllLetters(c.Legend)
 e.Font.Italic = True: Told "Italic", Caught(), AllLetters(c.Legend)
 e.Font.ColorIndex = xlColorIndexAutomatic: Told "ColorIndex automatic", Caught(), Letters(e)
 e.Format.TextFrame2.TextRange.Font.Size = 16: Told "TextFrame2 font", Caught(), Letters(e)
 e.Format.TextFrame2.TextRange.Font.Fill.ForeColor.RGB = RGB(0, 128, 0): Told "TextFrame2 font fill", Caught(), Letters(e)
 answer = c.Legend.LegendEntries(1).Delete: Told "first deleted", Caught(), TypeName(answer) & ", " & AllLetters(c.Legend)
 answer = Empty: answer = c.Legend.LegendEntries(1).Select: Told "Select", Caught(), TypeName(answer) & " " & TypeName(Selection)
 c.HasLegend = False: c.HasLegend = True: Told "legend taken away and put back", Caught(), AllLetters(c.Legend)
 c.Legend.LegendEntries(3).Font.Size = 20: Told "size for the file", Caught(), ""
 c.Legend.LegendEntries(1).Font.Bold = True: Told "bold for the file", Caught(), ""
 story = "series lines"
 c.ChartGroups(1).HasSeriesLines = True: Told "there", Caught(), Fact(c.ChartGroups(1).SeriesLines, "Name") & ", in " & TypeName(c.ChartGroups(1).SeriesLines.Parent)
 Set e = c.ChartGroups(1).SeriesLines
 Note "at first", Outline(e): Err.Clear
 e.Border.Color = RGB(255, 0, 0): Told "Border.Color", Caught(), Outline(e)
 e.Border.Weight = xlMedium: Told "Border.Weight", Caught(), Outline(e)
 e.Border.LineStyle = xlDash: Told "Border.LineStyle", Caught(), Outline(e)
 e.Format.Line.Weight = 3: Told "Format.Line.Weight", Caught(), Outline(e)
 answer = Empty: answer = e.Select: Told "Select", Caught(), TypeName(answer) & " " & TypeName(Selection)
 answer = Empty: answer = e.Delete: Told "Delete", Caught(), TypeName(answer) & " " & c.ChartGroups(1).HasSeriesLines
 c.ChartGroups(1).HasSeriesLines = True: Told "put back", Caught(), Outline(c.ChartGroups(1).SeriesLines)
 c.ChartGroups(1).SeriesLines.Border.Color = RGB(255, 0, 0)
 On Error GoTo 0
 w.SaveAs ThisWorkbook.Path & Application.PathSeparator & "LegendEntries.xlsx", 51: w.Close False
End Sub
Private Function Looks(ByVal c As Chart) As String
 Looks = "area " & Fact(c.ChartArea.Format.Fill.ForeColor, "RGB") & ", plot " & Fact(c.PlotArea.Interior, "ColorIndex") & "/" & Fact(c.PlotArea.Interior, "Color") & ", series " & c.SeriesCollection.Count
 If c.SeriesCollection.Count > 0 Then Looks = Looks & " " & Fact(c.SeriesCollection(1).Interior, "ColorIndex") & "/" & Fact(c.SeriesCollection(1).Interior, "Color")
 If c.HasTitle Then Looks = Looks & ", title " & c.ChartTitle.Text & " " & Fact(c.ChartTitle.Font, "Size")
 Looks = Looks & ", type " & Fact(c, "ChartType") & ", legend " & c.HasLegend
End Function
Private Sub AskClears()
 Dim w As Workbook, t As Worksheet, c As Chart, i As Long, k As Long, answer As Variant, what As Variant
 Set w = Workbooks.Add: Set t = w.Worksheets(1)
 For i = 1 To 4: t.Cells(i, 1).Value = "n" & i: t.Cells(i, 2).Value = i: Next
 For Each what In Array("PlotArea.ClearFormats", "ChartArea.ClearFormats", "ChartArea.ClearContents", "ChartArea.Clear")
  story = what
  Set c = t.ChartObjects.Add(200, 10, 360, 240).Chart: c.ChartType = xlColumnClustered: c.SetSourceData t.Range("A1:B4")
  c.HasTitle = True: c.ChartTitle.Text = "Title": c.ChartTitle.Font.Size = 20: c.HasLegend = True
  c.ChartArea.Format.Fill.ForeColor.RGB = RGB(10, 20, 30): c.PlotArea.Format.Fill.ForeColor.RGB = RGB(40, 50, 60): c.SeriesCollection(1).Format.Fill.ForeColor.RGB = RGB(70, 80, 90)
  On Error Resume Next
  Note "before", Looks(c): Err.Clear
  answer = Empty
  Select Case what
  Case "PlotArea.ClearFormats": answer = c.PlotArea.ClearFormats
  Case "ChartArea.ClearFormats": answer = c.ChartArea.ClearFormats
  Case "ChartArea.ClearContents": answer = c.ChartArea.ClearContents
  Case Else: answer = c.ChartArea.Clear
  End Select
  Told "after", Caught(), TypeName(answer) & ", " & Looks(c)
  On Error GoTo 0
 Next
 w.Close False
End Sub
Private Function Corners(ByVal s As Object) As String
 Dim v As Variant, i As Long
 On Error GoTo No
 v = s.Vertices
 Corners = TypeName(v) & " " & LBound(v, 1) & " to " & UBound(v, 1) & ", " & LBound(v, 2) & " to " & UBound(v, 2) & ":"
 For i = LBound(v, 1) To UBound(v, 1): Corners = Corners & " " & Format$(v(i, 1), "0.##") & "/" & Format$(v(i, 2), "0.##"): Next
 Exit Function
No:
 Corners = Failed()
End Function
Private Sub AskShapes()
 Dim w As Workbook, t As Worksheet, b As FreeformBuilder, s As Shape, p(1 To 4, 1 To 2) As Single
 Set w = Workbooks.Add: Set t = w.Worksheets(1): story = "vertices"
 Set b = t.Shapes.BuildFreeform(msoEditingAuto, 100, 50): b.AddNodes msoSegmentLine, msoEditingAuto, 200, 50: b.AddNodes msoSegmentLine, msoEditingAuto, 200, 150: b.AddNodes msoSegmentLine, msoEditingAuto, 100, 50
 Set s = b.ConvertToShape
 Note "closed", s.Nodes.Count & " nodes, " & Corners(s)
 s.Left = 120: s.Width = 50: Note "moved and narrower", Corners(s)
 s.Rotation = 90: Note "turned", Corners(s)
 p(1, 1) = 10: p(1, 2) = 10: p(2, 1) = 60: p(2, 2) = 10: p(3, 1) = 60: p(3, 2) = 60: p(4, 1) = 90: p(4, 2) = 80
 Set s = t.Shapes.AddPolyline(p): Note "polyline", s.Nodes.Count & " nodes, " & Corners(s)
 Set s = t.Shapes.AddCurve(p): Note "curve", s.Nodes.Count & " nodes, " & Corners(s)
 Set s = t.Shapes.AddShape(msoShapeRectangle, 10, 20, 30, 40): Note "rectangle", Corners(s)
 Set s = t.Shapes.AddLine(10, 20, 30, 40): Note "line", Corners(s)
 w.Close False
End Sub
Private Function Said(ByVal o As Object, ByVal member As String, ByVal kind As VbCallType, ParamArray args() As Variant) As String
 Dim v As Variant
 On Error GoTo No
 Select Case UBound(args)
 Case -1: v = CallByName(o, member, kind)
 Case 0: v = CallByName(o, member, kind, args(0))
 Case Else: v = CallByName(o, member, kind, args(0), args(1), args(2), args(3))
 End Select
 If IsObject(v) Then Said = TypeName(v) Else Said = TypeName(v) & " " & CStr(v)
 Exit Function
No:
 Said = Failed()
End Function
Private Sub AskSmall()
 Dim w As Workbook, t As Worksheet, i As Long, n As Window
 Set w = Workbooks.Add: Set t = w.Worksheets(1): Set n = ActiveWindow: story = "right to left"
 Note "at first", Said(t, "DisplayRightToLeft", VbGet) & ", window " & Said(n, "DisplayRightToLeft", VbGet)
 t.DisplayRightToLeft = True: Note "sheet set", Said(t, "DisplayRightToLeft", VbGet) & ", window " & Said(n, "DisplayRightToLeft", VbGet)
 n.DisplayRightToLeft = False: Note "window set", Said(t, "DisplayRightToLeft", VbGet) & ", window " & Said(n, "DisplayRightToLeft", VbGet)
 t.DisplayRightToLeft = True: w.Worksheets.Add After:=t: Note "a new sheet", Said(w.Worksheets(2), "DisplayRightToLeft", VbGet) & ", first " & Said(t, "DisplayRightToLeft", VbGet)
 story = "notes in print": t.Activate
 Note "at first", Said(t.PageSetup, "PrintNotes", VbGet) & ", comments " & t.PageSetup.PrintComments & ", pages " & Said(t, "PrintedCommentPages", VbGet)
 Note "PrintNotes = True", Said(t.PageSetup, "PrintNotes", VbLet, True) & ", " & Said(t.PageSetup, "PrintNotes", VbGet) & ", comments " & t.PageSetup.PrintComments
 t.PageSetup.PrintComments = xlPrintInPlace: Note "in place", Said(t.PageSetup, "PrintNotes", VbGet)
 Note "PrintNotes = False", Said(t.PageSetup, "PrintNotes", VbLet, False) & ", comments " & t.PageSetup.PrintComments
 t.Range("A1").Value = 1: t.Range("A1").AddComment "note": t.PageSetup.PrintComments = xlPrintSheetEnd: Note "pages with a note", Said(t, "PrintedCommentPages", VbGet)
 story = "collections"
 Note "Worksheets.HPageBreaks", Said(w.Worksheets, "HPageBreaks", VbGet)
 Note "Sheets.VPageBreaks", Said(w.Sheets, "VPageBreaks", VbGet)
 Note "Workbook.CanCheckIn", Said(w, "CanCheckIn", VbMethod)
 Note "Workbooks.CanCheckOut", Said(Workbooks, "CanCheckOut", VbMethod, "C:\none.xlsx")
 Note "Windows.SyncScrollingSideBySide", Said(Windows, "SyncScrollingSideBySide", VbGet)
 Note "Windows.BreakSideBySide", Said(Windows, "BreakSideBySide", VbMethod)
 Note "Windows.ResetPositionsSideBySide", Said(Windows, "ResetPositionsSideBySide", VbMethod)
 story = "panes"
 Note "PointsToScreenPixelsX", CStr(n.ActivePane.PointsToScreenPixelsX(100) - n.PointsToScreenPixelsX(100)) & "/" & CStr(n.ActivePane.PointsToScreenPixelsY(50) - n.PointsToScreenPixelsY(50))
 n.ActivePane.ScrollIntoView 900, 900, 20, 20: Note "ScrollIntoView", n.ScrollRow & "/" & n.ScrollColumn
 n.ScrollRow = 1: n.ScrollColumn = 1
 story = "AutoComplete"
 t.Range("C1").Value = "Apple": t.Range("C2").Value = "Apricot": t.Range("C3").Value = "Banana": t.Range("C4").Value = 12: t.Range("C6").Value = "Cherry"
 Note "Ap", Said(t.Range("C5"), "AutoComplete", VbMethod, "Ap")
 Note "App", Said(t.Range("C5"), "AutoComplete", VbMethod, "App")
 Note "apr", Said(t.Range("C5"), "AutoComplete", VbMethod, "apr")
 Note "b", Said(t.Range("C5"), "AutoComplete", VbMethod, "b")
 Note "ch", Said(t.Range("C5"), "AutoComplete", VbMethod, "ch")
 Note "12", Said(t.Range("C5"), "AutoComplete", VbMethod, "12")
 Note "Banana", Said(t.Range("C5"), "AutoComplete", VbMethod, "Banana")
 Note "nothing", Said(t.Range("C5"), "AutoComplete", VbMethod, "")
 Note "not beside", Said(t.Range("C9"), "AutoComplete", VbMethod, "b")
 story = "tables"
 t.Range("E1:E3").Value = 5: t.Range("E1").Value = "head": t.ListObjects.Add xlSrcRange, t.Range("E1:E3"), , xlYes
 Note "ListObject.Refresh", Said(t.ListObjects(1), "Refresh", VbMethod)
 Note "ListObject.UpdateChanges", Said(t.ListObjects(1), "UpdateChanges", VbMethod)
 w.Close False
End Sub
Private Function Tells(ByVal o As Object) As String
 Tells = Fact(o.Interior, "Color") & "/" & Fact(o.Interior, "ColorIndex") & "/" & Fact(o.Interior, "Pattern") & ", Fill " & Fact(o.Format.Fill, "Visible") & "/" & Fact(o.Format.Fill.ForeColor, "RGB")
End Function
Private Sub AskInteriors()
 Dim w As Workbook, t As Worksheet, c As Chart, o As Object, i As Long, k As Long, kind As Variant
 Set w = Workbooks.Add: Set t = w.Worksheets(1)
 For i = 1 To 4: t.Cells(i, 1).Value = "n" & i: t.Cells(i, 2).Value = i: Next
 For Each kind In Array(xlColumnClustered, xlLine, xlPie)
  Set c = t.ChartObjects.Add(200, 10, 360, 240).Chart: c.ChartType = kind: c.SetSourceData t.Range("A1:B4")
  For k = 1 To 4
   Set o = Choose(k, c.ChartArea, c.PlotArea, c.SeriesCollection(1), c.SeriesCollection(1).Points(2))
   story = "interior of " & TypeName(o) & ", type " & kind
   On Error Resume Next
   Note "at first", Tells(o): Err.Clear
   o.Interior.ColorIndex = 6: Told "ColorIndex = 6", Caught(), Tells(o)
   o.Interior.ColorIndex = xlNone: Told "ColorIndex = xlNone", Caught(), Tells(o)
   o.Interior.Pattern = xlSolid: Told "Pattern = xlSolid", Caught(), Tells(o)
   o.Interior.Color = RGB(10, 20, 30): Told "Color", Caught(), Tells(o)
   o.Interior.Pattern = xlNone: Told "Pattern = xlNone", Caught(), Tells(o)
   o.Interior.ColorIndex = xlAutomatic: Told "ColorIndex = xlAutomatic", Caught(), Tells(o)
   o.Interior.ColorIndex = 57: Told "ColorIndex = 57", Caught(), Tells(o)
   o.Interior.ColorIndex = 2: Told "ColorIndex = 2", Caught(), Tells(o)
   On Error GoTo 0
  Next
 Next
 w.Close False
End Sub
Private Sub Part(ByVal which As Long)
 On Error GoTo Stopped
 If which = 1 Then AskEntries
 If which = 2 Then AskClears
 If which = 3 Then AskShapes
 If which = 4 Then AskSmall
 If which = 5 Then AskInteriors
 Exit Sub
Stopped:
 Note "stopped", Failed()
End Sub
Public Sub AskChartTexts()
 Dim i As Long
 Open ThisWorkbook.Path & Application.PathSeparator & "chart-text-questions.tsv" For Output As #8 Len = 1
 Application.DisplayAlerts = False
 For i = 1 To 5: Part i: Next
 Application.DisplayAlerts = True
 Close #8
End Sub
