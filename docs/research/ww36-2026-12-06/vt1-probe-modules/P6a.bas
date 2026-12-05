Option Explicit
Public Function Run() As String
    Dim x As Long, y As Long
    x = 0
    ' comment ending with continuation _
    x = 5
    y = 0
    Rem remark ending with continuation _
    y = 7
    Run = "x=" & x & ";y=" & y
End Function
