Attribute VB_Name = "ChartKindQuestions"
Option Explicit
' How Excel makes pies with a second plot, surfaces and pillars of other shapes (dc-3zb90).
' Save a new macro workbook in a folder of its own, import this module and run AskChartKinds. Every member that is read
' or set catches its own error. The answers go to chart-kind-questions.tsv and the charts to chart-kinds-by-excel.xlsx,
' both beside the workbook. Nothing else is written, and no window needs an answer.
Private n As Integer

Public Sub AskChartKinds()
    Dim b As Workbook, w As Worksheet, c As Chart, kinds, k, i As Long, s As Series, o As ChartObject, m
    n = FreeFile
    Open ThisWorkbook.Path & "\chart-kind-questions.tsv" For Output As #n
    Print #n, "program" & vbTab & Application.Name & " " & Application.Version & " " & Application.Build
    Set b = Workbooks.Add(xlWBATWorksheet): Set w = b.Worksheets(1): w.Name = "Data"
    w.Range("A1:D1").Value = Array("", "x", "y", "z")
    For i = 1 To 12
        w.Cells(i + 1, 1).Value = "P" & i: w.Cells(i + 1, 2).Value = i: w.Cells(i + 1, 3).Value = 13 - i: w.Cells(i + 1, 4).Value = i Mod 5 + 1
    Next i

    ' The kinds that have numbers above 82.
    kinds = Array(68, 71, 83, 84, 85, 86, 87, 90, 91, 92, 93, 94, 95, 96, 97, 98, 99, 100, 105, 106, 112)
    For Each k In kinds
        Set o = w.ChartObjects.Add(250, 10 + w.ChartObjects.Count * 190, 320, 180): Set c = o.Chart
        c.SetSourceData w.Range(IIf(k = 68 Or k = 71, "A1:B7", IIf(k = 90 Or k = 91, "A1:D7", "A1:D7")))
        SetIt "kind " & k, c, "ChartType", k
        For Each m In Array("ChartType", "Type", "SubType", "BarShape", "HasLegend", "Elevation", "Rotation", "Perspective", "RightAngleAxes", "HeightPercent", "DepthPercent", "GapDepth", "HasTitle")
            Tell "kind " & k, c, CStr(m)
        Next m
        For Each m In Array("GapWidth", "Overlap", "VaryByCategories", "HasSeriesLines")
            Tell "kind " & k & " group", GroupOf(c), CStr(m)
        Next m
        For Each m In Array("BarShape", "ChartType", "Has3DEffect", "Type")
            Tell "kind " & k & " series", SeriesOf(c), CStr(m)
        Next m
    Next k

    ' Which points stand in the second plot by themselves, for each number of points.
    Set o = w.ChartObjects.Add(700, 10, 400, 240): Set c = o.Chart
    For i = 1 To 12
        c.SetSourceData w.Range("A1:B" & i + 1): c.ChartType = xlPieOfPie
        Set s = c.SeriesCollection(1)
        Print #n, "second of " & i & vbTab & Second(s, i) & " split " & Told(c.ChartGroups(1), "SplitType") & " " & Told(c.ChartGroups(1), "SplitValue") & " points " & Told(s.Points, "Count")
    Next i

    ' The ways to split, with six points: 1 2 3 4 5 6 of 21.
    c.SetSourceData w.Range("A1:B7"): c.ChartType = xlPieOfPie: Set s = c.SeriesCollection(1)
    Dim g As ChartGroup: Set g = c.ChartGroups(1)
    SetIt "by value", g, "SplitType", 2: Print #n, "by value alone" & vbTab & Second(s, 6) & " " & Told(g, "SplitValue")
    SetIt "by value 3", g, "SplitValue", 3: Print #n, "by value 3" & vbTab & Second(s, 6)
    SetIt "by percent", g, "SplitType", 3: Print #n, "by percent alone" & vbTab & Second(s, 6) & " " & Told(g, "SplitValue")
    SetIt "by percent 15", g, "SplitValue", 15: Print #n, "by percent 15" & vbTab & Second(s, 6)
    SetIt "by position", g, "SplitType", 1: Print #n, "by position alone" & vbTab & Second(s, 6) & " " & Told(g, "SplitValue")
    SetIt "by position 4", g, "SplitValue", 4: Print #n, "by position 4" & vbTab & Second(s, 6)
    SetIt "by position 6", g, "SplitValue", 6: Print #n, "by position 6" & vbTab & Second(s, 6)
    SetIt "by position 0", g, "SplitValue", 0: Print #n, "by position 0" & vbTab & Second(s, 6)
    SetIt "by position 2", g, "SplitValue", 2
    SetIt "custom", g, "SplitType", 4: Print #n, "custom alone" & vbTab & Second(s, 6) & " " & Told(g, "SplitValue")
    SetIt "point 1", s.Points(1), "SecondaryPlot", True: Print #n, "point 1 moved" & vbTab & Second(s, 6) & " " & Told(g, "SplitType")
    SetIt "back", g, "SplitType", 1: SetIt "back", g, "SplitValue", 2
    SetIt "point 1", s.Points(1), "SecondaryPlot", True: Print #n, "point 1 moved from position" & vbTab & Second(s, 6) & " " & Told(g, "SplitType")

    ' Where the slices stand: the middle of the circle and the corners of slices, in points.
    Dim sizes, gaps, z, y
    sizes = Array(75, 50, 150): gaps = Array(150, 0, 100, 300)
    For Each k In Array(xlPieOfPie, xlBarOfPie)
        c.ChartType = k: Set g = c.ChartGroups(1): Set s = c.SeriesCollection(1)
        c.HasLegend = False: c.HasTitle = False
        SetIt "places", g, "SplitType", 1: SetIt "places", g, "SplitValue", 2
        For Each z In sizes
            For Each y In gaps
                g.SecondPlotSize = z: g.GapWidth = y
                Places "places " & k & " size " & z & " gap " & y, c, s
            Next y
        Next z
        g.SecondPlotSize = 75: g.GapWidth = 150
        SetIt "labels " & k, s, "HasDataLabels", True
        SetIt "labels " & k, s.DataLabels, "ShowCategoryName", True
        SetIt "labels " & k, s.DataLabels, "ShowPercentage", True
        For i = 1 To 7
            Print #n, "label " & k & " " & i & vbTab & LabelOf(s, i)
        Next i
        c.HasLegend = True
        Print #n, "legend " & k & vbTab & Told(c.Legend.LegendEntries, "Count")
        SetIt "lines " & k, g, "HasSeriesLines", False
        SetIt "lines " & k, g, "HasSeriesLines", True
    Next k

    ' Shapes of pillars.
    c.SetSourceData w.Range("A1:D7"): c.ChartType = xl3DColumnClustered
    For i = 0 To 6
        SetIt "all pillars", c, "BarShape", i
        Print #n, "all pillars " & i & vbTab & Told(c, "ChartType") & " " & Told(c.SeriesCollection(1), "BarShape") & " " & Told(c.SeriesCollection(2), "BarShape")
    Next i
    SetIt "one pillar", c.SeriesCollection(2), "BarShape", 3
    Print #n, "one pillar" & vbTab & Told(c, "ChartType") & " " & Told(c, "BarShape") & " " & Told(c.SeriesCollection(1), "BarShape") & " " & Told(c.SeriesCollection(2), "BarShape")

    ' The parts of a surface.
    c.ChartType = xlSurface
    Print #n, "surface parts" & vbTab & Told(c.SeriesCollection, "Count") & " " & Told(c.Legend.LegendEntries, "Count")
    For i = 1 To 3
        Print #n, "surface axis " & i & vbTab & AxisOf(c, i)
    Next i
    On Error Resume Next
    Application.DisplayAlerts = False
    b.SaveAs ThisWorkbook.Path & "\chart-kinds-by-excel.xlsx", xlOpenXMLWorkbook
    Print #n, "saved" & vbTab & Err.Number & " " & Err.Description
    b.Close False
    Application.DisplayAlerts = True
    Close #n
