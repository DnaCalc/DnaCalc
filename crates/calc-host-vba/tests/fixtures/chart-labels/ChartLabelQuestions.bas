Attribute VB_Name = "ChartLabelQuestions"
Option Explicit
' Data labels with the texts of cells, legend keys, bubble sizes, alignment and fields (dc-3zb90).
' Save a new macro workbook in a folder of its own, import this module and run AskChartLabels. Each question catches
' its own error. The answers go to chart-label-questions.tsv beside the workbook. If labels-by-dna.xlsx lies there too,
' it is opened and its labels are read. labels-by-excel.xlsx is written, opened again and closed.
' No window needs an answer.
Private Sub Say(ByVal what As String, ByVal answer As String)
 Print #8, what & vbTab & Replace(Replace(answer, vbLf, "|"), vbCr, "|")
End Sub

Private Function Caught() As String
 Caught = "error " & Err.Number & " " & Err.Description
End Function

Private Function Told(ByVal o As Object, ByVal member As String) As String
 Dim v: On Error Resume Next
 v = CallByName(o, member, VbGet)
 If Err.Number <> 0 Then Told = Caught() Else Told = TypeName(v) & " " & CStr(v)
End Function

Private Function Texts(ByVal s As Series) As String
 Dim i As Long, t As String
 On Error Resume Next
 For i = 1 To 4
  Err.Clear: t = s.Points(i).DataLabel.Text
  If Err.Number <> 0 Then t = Caught()
  Texts = Texts & IIf(i > 1, " / ", "") & t
 Next
End Function

Private Sub Shown(ByVal what As String, ByVal s As Series)
 Dim m, all As String
 If Not s.HasDataLabels Then Say what, "no labels": Exit Sub
 For Each m In Array("ShowRange", "ShowValue", "ShowCategoryName", "ShowSeriesName", "ShowLegendKey", "ShowBubbleSize", "AutoText", "Count")
  all = all & m & "=" & Told(s.DataLabels, CStr(m)) & "; "
 Next
 Say what, all & "Texts=" & Texts(s)
End Sub

Private Sub Change(ByVal what As String, ByVal s As Series, ByVal member As String, ByVal value)
 Dim answer As String
 On Error Resume Next
 CallByName s.DataLabels, member, VbLet, value
 If Err.Number <> 0 Then answer = Caught() Else answer = "taken"
 On Error GoTo 0
 Say what & " " & member & " = " & CStr(value), answer
 Shown what & " " & member & " = " & CStr(value) & " then", s
End Sub

Private Function Made(ByVal w As Worksheet, ByVal kind As Long, ByVal area As String, ByVal top As Double) As Chart
 Dim o As ChartObject
 Set o = w.ChartObjects.Add(300, top, 360, 200)
 o.Chart.ChartType = kind
 o.Chart.SetSourceData w.Range(area)
 Set Made = o.Chart
End Function

