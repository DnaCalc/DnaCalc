Attribute VB_Name = "ChartPartQuestions"
Option Explicit
' What the parts of charts of each kind answer, and what they take (dc-3zb90).
' Save a new macro workbook in a folder of its own, import this module and run AskAll. Each member that is read or
' set catches its own error. The answers go to chart-part-questions.tsv beside the workbook. Nothing else is written.
' No window needs an answer; each kind of chart has a workbook of its own, which is closed again.
Private kind As String

Public Sub AskAll()
 Dim folder As String: folder = ThisWorkbook.Path
 If folder = "" Then Err.Raise 5, , "Save this workbook in a folder of its own first."
 Open folder & "\chart-part-questions.tsv" For Output As #8
 Dim one, two, b As Workbook
 For Each one In Array("column 51", "stacked 52", "bar 57", "stackedbar 58", "line 4", "markers 65", "area 1", "stackedarea 76", "pie 5", "doughnut -4120", "pieofpie 68", "barofpie 71", "scatter -4169", "bubble 15", "radar -4151", "filledradar 82", "column3d 54", "deep3d -4100", "pie3d -4102", "line3d -4101", "surface 83", "stock 88")
  two = Split(one, " "): kind = two(0)
  Set b = Workbooks.Add(xlWBATWorksheet): b.Worksheets(1).Name = "Data"
  Ask b.Worksheets(1), CLng(two(1))
  Application.DisplayAlerts = False: b.Close False: Application.DisplayAlerts = True
 Next
 Close #8
End Sub

