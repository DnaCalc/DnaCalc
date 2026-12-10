Option Explicit
Private Sub UserForm_Initialize()
    ListBox1.AddItem "Red"
    ListBox1.AddItem "Green"
    ListBox1.AddItem "Blue"
    ComboBox1.AddItem "Small"
    ComboBox1.AddItem "Large"
    Label1.Caption = "Your name"
End Sub
Private Sub TextBox1_Change()
    Label1.Caption = "Hello " & TextBox1.Text
End Sub
Private Sub TextBox1_BeforeUpdate(ByVal Cancel As MSForms.ReturnBoolean)
    If Len(TextBox1.Text) = 0 Then
        Label1.Caption = "Name needed"
        Cancel = True
    End If
End Sub
Private Sub TextBox1_Exit(ByVal Cancel As MSForms.ReturnBoolean)
    ThisWorkbook.Worksheets(1).Range("B2").Value2 = "left " & TextBox1.Text
End Sub
Private Sub ListBox1_DblClick(ByVal Cancel As MSForms.ReturnBoolean)
    ThisWorkbook.Worksheets(1).Range("B3").Value2 = "double " & ListBox1.Value
End Sub
Private Sub CheckBox1_Click()
    Frame1.Caption = "Rush: " & CheckBox1.Value
End Sub
Private Sub CommandButton1_Click()
    With ThisWorkbook.Worksheets(1)
        .Range("A1").Value2 = TextBox1.Text
        .Range("A2").Value2 = CheckBox1.Value
        If Not IsNull(ListBox1.Value) Then .Range("A3").Value2 = ListBox1.Value
        .Range("A4").Value2 = ComboBox1.Value
        .Range("A5").Value2 = OptionButton2.Value
        .Range("A6").Value2 = Label1.Caption
    End With
    Unload Me
End Sub
Private Sub CommandButton2_Click()
    ThisWorkbook.Worksheets(1).Range("A1").Value2 = "cancelled"
    Unload Me
End Sub
