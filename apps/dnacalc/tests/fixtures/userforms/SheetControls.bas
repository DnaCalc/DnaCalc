Option Explicit

Private Sub RunButton_Click()
    RunButton.Caption = "Pressed"
    Me.Range("A1").Value2 = Me.Range("A1").Value2 + 1
End Sub

Private Sub Words_Change()
    Me.Range("A2").Value2 = Words.Text
End Sub

Private Sub Steps_Change()
    Me.Range("A3").Value2 = Steps.Value
End Sub

Private Sub Ask_Click()
    Me.Range("A4").Value2 = MsgBox("Go on?", vbYesNo, "Controls")
End Sub
