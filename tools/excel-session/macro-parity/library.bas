Option Explicit

Public Sub CleanAndSplitText()
    Dim words As Variant
    words = Split(Trim$(Range("A2").Value2), " ")
    Observe 2, 1, UCase$(words(0))
    Observe 2, 2, LCase$(words(1))
    Observe 2, 3, UBound(words)
End Sub

Public Sub ReplaceAndSearchText()
    Dim part As String
    part = Range("A3").Value2
    Observe 3, 1, InStr(1, part, "BOLT", vbTextCompare)
    Observe 3, 2, Replace(part, "bolt", "screw", 1, -1, vbTextCompare)
    Observe 3, 3, Right$(part, 4)
End Sub

Public Sub DateArithmetic()
    Dim delivery As Date
    delivery = DateAdd("m", 1, DateSerial(2024, 1, 31))
    Range("G2").NumberFormat = "yyyy-mm-dd"
    Range("G2").Value = delivery
    Observe 4, 1, Range("G2").Text
    Observe 4, 2, DateDiff("d", DateSerial(2024, 2, 1), delivery)
    Observe 4, 3, Range("G2").Value2
End Sub

Public Sub DateAndCurrencyTypes()
    Range("G2").NumberFormat = "yyyy-mm-dd"
    Range("G2").Value2 = 45351
    Range("G3").NumberFormat = "$0.00"
    Range("G3").Value2 = 12.34567
    Observe 5, 1, TypeName(Range("G2").Value)
    Observe 5, 2, TypeName(Range("G3").Value)
    Observe 5, 3, CDbl(Range("G3").Value)
End Sub

Public Sub DictionaryTotals()
    Dim totals As Object
    Dim row As Long
    Dim region As String
    Set totals = CreateObject("Scripting.Dictionary")
    For row = 2 To 6
        region = Cells(row, 5).Value2
        If Not totals.Exists(region) Then totals.Add region, 0
        totals(region) = totals(region) + Cells(row, 2).Value2
    Next row
    Observe 6, 1, totals.Count
    Observe 6, 2, totals.Item("West")
End Sub

Public Sub DictionaryCompareMode()
    Dim parts As Object
    Dim keys As Variant
    Set parts = CreateObject("Scripting.Dictionary")
    parts.CompareMode = vbTextCompare
    parts.Add "Bolt", 7
    parts.Key("bolt") = "Screw"
    keys = parts.Keys
    Observe 7, 1, parts.Exists("SCREW")
    Observe 7, 2, keys(0)
    Observe 7, 3, parts.Item("screw")
End Sub

Public Sub ReadTextFile()
    Dim handle As Integer
    Dim line As String
    handle = FreeFile
    Open ThisWorkbook.Path & Application.PathSeparator & "stock.txt" For Input As #handle
    Line Input #handle, line
    Close #handle
    Observe 8, 1, line
End Sub

Public Sub WriteTextFile()
    Dim handle As Integer
    Dim path As String
    Dim line As String
    path = ThisWorkbook.Path & Application.PathSeparator & "stock-out.txt"
    handle = FreeFile
    Open path For Output As #handle
    Print #handle, "Order quantity: " & Range("B2").Value2
    Close #handle
    handle = FreeFile
    Open path For Input As #handle
    Line Input #handle, line
    Close #handle
    Observe 9, 1, line
End Sub

Public Sub FindFileAndLength()
    Dim path As String
    path = ThisWorkbook.Path & Application.PathSeparator & "stock.txt"
    Observe 10, 1, Dir$(path)
    Observe 10, 2, FileLen(path)
End Sub
