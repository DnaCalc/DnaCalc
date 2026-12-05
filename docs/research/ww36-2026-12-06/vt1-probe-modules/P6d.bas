Option Explicit
Private Function Try(ByVal ws As Worksheet, ByVal addr As String) As String
    Dim r As Range
    On Error Resume Next
    Set r = ws.Range(addr)
    If Err.Number <> 0 Then
        Try = addr & " -> ERR " & Err.Number & " " & Err.Description
    Else
        Try = addr & " -> " & r.Address(External:=True)
    End If
End Function
Public Function Run() As String
    Dim w1 As Worksheet, w2 As Worksheet, s As String
    Set w1 = ThisWorkbook.Worksheets(1)
    Set w2 = ThisWorkbook.Worksheets.Add(After:=w1)
    w2.Name = "Other"
    ThisWorkbook.Names.Add Name:="GlobalN", RefersTo:="=Other!$B$2"
    w1.Names.Add Name:="LocalN", RefersTo:="=Other!$C$3"
    ThisWorkbook.Names.Add Name:="SameSheetN", RefersTo:="=" & w1.Name & "!$D$4"
    s = Try(w1, "Other!A1") & "; " & Try(w1, "'Other'!A1:B2") & "; " & Try(w1, "GlobalN") & "; " & Try(w1, "LocalN") & "; " & Try(w1, "SameSheetN") & "; " & Try(w2, "SameSheetN") & "; " & Try(w1, "Missing!A1") & "; " & Try(w1, "NoName") & "; " & Try(w1, "[" & ThisWorkbook.Name & "]Other!A1") & "; " & Try(w1, "A1") & "; " & Try(w1, "$A$1") & "; " & Try(w1, "a1")
    Run = s
End Function
