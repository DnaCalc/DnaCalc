Attribute VB_Name = "ChartShadowQuestions"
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
 If VarType(v) = vbSingle Or VarType(v) = vbDouble Then v = Format$(v, "0.###")
 Fact = member & "=" & v
 Exit Function
No: Fact = member & "=error " & Err.Number
End Function
Private Function Facts(ByVal s As Object) As String
 Dim n As Variant
 For Each n In Array("Visible", "Type", "Style", "OffsetX", "OffsetY", "Blur", "Size", "Transparency", "RotateWithShape", "Obscured")
  Facts = Facts & " " & Fact(s, CStr(n))
 Next
 For Each n In Array("RGB", "ObjectThemeColor", "Type", "Brightness", "TintAndShade")
  Facts = Facts & " color." & Fact(s.ForeColor, CStr(n))
 Next
 Facts = Trim$(Facts)
End Function
Private Sub Try(ByVal what As String, ByVal o As Object, ByVal member As String, ByVal value As Variant, ByVal s As Object)
 On Error GoTo No
 CallByName o, member, VbLet, value
 Note what, Facts(s)
 Exit Sub
No: Note what, Failed()
End Sub
' The older Shadow of an object, before and after it is set.
Private Sub Old(ByVal o As Object)
 Dim a As String, f As Object
 On Error GoTo No
 a = "before " & o.Shadow
 o.Shadow = True: a = a & ", after " & o.Shadow
 Set f = o.Format.Shadow: a = a & ", " & Facts(f)
 o.Shadow = False: a = a & ", then " & o.Shadow & " " & f.Visible
 Note "Shadow = True", a
 Exit Sub
No: Note "Shadow = True", a & ", " & Failed()
End Sub
Private Sub AskPart(ByVal name As String, ByVal o As Object, ByVal whole As Boolean)
 Dim s As Object
 story = name
 On Error GoTo No
 Set s = o.Format.Shadow
 Note "at first", Facts(s)
 Try "Visible = True", s, "Visible", msoTrue, s
 If whole Then
  Try "OffsetX = 5", s, "OffsetX", 5, s
  Try "OffsetY = -3", s, "OffsetY", -3, s
  Try "Blur = 8", s, "Blur", 8, s
  Try "Size = 110", s, "Size", 110, s
  Try "Transparency = 0.4", s, "Transparency", 0.4, s
  Try "ForeColor.RGB", s.ForeColor, "RGB", RGB(200, 30, 40), s
  Try "ForeColor.ObjectThemeColor", s.ForeColor, "ObjectThemeColor", 5, s
  Try "ForeColor.Brightness", s.ForeColor, "Brightness", 0.3, s
  Try "Style = 2", s, "Style", 2, s
  Try "RotateWithShape", s, "RotateWithShape", msoTrue, s
  s.IncrementOffsetX 2: Note "IncrementOffsetX 2", Facts(s)
 End If
 Try "Visible = False", s, "Visible", msoFalse, s
 Try "Blur = 4 without a shadow", s, "Blur", 4, s
 Try "Visible = True again", s, "Visible", msoTrue, s
 Exit Sub
No: Note "stopped", Failed()
End Sub
Private Sub AskShadows()
 Dim w As Workbook, t As Worksheet, c As Chart, i As Long, k As Long, s As Series
 Set w = Workbooks.Add: Set t = w.Worksheets(1): t.Name = "Data"
 For i = 1 To 4: t.Cells(i, 1).Value = "n" & i: t.Cells(i, 2).Value = i * 2: t.Cells(i, 3).Value = 9 - i: Next
 For k = 1 To 2
  Set c = t.ChartObjects.Add(200, 10 + 260 * (k - 1), 360, 240).Chart
  c.ChartType = IIf(k = 1, xlColumnClustered, xlLineMarkers): c.SetSourceData t.Range("A1:C4")
  c.HasTitle = True: c.ChartTitle.Text = "Shadows": c.HasLegend = True
  c.Axes(xlValue).HasTitle = True: c.Axes(xlValue).AxisTitle.Text = "Side"
  Set s = c.SeriesCollection(1): s.HasDataLabels = True
  If k = 1 Then
   AskPart "chart area", c.ChartArea, True: AskPart "plot area", c.PlotArea, False
   AskPart "title", c.ChartTitle, True: AskPart "legend", c.Legend, False
   AskPart "axis title", c.Axes(xlValue).AxisTitle, False: AskPart "axis", c.Axes(xlValue), False
   AskPart "gridlines", c.Axes(xlValue).MajorGridlines, False: AskPart "labels", s.DataLabels, False
   AskPart "one label", s.DataLabels(2), False
  End If
  AskPart IIf(k = 1, "column", "line") & " series", s, True
  AskPart IIf(k = 1, "column", "line") & " point", c.SeriesCollection(2).Points(2), False
  story = IIf(k = 1, "column", "line") & " series after its point": Note "series", Facts(c.SeriesCollection(2).Format.Shadow)
  c.SeriesCollection(2).Format.Shadow.Visible = msoTrue: c.SeriesCollection(2).Format.Shadow.Blur = 7
  Note "point after its series", Facts(c.SeriesCollection(2).Points(2).Format.Shadow)
 Next
 Set c = t.ChartObjects.Add(600, 10, 360, 240).Chart: c.ChartType = xlColumnClustered: c.SetSourceData t.Range("A1:C4")
 c.HasTitle = True: c.HasLegend = True: c.SeriesCollection(1).HasDataLabels = True
 story = "old chart area": Old c.ChartArea
 story = "old title": Old c.ChartTitle
 story = "old legend": Old c.Legend
 story = "old series": Old c.SeriesCollection(1)
 story = "old point": Old c.SeriesCollection(2).Points(1)
 story = "old labels": Old c.SeriesCollection(1).DataLabels
 c.ChartArea.Shadow = True: c.SeriesCollection(1).Shadow = True: c.Legend.Shadow = True
 w.SaveAs ThisWorkbook.Path & Application.PathSeparator & "ChartShadows.xlsx", 51: w.Close False