Private Sub Ask(ByVal w As Worksheet, ByVal number As Long)
 Dim o As ChartObject, c As Chart, s As Object, i
 w.Range("A1:E1").Value = Array("Part", "North", "South", "West", "East")
 For i = 2 To 7
  w.Range("A" & i & ":E" & i).Value = Array("P" & i, 9 + i, 12 + i, 3 + i, 7 + i)
 Next
 If kind = "scatter" Or kind = "bubble" Then w.Range("A2:A7").Value = 3: w.Range("A3").Value = 5
 On Error Resume Next
 Set o = w.ChartObjects.Add(250, 10, 360, 220): Set c = o.Chart
 c.SetSourceData w.Range(IIf(number = 5 Or number = -4102 Or number = 68 Or number = 71, "A1:B7", IIf(kind = "bubble", "A1:C7", "A1:E7")))
 c.ChartType = number
 If Err.Number <> 0 Then Print #8, kind & vbTab & "made" & vbTab & "" & vbTab & Err.Number & " " & Err.Description: Err.Clear
 c.HasLegend = True: c.HasDataTable = True: Err.Clear
 Set s = c.SeriesCollection(1): s.HasDataLabels = True: Err.Clear
 On Error GoTo 0
 Reads "ChartObject", o, "Enabled ProtectChartObject Shadow RoundedCorners Placement PrintObject Locked"
 Reads "Chart", c, "Type SubType Rotation Elevation Perspective RightAngleAxes AutoScaling DepthPercent GapDepth HeightPercent DisplayValueNotAvailableAsBlank HasHiddenContent HasPivotFields SeriesNameLevel CategoryLabelLevel ShowDataLabelsOverMaximum ShowAllFieldButtons ShowAxisFieldButtons ShowLegendFieldButtons ShowReportFilterFieldButtons ShowValueFieldButtons ShowWindow SizeWithWindow ProtectContents ProtectData ProtectDrawingObjects ProtectFormatting ProtectGoalSeek ProtectSelection ProtectionMode PrintedCommentPages PivotLayout WallsAndGridlines2D"
 Reads "ChartGroup", Part(c, "ChartGroups"), "Type SubType HasSeriesLines HasRadarAxisLabels Has3DShading ShowNegativeBubbles SplitType SplitValue SecondPlotSize BubbleScale SizeRepresents DoughnutHoleSize FirstSliceAngle GapWidth Overlap VaryByCategories HasDropLines HasHiLoLines HasUpDownBars BinsType BinsCountValue BinWidthValue"
 Reads "Series", s, "Type FormulaR1C1 FormulaLocal FormulaR1C1Local BubbleSizes InvertIfNegative InvertColor InvertColorIndex Has3DEffect BarShape HasLeaderLines PictureType PictureUnit PictureUnit2 ApplyPictToEnd ApplyPictToFront ApplyPictToSides Shadow Smooth Explosion"
 Reads "Point", Part(s, "Points"), "Name InvertIfNegative Has3DEffect PictureType PictureUnit2 ApplyPictToEnd SecondaryPlot IsTotal Shadow Explosion"
 Reads "Point.Border", Side(Part(s, "Points"), "Border"), "Color ColorIndex LineStyle Weight"
 Reads "Series.DataLabels", Side(s, "DataLabels"), "Name Type AutoText Orientation ReadingOrder HorizontalAlignment VerticalAlignment Position ShowBubbleSize ShowCategoryName ShowLegendKey ShowPercentage ShowRange ShowSeriesName ShowValue Shadow Count NumberFormat NumberFormatLinked Separator"
 Reads "DataLabel", Part(s, "DataLabels"), "Name Type AutoText Orientation ReadingOrder HorizontalAlignment VerticalAlignment Position Formula FormulaR1C1 FormulaLocal FormulaR1C1Local ShowRange Shadow Left Top Width Height Caption Text"
 Reads "LegendEntry", Entry(c), "Left Top Width Height AutoScaleFont"
 Reads "LegendEntry.Font", Side(Entry(c), "Font"), "Size Bold Color Name"
 Reads "LegendKey", Side(Entry(c), "LegendKey"), "Left Top Width Height MarkerStyle MarkerSize Smooth Shadow InvertIfNegative PictureType"
 Reads "DataTable", Side(c, "DataTable"), "AutoScaleFont HasBorderHorizontal HasBorderVertical HasBorderOutline ShowLegendKey"
 Reads "DataTable.Font", Side(Side(c, "DataTable"), "Font"), "Size Bold Color ColorIndex Name"
 Reads "DataTable.Border", Side(Side(c, "DataTable"), "Border"), "Color ColorIndex LineStyle Weight"
 Reads "DataTable.Line", Side(Side(Side(c, "DataTable"), "Format"), "Line"), "Visible Weight DashStyle Transparency"
 Reads "DataTable.Fill", Side(Side(Side(c, "DataTable"), "Format"), "Fill"), "Visible Type Transparency"

 Sets "ChartObject", o, Array("Enabled", False, "Enabled", True, "ProtectChartObject", True, "ProtectChartObject", False, "Shadow", True, "Shadow", False, "RoundedCorners", True)
 Sets "Chart", c, Array("Rotation", 40, "Rotation", 400, "Elevation", 25, "Elevation", -100, "RightAngleAxes", False, "Perspective", 45, "RightAngleAxes", True, "AutoScaling", False, "HeightPercent", 80, "DepthPercent", 200, "DepthPercent", 5, "GapDepth", 60, "GapDepth", 600, "DisplayValueNotAvailableAsBlank", False, "SeriesNameLevel", -3, "CategoryLabelLevel", -3, "SeriesNameLevel", -1, "CategoryLabelLevel", -1, "ShowDataLabelsOverMaximum", False, "ProtectData", True, "ProtectData", False, "ProtectFormatting", True, "ProtectFormatting", False, "ProtectSelection", True, "ProtectSelection", False, "ProtectGoalSeek", True, "ProtectGoalSeek", False)
 Sets "ChartGroup", Part(c, "ChartGroups"), Array("HasSeriesLines", True, "HasRadarAxisLabels", False, "Has3DShading", True, "ShowNegativeBubbles", True, "SplitType", 3, "SplitValue", 25, "SplitType", 2, "SplitValue", 12, "SplitType", 1, "SplitValue", 2, "SplitType", 4, "SplitType", 9, "SecondPlotSize", 50, "SecondPlotSize", 4, "SecondPlotSize", 201)
 Reads "SeriesLines", Side(Part(c, "ChartGroups"), "SeriesLines"), "Name"
 Reads "SeriesLines.Border", Side(Side(Part(c, "ChartGroups"), "SeriesLines"), "Border"), "Color ColorIndex LineStyle Weight"
 Sets "Series", s, Array("FormulaR1C1", "=SERIES(Data!R1C3,Data!R2C1:R7C1,Data!R2C3:R7C3,1)", "FormulaLocal", "=SERIES(Data!$B$1,Data!$A$2:$A$7,Data!$B$2:$B$7,1)", "InvertIfNegative", True, "InvertColor", 255, "InvertColorIndex", 5, "Has3DEffect", True, "Has3DEffect", False, "BarShape", 3, "BarShape", 9, "HasLeaderLines", False, "HasLeaderLines", True, "Shadow", True, "Shadow", False, "PictureType", 2)
 Reads "Series", s, "Formula FormulaR1C1 BubbleSizes"
 Reads "LeaderLines", Side(s, "LeaderLines"), "Name"
 Reads "LeaderLines.Border", Side(Side(s, "LeaderLines"), "Border"), "Color ColorIndex LineStyle Weight"
 Sets "Point", Part(s, "Points"), Array("InvertIfNegative", True, "InvertIfNegative", False, "SecondaryPlot", True, "SecondaryPlot", False, "Shadow", True, "Shadow", False, "Has3DEffect", True, "PictureType", 2)
 Sets "Point.Border", Side(Part(s, "Points"), "Border"), Array("Color", 255, "Weight", 4, "Weight", -4138, "LineStyle", -4115, "LineStyle", -4142, "ColorIndex", 3)
 Sets "DataLabels", Side(s, "DataLabels"), Array("Orientation", 45, "Orientation", -4171, "Orientation", -4166, "Orientation", -4128, "Orientation", 100, "ReadingOrder", -5004, "ReadingOrder", -5003, "ReadingOrder", 7, "HorizontalAlignment", -4131, "VerticalAlignment", -4160, "AutoText", False, "AutoText", True, "Type", 2, "Type", 5, "Type", 3, "Type", -4142, "Shadow", True, "ShowRange", True)
 On Error Resume Next: s.HasDataLabels = False: s.HasDataLabels = True: On Error GoTo 0
 Sets "DataLabel", Part(s, "DataLabels"), Array("Orientation", 30, "Text", "Own", "AutoText", True, "Formula", "=Data!$B$1", "FormulaR1C1", "=Data!R1C3", "FormulaLocal", "=Data!$D$1", "AutoText", True, "Type", 2, "ReadingOrder", -5003, "Width", 60, "Height", 30, "Left", 20, "Top", 20)
 Reads "DataLabels", Side(s, "DataLabels"), "Orientation AutoText Type ReadingOrder"
 Sets "LegendEntry.Font", Side(Entry(c), "Font"), Array("Size", 14, "Bold", True, "Color", 255)
 Reads "Legend.Font", Side(Side(c, "Legend"), "Font"), "Size Bold Color"
 Sets "DataTable.Font", Side(Side(c, "DataTable"), "Font"), Array("Size", 8, "Bold", True, "Color", 255)
 Sets "DataTable.Border", Side(Side(c, "DataTable"), "Border"), Array("Color", 255, "Weight", 4, "LineStyle", -4115, "LineStyle", -4142)
 Calls "ChartObject", o, "BringToFront SendToBack"
 Calls "ChartObjects", w.ChartObjects, "BringToFront SendToBack"
 Calls "Series", s, "Select ClearFormats"
 Calls "Point", Part(s, "Points"), "Select ClearFormats"
 Calls "DataLabels", Side(s, "DataLabels"), "Select"
 Calls "DataLabel", Part(s, "DataLabels"), "Select"
 Calls "LegendEntry", Entry(c), "Select"
 Calls "LegendKey", Side(Entry(c), "LegendKey"), "Select"
 Calls "DataTable", Side(c, "DataTable"), "Select"
 Calls "Chart", c, "PivotLayout ClearToMatchStyle"
