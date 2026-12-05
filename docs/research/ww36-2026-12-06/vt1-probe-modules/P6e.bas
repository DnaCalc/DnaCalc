Option Explicit
Public Function Run() As String
    Dim ws As Worksheet, s As String, t As Variant, i As Long
    Set ws = ThisWorkbook.Worksheets(1)
    t = Array(" =1+1", "  =SUM(1,2)", " +1", " -1", " @A1", Chr(9) & "=1+1", "=1+1", "'=1+1", " ""=1""", "=")
    For i = 0 To UBound(t)
        ws.Cells(i + 1, 1).NumberFormat = "General"
        ws.Cells(i + 1, 1).Value2 = t(i)
        s = s & "[" & Replace(t(i), Chr(9), "<TAB>") & "] HasFormula=" & ws.Cells(i + 1, 1).HasFormula & " Type=" & TypeName(ws.Cells(i + 1, 1).Value2) & " V2=[" & ws.Cells(i + 1, 1).Value2 & "] F=[" & ws.Cells(i + 1, 1).Formula & "] Prefix=[" & ws.Cells(i + 1, 1).PrefixCharacter & "]; "
    Next i
    Run = s
End Function
