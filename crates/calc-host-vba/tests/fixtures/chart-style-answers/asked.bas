Private Function Colour(ByVal f As Object) As String
 On Error Resume Next
 Dim v: v = "!": v = f.Visible
 If v = 0 Then Colour = "none": Exit Function
 v = "!": v = Hex(f.ForeColor.RGB): If Err.Number <> 0 Then v = "!" & Err.Number: Err.Clear
 Colour = v
 v = "": v = f.ForeColor.ObjectThemeColor & ";" & Round(f.ForeColor.Brightness, 2): Err.Clear
 Colour = Colour & ";" & v
 v = 0: v = f.Transparency: If v <> 0 Then Colour = Colour & ";t" & Round(v, 2)
End Function
Private Function Edge(ByVal o As Object) As String
 On Error Resume Next
 Dim v: Edge = Colour(o.Format.Line)
 v = "!": v = o.Format.Line.Weight: If Edge <> "none" Then Edge = Edge & ";" & v
End Function
Private Function Letrs(ByVal o As Object) As String
 On Error Resume Next
 Dim v: v = "!": v = o.Font.Size & ";" & o.Font.Bold & ";" & Hex(o.Font.Color) & ";" & o.Font.Name
 If Err.Number <> 0 Then v = "!" & Err.Number
 Letrs = v
End Function
Private Function Look(ByVal c As Chart) As String
 On Error Resume Next
 Dim r As String, i, j, a, s, v
 v = "!": v = c.ChartStyle: r = "style=" & v: v = "!": v = c.ChartColor: r = r & " colour=" & v
 r = r & " area=" & Colour(c.ChartArea.Format.Fill) & "," & Edge(c.ChartArea) & " plot=" & Colour(c.PlotArea.Format.Fill) & "," & Edge(c.PlotArea)
 r = r & " title=" & c.HasTitle
 If c.HasTitle Then r = r & "," & Replace(c.ChartTitle.Text, vbLf, "|") & "," & Letrs(c.ChartTitle) & "," & c.ChartTitle.IncludeInLayout & "," & c.ChartTitle.Position
 r = r & " legend=" & c.HasLegend
 If c.HasLegend Then r = r & "," & c.Legend.Position & "," & Letrs(c.Legend) & "," & c.Legend.IncludeInLayout
 r = r & " table=" & c.HasDataTable
 If c.HasDataTable Then r = r & "," & c.DataTable.ShowLegendKey & "," & c.DataTable.HasBorderOutline & "," & c.DataTable.HasBorderHorizontal
 For i = 1 To 2
  v = "!": v = c.HasAxis(i): r = r & " axis" & i & "=" & v
  If v = True Then
   Set a = c.Axes(i)
   r = r & "," & a.TickLabelPosition & "," & a.MajorTickMark & "," & a.MinorTickMark & "," & Letrs(a.TickLabels) & "," & Edge(a)
   r = r & ",title:" & a.HasTitle: If a.HasTitle Then r = r & ":" & a.AxisTitle.Text & ":" & a.AxisTitle.Orientation & ":" & Letrs(a.AxisTitle)
   r = r & ",major:" & a.HasMajorGridlines: If a.HasMajorGridlines Then r = r & ":" & Edge(a.MajorGridlines)
   r = r & ",minor:" & a.HasMinorGridlines: If a.HasMinorGridlines Then r = r & ":" & Edge(a.MinorGridlines)
  End If
 Next
 Err.Clear: v = "!": v = c.ChartGroups(1).GapWidth: r = r & " gap=" & v
 v = "!": v = c.ChartGroups(1).Overlap: r = r & "," & v
 v = "!": v = c.ChartGroups(1).DoughnutHoleSize: r = r & "," & v & "," & c.ChartGroups(1).HasDropLines & "," & c.ChartGroups(1).HasHiLoLines & "," & c.ChartGroups(1).HasUpDownBars
 For i = 1 To c.SeriesCollection.Count
  Set s = c.SeriesCollection(i)
  r = r & " s" & i & "=" & Colour(s.Format.Fill) & "," & Edge(s)
  v = "!": v = s.MarkerStyle & ":" & s.MarkerSize & ":" & Hex(s.MarkerBackgroundColor) & ":" & Hex(s.MarkerForegroundColor): Err.Clear: r = r & ",mark:" & v
  v = "!": v = s.Smooth: Err.Clear: r = r & ",smooth:" & v
  v = "!": v = s.Format.Fill.Type & ":" & s.Format.Fill.GradientStops.Count: Err.Clear: r = r & ",fill:" & v
  v = "!": v = s.Format.Shadow.Visible & ":" & s.Format.Shadow.Blur & ":" & Round(s.Format.Shadow.OffsetX, 2) & ":" & Round(s.Format.Shadow.OffsetY, 2) & ":" & Round(s.Format.Shadow.Transparency, 2): Err.Clear: r = r & ",shadow:" & v
  v = "!": v = s.Trendlines.Count: If v > 0 Then v = v & ":" & s.Trendlines(1).Type & ":" & s.Trendlines(1).DisplayEquation & ":" & s.Trendlines(1).DisplayRSquared
  Err.Clear: r = r & ",trend:" & v
  r = r & ",labels:" & s.HasDataLabels
  If s.HasDataLabels Then
   v = "!": v = s.DataLabels.Position: Err.Clear: r = r & ":" & v
   v = "!": v = s.HasLeaderLines: Err.Clear
   r = r & ":" & s.DataLabels.ShowValue & ":" & s.DataLabels.ShowCategoryName & ":" & s.DataLabels.ShowPercentage & ":" & s.DataLabels.ShowSeriesName & ":" & v & ":" & Letrs(s.DataLabels)
  End If
 Next
 If c.SeriesCollection.Count = 1 Then
  For j = 1 To 5: r = r & " p" & j & "=" & Colour(c.SeriesCollection(1).Points(j).Format.Fill) & "," & Edge(c.SeriesCollection(1).Points(j)): Next
 End If
 Look = r
