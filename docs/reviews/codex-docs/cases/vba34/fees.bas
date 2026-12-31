Public Function CheckThis(ByVal n As Long) As Variant
Dim b As LongPtr, x As Variant
b = DnaWorkbookNew()
DnaPut b, "A1", "=STOCKHISTORY(""MSFT"",46000)"
If n = 1 Then DnaPut b, "A1", "=1/0"
If n = 2 Then DnaPut b, "A1", 150
DnaPut b, "B1", 10
If n = 3 Then
 CheckThis = DnaGet(b, "B1")
Else
 x = DnaGet(b, "A1:B1")
 CheckThis = x(1, 2)
End If
DnaWorkbookClose b
End Function
