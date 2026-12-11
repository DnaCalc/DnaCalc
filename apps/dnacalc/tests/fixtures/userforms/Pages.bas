Option Explicit
Private Sub MultiPage1_Change()
    ThisWorkbook.Worksheets(1).Range("A1").Value2 = "page " & MultiPage1.SelectedItem.Caption
End Sub
Private Sub TabStrip1_Change()
    ThisWorkbook.Worksheets(1).Range("A2").Value2 = "tab " & TabStrip1.Value
End Sub
Private Sub SpinButton1_Change()
    ThisWorkbook.Worksheets(1).Range("A3").Value2 = "spin " & SpinButton1.Value
End Sub
Private Sub CommandButton1_Click()
    Unload Me
End Sub
