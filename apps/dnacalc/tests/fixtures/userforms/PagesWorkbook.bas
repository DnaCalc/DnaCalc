Option Explicit
Private Sub Workbook_Open()
    Ev.Show
    ThisWorkbook.Worksheets(1).Range("B1").Value2 = "after"
End Sub
