Attribute VB_Name = "VisForms2"
Option Explicit
Public Function AskTwoButtons() As String
    Dim f As VisForm, one As VisButton2, two As VisButton2, start As String
    start = VisAsk.AskOne("begin forms")
    On Error GoTo Failed
    Set f = New VisForm
    Set one = New VisButton2: one.Tag = "one"
    Set two = New VisButton2: two.Tag = "two"
    Set one.Button = f.Controls("AskButton")
    Set two.Button = f.Controls("AskButton")
    f.Controls("AskButton").Value = True
    Note "|"
    Set one.Button = f.Controls("AskButton")
    f.Controls("AskButton").Value = True
    Unload f
Failed:
    AskTwoButtons = VisAsk.Said() & IIf(Err.Number <> 0, "error " & Err.Number, "")
End Function
