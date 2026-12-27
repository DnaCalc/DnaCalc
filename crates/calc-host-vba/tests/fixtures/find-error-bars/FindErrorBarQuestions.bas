Attribute VB_Name = "FindErrorBarQuestions"
Option Explicit
Private story As String
Private Sub Note(ByVal what As String, ByVal answer As String)
 Print #8, story & vbTab & what & vbTab & Replace(Replace(answer, vbCr, "<cr>"), vbLf, "<lf>")
End Sub
Private Function Failed() As String
 Failed = "error " & Err.Number & " " & Err.Description
End Function
Private Function Place(ByVal r As Range) As String
 If r Is Nothing Then Place = "Nothing" Else Place = r.Address(False, False)
End Function
' Every hit of one search, with FindNext.
Private Function Hits(ByVal where As Range, ByVal what As Variant, ByVal lookIn As Long, ByVal lookAt As Long, ByVal order As Long, ByVal direction As Long) As String
 Dim r As Range, first As String, n As Long
 On Error GoTo No
 Set r = where.Find(What:=what, LookIn:=lookIn, LookAt:=lookAt, SearchOrder:=order, SearchDirection:=direction)
 If r Is Nothing Then Hits = "Nothing": Exit Function
 first = r.Address
 Do
  Hits = Hits & " " & r.Address(False, False): n = n + 1
  If direction = xlNext Then Set r = where.FindNext(r) Else Set r = where.FindPrevious(r)
  If r Is Nothing Then Exit Do
 Loop While r.Address <> first And n < 20
 Hits = Trim$(Hits)
 Exit Function
No:
 Hits = Trim$(Hits & " " & Failed())
End Function
Private Sub AskFind()
 Dim w As Workbook, s As Worksheet, i As Long
 story = "find in comments"
 Set w = Workbooks.Add: Set s = w.Worksheets(1)
 s.Range("A1:D10").Value = "x"
 s.Range("B2").AddComment "First note"
 s.Range("D1").AddComment "second Note"
 s.Range("A5").AddComment "Note": s.Range("G9").AddComment "a note on an empty cell"
 s.Range("B7").AddCommentThreaded "A threaded note": s.Range("B7").CommentThreaded.AddReply "with a reply"
 Note "part, by rows", Hits(s.Cells, "note", xlComments, xlPart, xlByRows, xlNext)
 Note "part, by columns", Hits(s.Cells, "note", xlComments, xlPart, xlByColumns, xlNext)
 Note "part, backwards", Hits(s.Cells, "note", xlComments, xlPart, xlByRows, xlPrevious)
 Note "whole", Hits(s.Cells, "note", xlComments, xlWhole, xlByRows, xlNext)
 Note "with a star", Hits(s.Cells, "*note", xlComments, xlWhole, xlByRows, xlNext)
 Note "threaded", Hits(s.Cells, "note", xlCommentsThreaded, xlPart, xlByRows, xlNext)
 Note "a reply", Hits(s.Cells, "reply", xlCommentsThreaded, xlPart, xlByRows, xlNext)
 Note "a reply among the notes", Hits(s.Cells, "reply", xlComments, xlPart, xlByRows, xlNext)
 Note "the text that stands in the cell", Hits(s.Cells, "x", xlComments, xlPart, xlByRows, xlNext)
 Note "in part of the sheet", Hits(s.Range("A1:B6"), "note", xlComments, xlPart, xlByRows, xlNext)
 Note "in one cell", Hits(s.Range("B2"), "note", xlComments, xlPart, xlByRows, xlNext)
 Note "LookIn 5", Hits(s.Cells, "note", 5, xlPart, xlByRows, xlNext)
 story = "find in several areas"
 s.Range("A1:H20").ClearContents
 For i = 1 To 6: s.Cells(i, 1).Value = "y": s.Cells(i, 3).Value = "y": s.Cells(i, 5).Value = "y": Next
 Note "two areas by rows", Hits(s.Range("C1:C3,A2:A4"), "y", xlValues, xlWhole, xlByRows, xlNext)
 Note "two areas by columns", Hits(s.Range("C1:C3,A2:A4"), "y", xlValues, xlWhole, xlByColumns, xlNext)
 Note "two areas backwards", Hits(s.Range("C1:C3,A2:A4"), "y", xlValues, xlWhole, xlByRows, xlPrevious)
 Note "areas side by side", Hits(s.Range("A1:A2,C1:C2,E1:E2"), "y", xlFormulas, xlWhole, xlByRows, xlNext)
 Note "areas that overlap", Hits(s.Range("A1:C2,A2:C3"), "y", xlFormulas, xlWhole, xlByRows, xlNext)
 Note "after a cell of the second area", FoundAfter(s.Range("C1:C3,A2:A4"), s.Range("A3"))
 Note "after the last cell", FoundAfter(s.Range("C1:C3,A2:A4"), s.Range("A4"))
 Note "after a cell outside", FoundAfter(s.Range("C1:C3,A2:A4"), s.Range("E1"))
 w.Close False