End Function
Private Function Fresh(ByVal kind As Long, ByVal how As Long, Optional ByVal style As Long = -1) As Chart
 Dim i: For i = w.ChartObjects.Count To 1 Step -1: w.ChartObjects(i).Delete: Next
 Dim from As Range: Set from = w.Range(IIf(kind = 5 Or kind = -4120, "A1:B6", "A1:D6"))
 from.Select
 Select Case how
 Case 0: Set Fresh = w.ChartObjects.Add(250, 10, 360, 216).Chart: Fresh.ChartType = kind: Fresh.SetSourceData from
 Case 1: Set Fresh = w.Shapes.AddChart2(style, kind, 250, 10, 360, 216).Chart
 Case 2: Set Fresh = w.Shapes.AddChart(kind, 250, 10, 360, 216).Chart
 End Select
End Function
Private Sub Dress(ByVal c As Chart)
 c.HasTitle = True: c.ChartTitle.Text = "Mine": c.ChartTitle.Font.Size = 20: c.ChartTitle.Font.Color = 255
 c.HasLegend = True: c.Legend.Position = -4152: c.Legend.Font.Bold = True
 c.ChartArea.Format.Fill.ForeColor.RGB = RGB(255, 255, 200): c.PlotArea.Format.Fill.ForeColor.RGB = RGB(200, 255, 255)
 c.SeriesCollection(1).Format.Fill.ForeColor.RGB = RGB(1, 2, 3): c.SeriesCollection(2).HasDataLabels = True
 c.Axes(2).MajorGridlines.Format.Line.ForeColor.RGB = RGB(9, 9, 9): c.ChartGroups(1).GapWidth = 33
End Sub
Private Function w() As Worksheet
Set w = ActiveSheet
End Function
