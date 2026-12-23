Attribute VB_Name = "VisForms"
Option Explicit
Public Function AskForm(ByVal question As String) As String
    AskForm = VisAsk.AskOne("begin forms")
    On Error GoTo Failed
    Dim f As VisForm, b As VisButton
    Select Case question
        Case "FormHidden", "FormHiddenWatching"
            Set f = New VisForm
            If question = "FormHiddenWatching" Then Set f.Page = ThisWorkbook.Worksheets(1)
            f.Tag = "loaded"
            Set f = Nothing
            Note "let go"
            ThisWorkbook.Worksheets(1).Range("A1").Value2 = question
            Note "end"
        Case "FormButton", "FormButtonLater"
            Set f = New VisForm
            Set b = New VisButton
            Set b.Button = f.Controls("AskButton")
            If question = "FormButtonLater" Then
                Set b.Button = Nothing
                Set b.Button = f.Controls("AskButton")
            End If
            f.Controls("AskButton").Value = True
            Set b = Nothing
            Unload f
            Set f = Nothing
    End Select
    AskForm = VisAsk.Said()
    Exit Function
Failed:
    AskForm = VisAsk.Said() & "error " & Err.Number & " " & Err.Description
End Function
