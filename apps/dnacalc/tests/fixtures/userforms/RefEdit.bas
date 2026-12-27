Option Explicit
Private Sub UserForm_Initialize()
    ThisWorkbook.Worksheets(1).Range("A1").Value2 = TypeName(RefEdit1) & " " & RefEdit1.Value
End Sub
Private Sub RefEdit1_Change()
    ThisWorkbook.Worksheets(1).Range("A2").Value2 = RefEdit1.Value & " has " & Range(RefEdit1.Value).Count & " cells"
End Sub