End Sub

Private Function Part(ByVal o As Object, ByVal member As String) As Object
 On Error Resume Next
 Set Part = CallByName(o, member, VbMethod, 1)
End Function
Private Function Side(ByVal o As Object, ByVal member As String) As Object
 On Error Resume Next
 Set Side = CallByName(o, member, VbGet)
 If Side Is Nothing Then Err.Clear: Set Side = CallByName(o, member, VbMethod)
End Function
Private Function Entry(ByVal c As Chart) As Object
 On Error Resume Next
 Set Entry = c.Legend.LegendEntries(1)
End Function

Private Function Said(ByVal v As Variant) As String
 Dim one
 If IsArray(v) Then
  For Each one In v: Said = Said & "," & Said1(one): Next
  Said = "{" & Mid(Said, 2) & "}"
 Else
  Said = Said1(v)
 End If
End Function
Private Function Said1(ByVal v As Variant) As String
 Select Case VarType(v)
 Case vbNull: Said1 = "Null"
 Case vbEmpty: Said1 = "Empty"
 Case vbError: Said1 = "Error"
 Case Else: Said1 = TypeName(v) & " " & Replace(Replace(CStr(v), vbCr, "\r"), vbLf, "\n")
 End Select
End Function

Private Sub Reads(ByVal what As String, ByVal o As Object, ByVal members As String)
 Dim m, v
 If o Is Nothing Then Print #8, kind & vbTab & what & vbTab & "" & vbTab & "not there": Exit Sub
 For Each m In Split(members, " ")
  Print #8, kind & vbTab & what & vbTab & m & vbTab & Read(o, CStr(m))
 Next
