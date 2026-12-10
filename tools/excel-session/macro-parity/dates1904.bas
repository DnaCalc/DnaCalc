Option Explicit

Public Sub StoreDate1904()
    Range("G2").NumberFormat = "yyyy-mm-dd"
    Range("G2").Value = DateSerial(2024, 2, 29)
    Observe 2, 1, ThisWorkbook.Date1904
    Observe 2, 2, Range("G2").Value2
    Observe 2, 3, Range("G2").Text
End Sub

Public Sub ReadDate1904()
    Range("G2").NumberFormat = "yyyy-mm-dd"
    Range("G2").Value2 = 1
    Observe 3, 1, Year(Range("G2").Value)
    Observe 3, 2, Month(Range("G2").Value)
    Observe 3, 3, Day(Range("G2").Value)
End Sub

Public Sub CopyDateValue1904()
    Range("G2:G3").NumberFormat = "yyyy-mm-dd"
    Range("G2").Value2 = 43889
    Range("G3").Value = Range("G2").Value
    Observe 4, 1, Range("G2").Value2
    Observe 4, 2, Range("G3").Value2
    Observe 4, 3, Range("G3").Text
End Sub