End Sub

Private Function GroupOf(ByVal c As Chart) As Object
    On Error Resume Next
    Set GroupOf = c.ChartGroups(1)
End Function

Private Function SeriesOf(ByVal c As Chart) As Object
    On Error Resume Next
    Set SeriesOf = c.SeriesCollection(1)
End Function

Private Function AxisOf(ByVal c As Chart, ByVal kind As Long) As String
    Dim a As Object
    On Error Resume Next
    Set a = c.Axes(kind)
    If Err.Number <> 0 Then AxisOf = "error " & Err.Number & " " & Err.Description: Exit Function
    AxisOf = Told(a, "Type") & " " & Told(a, "MajorTickMark") & " " & Told(a, "TickLabelPosition") & " " & Told(a, "HasMajorGridlines") & " " & Told(a, "Crosses")
End Function

Private Function Second(ByVal s As Series, ByVal count As Long) As String
    Dim i As Long
    For i = 1 To count
        Second = Second & Mid(Told(s.Points(i), "SecondaryPlot"), 9, 1)
    Next i
End Function

Private Sub Places(ByVal what As String, ByVal c As Chart, ByVal s As Series)
    Dim i As Long, t As String
    t = Told(c.PlotArea, "InsideLeft") & " " & Told(c.PlotArea, "InsideTop") & " " & Told(c.PlotArea, "InsideWidth") & " " & Told(c.PlotArea, "InsideHeight")
    Print #n, what & " plot" & vbTab & t
    For i = 1 To 7
        Print #n, what & " slice " & i & vbTab & Spot(s, i, 1) & "; " & Spot(s, i, 2) & "; " & Spot(s, i, 3) & "; " & Spot(s, i, 4) & "; " & Spot(s, i, 5)
    Next i
End Sub

Private Function Spot(ByVal s As Series, ByVal i As Long, ByVal place As Long) As String
    Dim p As Object
    On Error Resume Next
    Set p = s.Points(i)
    Spot = Format(p.PieSliceLocation(1, place), "0.00") & " " & Format(p.PieSliceLocation(2, place), "0.00")
    If Err.Number <> 0 Then Spot = "error " & Err.Number
End Function

Private Function LabelOf(ByVal s As Series, ByVal i As Long) As String
    Dim d As Object
    On Error Resume Next
    Set d = s.Points(i).DataLabel
    If Err.Number <> 0 Then LabelOf = "error " & Err.Number & " " & Err.Description: Exit Function
    LabelOf = Told(d, "Text") & " " & Told(d, "Position")
End Function

Private Function Told(ByVal o As Object, ByVal m As String) As String
    Dim v As Variant
    On Error Resume Next
    v = CallByName(o, m, VbGet)
    If Err.Number <> 0 Then Told = "error " & Err.Number & " " & Err.Description Else Told = TypeName(v) & " " & CStr(v)
End Function

Private Sub Tell(ByVal what As String, ByVal o As Object, ByVal m As String)
    Print #n, what & vbTab & m & vbTab & Told(o, m)
End Sub

Private Sub SetIt(ByVal what As String, ByVal o As Object, ByVal m As String, ByVal v As Variant)
    Dim t As String
    On Error Resume Next
    CallByName o, m, VbLet, v
    If Err.Number = 0 Then t = "taken" Else t = "error " & Err.Number & " " & Err.Description
    Print #n, what & " " & m & " = " & v & vbTab & t
End Sub