End Sub
Private Function Lines(ByVal s As Series) As String
 Dim l As LeaderLines
 On Error GoTo No
 Lines = "has " & s.HasLeaderLines
 Set l = s.LeaderLines
 Lines = Lines & ", color " & l.Border.Color & ", index " & l.Border.ColorIndex & ", weight " & l.Border.Weight & ", style " & l.Border.LineStyle
 Lines = Lines & ", format " & l.Format.Line.Visible & " " & Format$(l.Format.Line.Weight, "0.###") & " " & l.Format.Line.ForeColor.RGB & " " & l.Format.Line.DashStyle
 Exit Function
No: Lines = Lines & ", " & Failed()
End Function
Private Sub AskLeaders()
 Dim w As Workbook, t As Worksheet, c As Chart, s As Series, i As Long, k As Long
 Set w = Workbooks.Add: Set t = w.Worksheets(1)
 For i = 1 To 4: t.Cells(i, 1).Value = "n" & i: t.Cells(i, 2).Value = i * 2: Next
 For k = 1 To 2
  story = "leader lines, " & IIf(k = 1, "pie", "columns")
  Set c = t.ChartObjects.Add(200, 10 + 260 * (k - 1), 360, 240).Chart
  c.ChartType = IIf(k = 1, xlPie, xlColumnClustered): c.SetSourceData t.Range("A1:B4"): Set s = c.SeriesCollection(1)
  On Error Resume Next
  Note "without labels", Lines(s)
  s.HasLeaderLines = True: Note "asked for without labels", IIf(Err.Number = 0, "", Failed() & ", ") & Lines(s): Err.Clear
  s.HasDataLabels = True: Note "with labels", Lines(s)
  s.HasLeaderLines = True: Note "HasLeaderLines = True", IIf(Err.Number = 0, "", Failed() & ", ") & Lines(s): Err.Clear
  s.LeaderLines.Border.Color = RGB(0, 0, 255): Note "Border.Color", IIf(Err.Number = 0, "", Failed() & ", ") & Lines(s): Err.Clear
  s.LeaderLines.Border.Weight = xlMedium: Note "Border.Weight", IIf(Err.Number = 0, "", Failed() & ", ") & Lines(s): Err.Clear
  s.LeaderLines.Border.LineStyle = xlDash: Note "Border.LineStyle", IIf(Err.Number = 0, "", Failed() & ", ") & Lines(s): Err.Clear
  s.LeaderLines.Format.Line.ForeColor.RGB = RGB(255, 0, 0): Note "Format.Line.ForeColor", IIf(Err.Number = 0, "", Failed() & ", ") & Lines(s): Err.Clear
  s.LeaderLines.Format.Line.Weight = 2.25: Note "Format.Line.Weight", IIf(Err.Number = 0, "", Failed() & ", ") & Lines(s): Err.Clear
  Note "Parent", TypeName(s.LeaderLines.Parent): Err.Clear
  s.LeaderLines.Delete: Note "Delete", IIf(Err.Number = 0, "", Failed() & ", ") & Lines(s): Err.Clear
  s.HasLeaderLines = True: Note "HasLeaderLines = True again", IIf(Err.Number = 0, "", Failed() & ", ") & Lines(s): Err.Clear
  s.HasLeaderLines = False: Note "HasLeaderLines = False", IIf(Err.Number = 0, "", Failed() & ", ") & Lines(s): Err.Clear
  s.HasLeaderLines = True: s.LeaderLines.Border.Color = RGB(0, 128, 0): Err.Clear
  On Error GoTo 0
 Next
 w.SaveAs ThisWorkbook.Path & Application.PathSeparator & "LeaderLines.xlsx", 51: w.Close False
