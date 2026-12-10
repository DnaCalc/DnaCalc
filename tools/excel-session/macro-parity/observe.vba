Private Sub Observe(ByVal row As Long, ByVal column As Long, ByVal value As Variant)
    ThisWorkbook.Worksheets("Results").Cells(row, column + 1).Value2 = value
End Sub
