Option Explicit
Private Function PF() As Double
    PF = 1
End Function
Public Sub PS()
End Sub
Public Function PUB() As Double
    PUB = 2
End Function
Public Function PUBV() As Variant
    PUBV = 3
End Function
Public Function Run() As String
    Dim ws As Worksheet, s As String, f As Variant, i As Long
    Set ws = ThisWorkbook.Worksheets(1)
    f = Array("=PF()", "=PS()", "=PUB()", "=PUBV()", "=P6b.PF()", "=P6b.PS()", "=P6b.PUB()")
    For i = 0 To UBound(f)
        ws.Cells(i + 1, 1).Formula = f(i)
    Next i
    Application.Calculate
    For i = 0 To UBound(f)
        s = s & f(i) & " -> " & ws.Cells(i + 1, 1).Text & " [" & TypeName(ws.Cells(i + 1, 1).Value2) & "]; "
    Next i
    Run = s
End Function
