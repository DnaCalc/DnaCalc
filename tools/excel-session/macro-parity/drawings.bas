Option Explicit

Public Sub ColumnChart()
    Dim plot As Chart
    Set plot = ActiveSheet.ChartObjects.Add(330, 20, 260, 145).Chart
    plot.ChartType = xlColumnClustered
    plot.SetSourceData Source:=Range("A1:B6"), PlotBy:=xlColumns
    plot.HasTitle = True
    plot.ChartTitle.Text = "Orders by part"
    Observe 2, 1, plot.SeriesCollection.Count
    Observe 2, 2, plot.ChartTitle.Text
End Sub

Public Sub ChartSeries()
    Dim plot As Chart
    Dim seriesItem As Series
    Set plot = ActiveSheet.ChartObjects.Add(330, 20, 260, 145).Chart
    plot.ChartType = xlLine
    Set seriesItem = plot.SeriesCollection.NewSeries
    seriesItem.Name = "Quantities"
    seriesItem.XValues = Range("A2:A6")
    seriesItem.Values = Range("B2:B6")
    Observe 3, 1, "series " & seriesItem.Formula
End Sub

Public Sub ChartLegendAndAxes()
    Dim plot As Chart
    Set plot = ActiveSheet.ChartObjects.Add(330, 20, 260, 145).Chart
    plot.ChartType = xlColumnClustered
    plot.SetSourceData Range("B1:C6"), xlColumns
    plot.HasLegend = True
    plot.Legend.Position = xlLegendPositionBottom
    plot.Axes(xlValue).MinimumScale = 0
    Observe 4, 1, plot.Legend.Position
    Observe 4, 2, plot.Axes(xlValue).MinimumScale
End Sub

Public Sub ShapeRectangle()
    Dim badge As Shape
    Set badge = ActiveSheet.Shapes.AddShape(msoShapeRectangle, 32, 140, 110, 30)
    badge.Name = "ParityBadge"
    badge.Fill.ForeColor.RGB = RGB(26, 84, 146)
    badge.Line.Visible = msoFalse
    Observe 5, 1, badge.Width
    Observe 5, 2, badge.Fill.ForeColor.RGB
    Observe 5, 3, ActiveSheet.Shapes("ParityBadge").Name
End Sub

Public Sub ShapeTextbox()
    Dim label As Shape
    Set label = ActiveSheet.Shapes.AddTextbox(msoTextOrientationHorizontal, 25, 155, 110, 30)
    label.TextFrame.Characters.Text = "Pending orders"
    Observe 6, 1, label.TextFrame.Characters.Text
End Sub

Public Sub MoveShapeAndLine()
    Dim mark As Shape
    Set mark = ActiveSheet.Shapes.AddLine(32, 160, 145, 190)
    mark.Left = 48
    mark.Line.ForeColor.RGB = RGB(46, 83, 73)
    mark.Line.Weight = 2
    Observe 7, 1, mark.Left
    Observe 7, 2, mark.Line.Weight
End Sub