End Sub
Private Function FoundAfter(ByVal where As Range, ByVal at As Range) As String
 On Error GoTo No
 FoundAfter = Place(where.Find("y", at, xlValues, xlWhole))
 Exit Function
No: FoundAfter = Failed()
End Function
Private Function Bars(ByVal s As Series, ByVal way As Long, ByVal which As Long, ByVal sort As Long, Optional ByVal plus As Variant, Optional ByVal minus As Variant) As String
 On Error GoTo No
 If IsMissing(plus) Then
  Bars = CStr(s.ErrorBar(way, which, sort))
 ElseIf IsMissing(minus) Then
  Bars = CStr(s.ErrorBar(way, which, sort, plus))
 Else
  Bars = CStr(s.ErrorBar(way, which, sort, plus, minus))
 End If
 Bars = Bars & ", " & s.HasErrorBars
 Exit Function
No: Bars = Failed()
End Function
Private Sub AskBars()
 Dim w As Workbook, t As Worksheet, c As Chart, s As Series, i As Long
 story = "error bars"
 Set w = Workbooks.Add: Set t = w.Worksheets(1): t.Name = "Data"
 t.Range("A1:D1").Value = Array("k", "v", "up", "down")
 For i = 2 To 6: t.Cells(i, 1).Value = i: t.Cells(i, 2).Value = i * 10: t.Cells(i, 3).Value = i / 2: t.Cells(i, 4).Value = i / 4: Next
 For i = 1 To 2
  story = "error bars, " & IIf(i = 1, "columns", "points")
  Set c = t.ChartObjects.Add(200, 10 + 250 * (i - 1), 300, 200).Chart
  c.ChartType = IIf(i = 1, xlColumnClustered, xlXYScatter): c.SetSourceData t.Range("A1:B6"): Set s = c.SeriesCollection(1)
  Note "ranges", Bars(s, xlY, xlBoth, xlCustom, t.Range("C2:C6"), t.Range("D2:D6"))
  Note "one range for both", Bars(s, xlY, xlBoth, xlCustom, t.Range("C2:C6"))
  Note "no amount", Bars(s, xlY, xlBoth, xlCustom)
  Note "plus alone", Bars(s, xlY, xlPlusValues, xlCustom, t.Range("C2:C6"))
  Note "minus alone, given as the amount", Bars(s, xlY, xlMinusValues, xlCustom, t.Range("D2:D6"))
  Note "minus alone, given as the minus values", Bars(s, xlY, xlMinusValues, xlCustom, t.Range("C2:C6"), t.Range("D2:D6"))
  Note "arrays", Bars(s, xlY, xlBoth, xlCustom, Array(1, 2, 3, 4, 5), Array(1, 1, 1, 1, 1))
  Note "fewer amounts", Bars(s, xlY, xlBoth, xlCustom, Array(1, 2), t.Range("D2:D3"))
  Note "one number", Bars(s, xlY, xlBoth, xlCustom, 3, 2)
  Note "a formula", Bars(s, xlY, xlBoth, xlCustom, "=Data!$C$2:$C$6", "=Data!$D$2:$D$6")
  Note "a formula as the recorder writes it", Bars(s, xlY, xlBoth, xlCustom, "=Data!R2C3:R6C3", "=Data!R2C4:R6C4")
  Note "constants", Bars(s, xlY, xlBoth, xlCustom, "={1,2,3}", "={2}")
  Note "a wrong text", Bars(s, xlY, xlBoth, xlCustom, "nobody", "=")
  Note "two areas", Bars(s, xlY, xlBoth, xlCustom, t.Range("C2:C3,C5:C6"), t.Range("D2:D6"))
  Note "negative amounts", Bars(s, xlY, xlBoth, xlCustom, Array(-1, -2, -3, -4, -5), Array(-1, -1, -1, -1, -1))
  Note "along X", Bars(s, xlX, xlBoth, xlCustom, t.Range("C2:C6"), t.Range("D2:D6"))
  Note "none", Bars(s, xlY, xlNone, xlCustom)
  Note "at the end", Bars(s, xlY, xlBoth, xlCustom, t.Range("C2:C6"), t.Range("D2:D6"))
 Next
 w.SaveAs ThisWorkbook.Path & Application.PathSeparator & "ErrorBars.xlsx", 51
 w.Close False
