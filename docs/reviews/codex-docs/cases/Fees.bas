Public Function CountRows() As Double
    CountRows = DnaCall("ROWS", Array(100, 200, 300))
End Function

Public Function Track() As String
    Dim amounts(1 To 3, 1 To 1) As Variant
    amounts(1, 1) = 100
    amounts(2, 1) = 200
    amounts(3, 1) = 300
    Track = CStr(DnaCall("ROWS", Array(100, 200, 300))) & " x " & CStr(DnaCall("COLUMNS", Array(100, 200, 300))) & " vs " & CStr(DnaCall("ROWS", amounts)) & " x " & CStr(DnaCall("COLUMNS", amounts))
End Function

Public Function DeliveryFees() As Double
    DeliveryFees = 25 * DnaCall("ROWS", Array(100, 200, 300))
End Function

Public Function ColumnFees() As Double
    Dim orders(1 To 3, 1 To 1) As Variant
    orders(1, 1) = 100
    orders(2, 1) = 200
    orders(3, 1) = 300
    ColumnFees = 25 * DnaCall("ROWS", orders)
End Function
