Option Explicit
Private Sub UserForm_Initialize()
    TextBox1.TextAlign = fmTextAlignRight
    TextBox1.Text = MsgBox("Before the form", vbYesNo)
End Sub
Private Sub CommandButton1_Click()
    ThisWorkbook.Worksheets(1).Range("A1").Value2 = TextBox1.Text & " " & TextBox1.TextAlign
    ThisWorkbook.Worksheets(1).Range("A2").Value2 = MsgBox("On the form", vbOKCancel)
    Unload Me
End Sub