End Sub
Private Function Look(ByVal c As Chart) As String
 Dim s As Series, x As Variant
 On Error GoTo No
 Look = "type " & c.ChartType & ", by " & c.PlotBy & ", title " & c.HasTitle & ", legend " & c.HasLegend
 For Each s In c.SeriesCollection
  x = s.XValues
  Look = Look & " | " & s.Formula & " " & s.Name & " x1=" & TypeName(x(1)) & " " & x(1) & " of " & UBound(x) & " color " & s.Format.Fill.ForeColor.RGB & " marker " & s.MarkerStyle
 Next
 Exit Function
No: Look = Look & " " & Failed()
End Function
Private Sub Source(ByVal what As String, ByVal c As Chart, ByVal r As Range, Optional ByVal by As Variant)
 On Error GoTo No
 If IsMissing(by) Then c.SetSourceData r Else c.SetSourceData r, by
 Note what, Look(c)
 Exit Sub
No: Note what, Failed()
End Sub
Private Sub AskSource()
 Dim w As Workbook, t As Worksheet, c As Chart, i As Long, j As Long, file As String
 story = "source data"
 Set w = Workbooks.Add: Set t = w.Worksheets(1): t.Name = "Data"
 t.Range("A1:E1").Value = Array("k", "one", "two", "three", "four")
 For i = 2 To 6: For j = 1 To 5: t.Cells(i, j).Value = i * j: Next j: Next i
 t.Range("G1").Value = "names": For i = 2 To 6: t.Cells(i, 7).Value = "n" & i: t.Cells(i, 8).Value = i: Next
 t.Range("H1").Value = "v"
 Set c = t.ChartObjects.Add(300, 10, 300, 200).Chart: c.ChartType = xlXYScatter
 Source "scatter", c, t.Range("A1:C6")
 Source "scatter, one column", c, t.Range("B1:B6")
 Source "scatter, one column without a name", c, t.Range("B2:B6")
 Source "scatter, names beside the values", c, t.Range("G1:H6")
 Source "scatter, by rows", c, t.Range("A1:C6"), xlRows
 Set c = t.ChartObjects.Add(300, 250, 300, 200).Chart: c.ChartType = xlColumnClustered
 Source "columns", c, t.Range("B1:C6")
 c.HasTitle = True: c.ChartTitle.Text = "Kept"
 c.SeriesCollection(1).Format.Fill.ForeColor.RGB = RGB(255, 0, 0)
 c.SeriesCollection(2).Format.Fill.ForeColor.RGB = RGB(0, 255, 0)
 file = ThisWorkbook.Path & Application.PathSeparator & "SourceData.xlsx"
 w.SaveAs file, 51: w.Close False
 Set w = Workbooks.Open(file): Set t = w.Worksheets(1)
 Set c = t.ChartObjects(1).Chart
 story = "source data of a chart from a file"
 Source "scatter", c, t.Range("A1:D6")
 Source "scatter, one column", c, t.Range("D1:D6")
 Set c = t.ChartObjects(2).Chart
 Source "as it was", c, t.Range("B1:C6")
 Source "more rows and columns", c, t.Range("B1:E5")
 Source "one series", c, t.Range("C1:C6")
 Source "two again", c, t.Range("B1:C6")
 Source "by rows", c, t.Range("B1:C6"), xlRows
 Source "with names", c, t.Range("G1:H6")
 Source "an empty cell", c, t.Range("Z1")
 Source "after the empty cell", c, t.Range("B1:C6")
 story = "every series deleted and new ones added"
 On Error GoTo No
 Do While c.SeriesCollection.Count > 0: c.SeriesCollection(1).Delete: Loop
 Note "all deleted", Look(c)
 w.Close True: Set w = Workbooks.Open(file): Set t = w.Worksheets(1): Set c = t.ChartObjects(2).Chart
 Note "opened again without series", Look(c)
 With c.SeriesCollection.NewSeries
  .Name = "=Data!$D$1": .Values = t.Range("D2:D6"): .XValues = t.Range("G2:G6")
 End With
 Note "one added", Look(c)
 With c.SeriesCollection.NewSeries
  .Name = "By hand": .Values = Array(3, 1, 2)
 End With
 Note "two added", Look(c)
 w.Close True: Set w = Workbooks.Open(file): Set t = w.Worksheets(1): Set c = t.ChartObjects(2).Chart
 Note "opened again", Look(c)
 w.Close False
 Exit Sub
No: Note "stopped", Failed()
 w.Close False
End Sub
Private Sub Part(ByVal which As Long)
 On Error GoTo Stopped
 If which = 1 Then AskFind
 If which = 2 Then AskBars
 If which = 3 Then AskSource
 Exit Sub
Stopped:
 Note "stopped", Failed()
End Sub
Public Sub AskFindAndErrorBars()
 Open ThisWorkbook.Path & Application.PathSeparator & "find-error-bar-questions.tsv" For Output As #8
 Application.DisplayAlerts = False
 Part 1: Part 2: Part 3
 Application.DisplayAlerts = True
 Close #8
End Sub