End Sub
Private Function Read(ByVal o As Object, ByVal m As String) As String
 Dim v
 On Error GoTo Failed
 If m = "PivotLayout" Or m = "WallsAndGridlines2D" Then Read = TypeName(CallByName(o, m, VbGet)): Exit Function
 v = CallByName(o, m, VbGet)
 Read = Said(v)
 Exit Function
Failed:
 Read = "error " & Err.Number & " " & Err.Description
End Function

Private Sub Sets(ByVal what As String, ByVal o As Object, ByVal pairs As Variant)
 Dim i, r As String
 If o Is Nothing Then Print #8, kind & vbTab & what & vbTab & "set" & vbTab & "not there": Exit Sub
 For i = 0 To UBound(pairs) Step 2
  r = Put(o, CStr(pairs(i)), pairs(i + 1))
  Print #8, kind & vbTab & what & vbTab & pairs(i) & " = " & pairs(i + 1) & vbTab & r & " -> " & Read(o, CStr(pairs(i)))
 Next
End Sub
Private Function Put(ByVal o As Object, ByVal m As String, ByVal v As Variant) As String
 On Error GoTo Failed
 CallByName o, m, VbLet, v
 Put = "taken"
 Exit Function
Failed:
 Put = "error " & Err.Number & " " & Err.Description
End Function

Private Sub Calls(ByVal what As String, ByVal o As Object, ByVal members As String)
 Dim m
 If o Is Nothing Then Print #8, kind & vbTab & what & vbTab & "call" & vbTab & "not there": Exit Sub
 For Each m In Split(members, " ")
  Print #8, kind & vbTab & what & vbTab & m & "()" & vbTab & Called(o, CStr(m)) & " selected " & TypeName(Selection)
 Next
End Sub
Private Function Called(ByVal o As Object, ByVal m As String) As String
 Dim v
 On Error GoTo Failed
 v = CallByName(o, m, VbMethod)
 Called = Said(v)
 Exit Function
Failed:
 Called = "error " & Err.Number & " " & Err.Description
End Function