End Sub
' Error bars whose amounts are ranges, given straight to the member.
Private Sub AskRanges()
 Dim w As Workbook, t As Worksheet, c As Chart, s As Series, i As Long, v As Variant, r As Range
 story = "error bars from ranges"
 Set w = Workbooks.Add: Set t = w.Worksheets(1): t.Name = "Data"
 For i = 1 To 4: t.Cells(i, 1).Value = i: t.Cells(i, 2).Value = i * 2: t.Cells(i, 3).Value = i / 2: t.Cells(i, 4).Value = i / 4: Next
 Set c = t.ChartObjects.Add(200, 10, 360, 240).Chart: c.ChartType = xlColumnClustered: c.SetSourceData t.Range("B1:B4"): Set s = c.SeriesCollection(1)
 On Error Resume Next
 s.ErrorBar Direction:=xlY, Include:=xlBoth, Type:=xlCustom, Amount:=t.Range("C1:C4"), MinusValues:=t.Range("D1:D4")
 Note "as a statement", IIf(Err.Number = 0, "done", Failed()) & " " & s.HasErrorBars: Err.Clear: s.HasErrorBars = False: Err.Clear
 v = s.ErrorBar(xlY, xlBoth, xlCustom, t.Range("C1:C4"), t.Range("D1:D4"))
 Note "as a function", IIf(Err.Number = 0, TypeName(v), Failed()) & " " & s.HasErrorBars: Err.Clear: s.HasErrorBars = False: Err.Clear
 Set r = t.Range("C1:C4")
 s.ErrorBar xlY, xlBoth, xlCustom, r, r
 Note "a variable", IIf(Err.Number = 0, "done", Failed()) & " " & s.HasErrorBars: Err.Clear: s.HasErrorBars = False: Err.Clear
 s.ErrorBar xlY, xlPlusValues, xlCustom, r
 Note "plus alone", IIf(Err.Number = 0, "done", Failed()) & " " & s.HasErrorBars: Err.Clear: s.HasErrorBars = False: Err.Clear
 s.ErrorBar xlY, xlBoth, xlCustom, r.Value, r.Value
 Note "the values of a range", IIf(Err.Number = 0, "done", Failed()) & " " & s.HasErrorBars: Err.Clear: s.HasErrorBars = False: Err.Clear
 s.ErrorBar xlY, xlMinusValues, xlCustom, "=Data!R1C3:R4C3"
 Note "minus alone, given as the amount", IIf(Err.Number = 0, "done", Failed()) & " " & s.HasErrorBars: Err.Clear: s.HasErrorBars = False: Err.Clear
 s.ErrorBar xlY, xlBoth, xlCustom, "=Data!R1C3:R4C3"
 Note "both, one text", IIf(Err.Number = 0, "done", Failed()) & " " & s.HasErrorBars: Err.Clear: s.HasErrorBars = False: Err.Clear
 s.ErrorBar xlX, xlBoth, xlCustom, "=Data!R1C3:R4C3", "=Data!R1C4:R4C4"
 Note "along X on columns", IIf(Err.Number = 0, "done", Failed()) & " " & s.HasErrorBars: Err.Clear: s.HasErrorBars = False: Err.Clear
 v = s.ErrorBar(xlY, xlBoth, xlFixedValue, 2)
 Note "a fixed amount", IIf(Err.Number = 0, TypeName(v), Failed()) & " " & s.HasErrorBars: Err.Clear
 s.ErrorBar xlY, xlBoth, xlCustom, "=Data!R1C3:R4C3", "=Data!R1C4:R4C4": Err.Clear
 s.Values = r.Value
 Note "Values from the values of a column", IIf(Err.Number = 0, "done", Failed()) & " " & UBound(s.Values) & " " & s.Values(2) & " " & s.Formula: Err.Clear
 s.Values = t.Range("A2:D2").Value
 Note "Values from the values of a row", IIf(Err.Number = 0, "done", Failed()) & " " & UBound(s.Values) & " " & s.Values(2) & " " & s.Formula: Err.Clear
 s.XValues = r.Value
 Note "XValues from the values of a column", IIf(Err.Number = 0, "done", Failed()) & " " & UBound(s.XValues) & " " & s.XValues(2) & " " & s.Formula: Err.Clear
 On Error GoTo 0
 w.SaveAs ThisWorkbook.Path & Application.PathSeparator & "ErrorBarRanges.xlsx", 51: w.Close False
End Sub
Private Sub Part(ByVal which As Long)
 On Error GoTo Stopped
 If which = 1 Then AskShadows
 If which = 2 Then AskLeaders
 If which = 3 Then AskRanges
 Exit Sub
Stopped:
 Note "stopped", Failed()
End Sub
Public Sub AskChartShadows()
 Open ThisWorkbook.Path & Application.PathSeparator & "chart-shadow-questions.tsv" For Output As #8 Len = 1
 Application.DisplayAlerts = False
 Part 1: Part 2: Part 3
 Application.DisplayAlerts = True
 Close #8
End Sub
