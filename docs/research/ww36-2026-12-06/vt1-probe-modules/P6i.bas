Option Explicit
Private Function Try(ByVal ws As Worksheet, ByVal nm As String) As String
    On Error Resume Next
    ws.Name = nm
    If Err.Number <> 0 Then
        Try = nm & " -> ERR " & Err.Number & " " & Err.Description
        Err.Clear
    Else
        Try = nm & " -> ok(" & ws.Name & ")"
    End If
End Function
Public Function Run() As String
    Dim ws As Worksheet, s As String, n As Variant
    Set ws = ThisWorkbook.Worksheets.Add(After:=ThisWorkbook.Worksheets(1))
    For Each n In Array("History", "history", "HISTORY", "Histor", "History2", " History", "History ", "Hist" & "ory")
        s = s & Try(ws, CStr(n)) & "; "
    Next n
    On Error Resume Next
    Dim w2 As Worksheet
    Set w2 = ThisWorkbook.Worksheets.Add(After:=ws)
    w2.Name = "Hold"
    s = s & "Add after ok; "
    Run = s
End Function
