Option Explicit
Private Sub Workbook_Open()
    UserForm1.Show
    ThisWorkbook.Worksheets(1).Range("B1").Value2 = "after"
End Sub