Public Sub AskChartLabels()
 Dim b As Workbook, w As Worksheet, c As Chart, s As Series, folder As String, t As Object, i As Long, r As Object, v
 folder = ThisWorkbook.Path & Application.PathSeparator
 Open folder & "chart-label-questions.tsv" For Output As #8
 Set b = Workbooks.Add(xlWBATWorksheet): Set w = b.Worksheets(1): w.Name = "Data"
 For i = 1 To 5
  w.Range("A" & i & ":D" & i).Value = Array(Array("Part", "P1", "P2", "P3", "P4")(i - 1), Array("North", 3, 5, 2, 6)(i - 1), Array("Note", "good", "", 0.125, "late")(i - 1), Array("Size", 1, 2, 3, 4)(i - 1))
 Next
 w.Range("C4").NumberFormat = "0.0%"
 Say "program", Application.Name & " " & Application.Version & " " & Application.Build

 ' --- labels with the texts of cells
 Set c = Made(w, xlColumnClustered, "A1:B5", 5): Set s = c.SeriesCollection(1)
 s.HasDataLabels = True
 Shown "fresh", s
 Change "without cells", s, "ShowRange", True
 On Error Resume Next
 Set r = Nothing: Set r = s.DataLabels.Format.TextFrame2.TextRange.InsertChartField(msoChartFieldRange, "=Data!$C$2:$C$5")
 If Err.Number <> 0 Then Say "insert range", Caught() Else Say "insert range", TypeName(r)
 On Error GoTo 0
 Shown "insert range then", s
 Change "with cells", s, "ShowRange", True
 Change "with cells", s, "ShowValue", False
 Change "with cells", s, "ShowCategoryName", True
 Change "with cells", s, "ShowSeriesName", True
 Change "with cells", s, "Separator", "; "
 w.Range("C2").Value = "better"
 Shown "cell changed", s
 w.Range("C3").Value = 7
 Shown "cell filled", s
 w.Rows(1).Insert
 Shown "row inserted", s
 w.Rows(1).Delete
 On Error Resume Next
 s.DataLabels.Format.TextFrame2.TextRange.InsertChartField msoChartFieldRange, "=Data!$D$2:$D$4"
 If Err.Number <> 0 Then Say "insert shorter range", Caught() Else Say "insert shorter range", "done"
 Err.Clear
 On Error GoTo 0
 Shown "insert shorter range then", s
 On Error Resume Next
 s.DataLabels.Format.TextFrame2.TextRange.InsertChartField msoChartFieldRange, "no cells"
 If Err.Number <> 0 Then Say "insert bad range", Caught() Else Say "insert bad range", "done"
 Err.Clear
 s.DataLabels.Format.TextFrame2.TextRange.InsertChartField msoChartFieldValue
 If Err.Number <> 0 Then Say "insert value in all", Caught() Else Say "insert value in all", "done"
 On Error GoTo 0
 Shown "after both", s
 Change "with cells", s, "ShowRange", False

 ' --- one label
 Set c = Made(w, xlColumnClustered, "A1:B5", 215): Set s = c.SeriesCollection(1)
 s.HasDataLabels = True
 For Each v In Array(msoChartFieldCategoryName, msoChartFieldSeriesName, msoChartFieldValue, msoChartFieldPercentage, msoChartFieldBubbleSize)
  On Error Resume Next: Err.Clear
  s.Points(2).DataLabel.Format.TextFrame2.TextRange.InsertChartField v
  If Err.Number <> 0 Then Say "label field " & v, Caught() Else Say "label field " & v, "done"
  On Error GoTo 0
  Say "label field " & v & " then", Told(s.Points(2).DataLabel, "Text") & "; AutoText=" & Told(s.Points(2).DataLabel, "AutoText") & "; Caption=" & Told(s.Points(2).DataLabel, "Caption")
 Next
 s.Points(3).DataLabel.Text = "Own text"
 On Error Resume Next: Err.Clear
 s.Points(3).DataLabel.Format.TextFrame2.TextRange.InsertChartField msoChartFieldValue, "", 0
 If Err.Number <> 0 Then Say "field at 0", Caught() Else Say "field at 0", "done"
 On Error GoTo 0
 Say "field at 0 then", Told(s.Points(3).DataLabel, "Text")
 On Error Resume Next: Err.Clear
 s.Points(3).DataLabel.Format.TextFrame2.TextRange.InsertChartField msoChartFieldRange, "=Data!$C$2:$C$5", 3
 If Err.Number <> 0 Then Say "range at 3", Caught() Else Say "range at 3", "done"
 On Error GoTo 0
 Say "range at 3 then", Told(s.Points(3).DataLabel, "Text") & "; ShowRange=" & Told(s.Points(3).DataLabel, "ShowRange")
 On Error Resume Next: Err.Clear
 s.Points(4).DataLabel.ShowRange = True
 If Err.Number <> 0 Then Say "one label ShowRange", Caught() Else Say "one label ShowRange", "done"
 On Error GoTo 0
 Shown "one label then", s
 w.Range("B3").Value = 11
 Shown "value changed", s

 ' --- the arguments of ApplyDataLabels
 Set c = Made(w, xlLine, "A1:B5", 425): Set s = c.SeriesCollection(1)
 On Error Resume Next: Err.Clear
 s.ApplyDataLabels Type:=xlDataLabelsShowValue, LegendKey:=True
 If Err.Number <> 0 Then Say "ApplyDataLabels with key", Caught() Else Say "ApplyDataLabels with key", "done"
 On Error GoTo 0
 Shown "ApplyDataLabels with key then", s
 Change "line", s, "ShowValue", False
 If s.HasDataLabels Then Change "line", s, "ShowLegendKey", False
 If Not s.HasDataLabels Then s.HasDataLabels = True
 Change "line", s, "ShowBubbleSize", True
 For Each v In Array(xlLeft, xlRight, xlCenter, xlJustify, xlDistributed, xlGeneral, xlTop)
  On Error Resume Next: Err.Clear
  s.DataLabels.HorizontalAlignment = v
  If Err.Number <> 0 Then Say "HorizontalAlignment = " & v, Caught() & "; " & Told(s.DataLabels, "HorizontalAlignment") Else Say "HorizontalAlignment = " & v, Told(s.DataLabels, "HorizontalAlignment")
  Err.Clear
  s.DataLabels.VerticalAlignment = v
  If Err.Number <> 0 Then Say "VerticalAlignment = " & v, Caught() & "; " & Told(s.DataLabels, "VerticalAlignment") Else Say "VerticalAlignment = " & v, Told(s.DataLabels, "VerticalAlignment")
  Err.Clear
  s.Points(2).DataLabel.HorizontalAlignment = v
  If Err.Number <> 0 Then Say "one HorizontalAlignment = " & v, Caught() Else Say "one HorizontalAlignment = " & v, Told(s.Points(2).DataLabel, "HorizontalAlignment") & "; all " & Told(s.DataLabels, "HorizontalAlignment")
  On Error GoTo 0
 Next
 c.HasTitle = True: c.ChartTitle.Text = "One" & vbLf & "Two words"
 For Each v In Array(xlLeft, xlRight, xlCenter, xlJustify, xlDistributed, xlTop, xlBottom)
  On Error Resume Next: Err.Clear
  c.ChartTitle.HorizontalAlignment = v
  If Err.Number <> 0 Then Say "title HorizontalAlignment = " & v, Caught() & "; " & Told(c.ChartTitle, "HorizontalAlignment") Else Say "title HorizontalAlignment = " & v, Told(c.ChartTitle, "HorizontalAlignment")
  Err.Clear
  c.ChartTitle.VerticalAlignment = v
  If Err.Number <> 0 Then Say "title VerticalAlignment = " & v, Caught() & "; " & Told(c.ChartTitle, "VerticalAlignment") Else Say "title VerticalAlignment = " & v, Told(c.ChartTitle, "VerticalAlignment")
  On Error GoTo 0
 Next
 For Each v In Array(xlRTL, xlLTR, xlContext, 7)
  On Error Resume Next: Err.Clear
  c.ChartTitle.ReadingOrder = v
  If Err.Number <> 0 Then Say "title ReadingOrder = " & v, Caught() & "; " & Told(c.ChartTitle, "ReadingOrder") Else Say "title ReadingOrder = " & v, Told(c.ChartTitle, "ReadingOrder")
  On Error GoTo 0
 Next

 On Error Resume Next: Err.Clear
 s.Trendlines.Add
 If Err.Number <> 0 Then Say "trendline of a line", Caught() Else Say "trendline of a line", Told(s.Trendlines(1).Border, "LineStyle") & "; " & Told(s.Trendlines(1).Format.Line, "DashStyle")
 On Error GoTo 0

 ' --- bubbles and a pie
 Set c = w.ChartObjects.Add(700, 5, 360, 200).Chart: c.ChartType = xlBubble
 Do While c.SeriesCollection.Count > 0: c.SeriesCollection(1).Delete: Loop
 Set s = c.SeriesCollection.NewSeries
 s.XValues = "=Data!$D$2:$D$5": s.Values = "=Data!$B$2:$B$5": s.BubbleSizes = "=Data!$D$2:$D$5"
 On Error Resume Next: Err.Clear
 s.ApplyDataLabels ShowBubbleSize:=True, ShowValue:=False
 If Err.Number <> 0 Then Say "bubble sizes", Caught() Else Say "bubble sizes", "done"
 On Error GoTo 0
 Shown "bubble sizes then", s
 If Not s.HasDataLabels Then s.HasDataLabels = True
 Change "bubble", s, "ShowValue", True
 Change "bubble", s, "ShowCategoryName", True
 Set c = Made(w, xlPie, "A1:B5", 635): Set s = c.SeriesCollection(1)
 s.ApplyDataLabels Type:=xlDataLabelsShowPercent, LegendKey:=True
 On Error Resume Next
 s.DataLabels.Format.TextFrame2.TextRange.InsertChartField msoChartFieldRange, "=Data!$C$2:$C$5"
 On Error GoTo 0
 Change "pie", s, "ShowRange", True
 Change "pie", s, "ShowCategoryName", True

 ' --- in a file
 Application.DisplayAlerts = False
 b.SaveAs folder & "labels-by-excel.xlsx", 51: b.Close False
 Reads folder & "labels-by-excel.xlsx", "own file"
 If Dir(folder & "labels-by-dna.xlsx") <> "" Then Reads folder & "labels-by-dna.xlsx", "DNA Calc's file"
 Application.DisplayAlerts = True
 Close #8
End Sub

Private Sub Reads(ByVal path As String, ByVal what As String)
 Dim b As Workbook, i As Long, s As Series
 On Error Resume Next
 Set b = Workbooks.Open(path)
 If b Is Nothing Then Say what, Caught(): Exit Sub
 On Error GoTo 0
 For i = 1 To b.Worksheets(1).ChartObjects.Count
  Set s = b.Worksheets(1).ChartObjects(i).Chart.SeriesCollection(1)
  Shown what & " chart " & i, s
 Next
 b.Close False
End Sub
