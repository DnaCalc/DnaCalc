# How the test workbooks here were made

`chart-button.xlsm` is our own work. It has a table, a column chart named "Region chart" and a button from Excel's
Form Controls that runs `Module1.ShowNextRegion`. The file was written with XlsxWriter 3.3.5, and its macro project with
the example `vba_workbook` of `calc-doc` (code name `Sales` for the sheet). Each press shows the next row of the table in
the chart. The macro:

```vba
Option Explicit

' The button on the sheet runs this. It shows the next region in the chart.
Public Sub ShowNextRegion()
    Dim ws As Worksheet, target As Chart, row As Long
    Set ws = ThisWorkbook.Worksheets("Sales")
    row = ws.Range("H1").Value + 1
    If row > 7 Then row = 4
    ws.Range("H1").Value = row
    Set target = ws.ChartObjects("Region chart").Chart
    With target.SeriesCollection(1)
        .Values = ws.Range(ws.Cells(row, 2), ws.Cells(row, 5))
        .XValues = ws.Range("B3:E3")
        .Name = ws.Cells(row, 1).Value
        .Points(1).Format.Fill.ForeColor.RGB = RGB(237, 125, 49)
    End With
    target.HasTitle = True
    target.ChartTitle.Text = "Sales of " & ws.Cells(row, 1).Value
End Sub
```

`macro-slow.xlsm` is our own work, made in the same way. `A2` is `=Slow(A1)`, and the macro takes half a second for each
call:

```vba
Option Explicit

' A function that takes its time: half a second for each call.
Public Function Slow(ByVal x As Double) As Double
    Dim began As Double
    began = Timer
    Do While Timer - began < 0.5
    Loop
    Slow = x * x * x
End Function
```
