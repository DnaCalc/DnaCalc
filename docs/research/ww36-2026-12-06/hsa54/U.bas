Option Explicit
Private Function Desc(v As Variant) As String
    Dim s As String, r As Long, c As Long
    s = "VT=" & VarType(v) & "/" & TypeName(v)
    If IsArray(v) Then
        s = s & " dims=" & ArrDims(v) & " lb1=" & LBound(v, 1) & " ub1=" & UBound(v, 1)
        On Error Resume Next
        s = s & " lb2=" & LBound(v, 2) & " ub2=" & UBound(v, 2)
        On Error GoTo 0
        s = s & " ["
        On Error Resume Next
        For r = LBound(v, 1) To UBound(v, 1)
            For c = LBound(v, 2) To UBound(v, 2)
                s = s & TypeName(v(r, c)) & ":" & CStr(v(r, c)) & ";"
            Next c
        Next r
        On Error GoTo 0
        s = s & "]"
    Else
        s = s & " val=" & CStr(v)
    End If
    Desc = s
End Function
Private Function ArrDims(v As Variant) As Long
    Dim i As Long, t As Long
    On Error Resume Next
    Do
        i = i + 1
        t = UBound(v, i)
        If Err.Number <> 0 Then Exit Do
    Loop
    ArrDims = i - 1
End Function
Private Function Try(ws As Object, a As String, b As String) As String
    Dim v As Variant
    On Error Resume Next
    v = Application.Union(ws.Range(a), ws.Range(b)).Value2
    If Err.Number <> 0 Then
        Try = "ERR " & Err.Number & " " & Err.Description
    Else
        Try = Desc(v)
    End If
End Function
Public Function Run() As String
    Dim ws As Object
    Set ws = ActiveWorkbook.Worksheets(1)
    ws.Range("A2").Value2 = 7
    ws.Range("A3").Value2 = 10
    ws.Range("C4").Value2 = 9
    Run = "fwd: " & Try(ws, "A2:A3", "C4") & vbLf & "rev: " & Try(ws, "C4", "A2:A3") & vbLf & "col: " & Try(ws, "C4", "A:A")
End Function
