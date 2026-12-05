Option Explicit
Public Function Run() As String
    Dim s As String, w1 As Worksheet, w2 As Worksheet, cm As Object
    Set w1 = ThisWorkbook.Worksheets(1)
    Set w2 = ThisWorkbook.Worksheets.Add(After:=w1)
    w2.Name = "Other"
    Set cm = ThisWorkbook.VBProject.VBComponents("ThisWorkbook").CodeModule
    cm.AddFromString "Public Function R2() As String" & vbCrLf & "R2 = Range(""A1"").Address(External:=True)" & vbCrLf & "Range(""A1"").Value = 22" & vbCrLf & "End Function"
    ThisWorkbook.VBProject.VBComponents(w1.CodeName).CodeModule.AddFromString "Public Function R3() As String" & vbCrLf & "R3 = ThisWorkbook.R2()" & vbCrLf & "End Function"
    w2.Activate
    On Error Resume Next
    s = "ThisWorkbook(active=Other): " & CallByName(w1, "R3", VbMethod)
    If Err.Number <> 0 Then s = s & "ERR " & Err.Number & " " & Err.Description: Err.Clear
    s = s & "; Sheet1!A1=" & w1.Range("A1").Value & "; Other!A1=" & w2.Range("A1").Value
    Run = s
End Function


