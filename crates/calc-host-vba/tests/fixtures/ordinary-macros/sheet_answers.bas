Private Sub Seed()
 Worksheets("Data").Activate
 Range("A1:E1").Value = Array("Part", "Qty", "Rate", "Total", "Region")
 Range("A2:C2").Value = Array("Small bolt", 3, 2.5): Range("E2").Value = "West"
 Range("A3:C3").Value = Array("Long bolt", 1, 4.75): Range("E3").Value = "West"
 Range("A4:C4").Value = Array("Large nut", 8, 1.25): Range("E4").Value = "North"
 Range("A5:C5").Value = Array("Flat washer", 5, 0.5): Range("E5").Value = "West"
 Range("A6:C6").Value = Array("Lock washer", 2, 0.75): Range("E6").Value = "North"
 Range("D2:D6").Formula = "=B2*C2"
End Sub

Public Function TellKind(v As Variant) As String
 TellKind = TypeName(v)
End Function
Public Function GiveBack(v As Variant) As Variant
 GiveBack = v
End Function
Public Function PlaceOf(cells As Range) As String
 PlaceOf = cells.Address
End Function
Public Function Wider(cells As Range) As Range
 Set Wider = cells.Resize(cells.Rows.Count + 1, cells.Columns.Count + 1)
End Function
Public Function NameOf(o As Object) As String
 NameOf = o.Name
End Function
Public Function SumOf(a() As Double) As Double
 Dim i As Long
 For i = LBound(a) To UBound(a): SumOf = SumOf + a(i): Next
End Function
Public Function SumAll(v As Variant) As Double
 Dim one
 For Each one In v: SumAll = SumAll + one: Next
End Function
Public Function Letters() As String()
 Dim a(1) As String
 a(0) = "a": a(1) = "b"
 Letters = a
End Function
Public Sub AddTo(c As Collection, ByVal what As String)
 c.Add what
End Sub
Public Function NewList() As Collection
 Set NewList = New Collection
 NewList.Add 1
End Function
Public Sub Raise(ByRef n As Long)
 n = n + 1
End Sub
Public Function Declared(ByVal d As Double, ByVal n As Long, ByVal b As Boolean) As String
 Declared = d & " " & n & " " & b
End Function
Public Function LeftOut(Optional a As Variant, Optional b As Variant) As String
 LeftOut = IsMissing(a) & " " & b
End Function
Public Function Through(v As Variant) As Variant
 Through = Application.Run("SumAll", v)
End Function
Public Sub DoNothing()
End Sub
