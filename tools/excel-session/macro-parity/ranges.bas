Option Explicit

Public Sub ActiveCellAndEnd()
    Range("A1").Select
    Observe 2, 1, ActiveCell.End(xlDown).Address
    Observe 2, 2, ActiveCell.CurrentRegion.Rows.Count
    Observe 2, 3, Cells(Rows.Count, 2).End(xlUp).Value2
End Sub

Public Sub FormulaAndOffset()
    Range("F2").FormulaR1C1 = "=RC[-4]*RC[-3]"
    Observe 3, 1, Range("E2").Offset(0, 1).Value2
    Observe 3, 2, "formula " & Range("F2").Formula
End Sub

Public Sub BulkValues()
    Dim data As Variant
    data = Range("B2:C4").Value2
    data(2, 1) = data(2, 1) + 10
    Range("G2:H4").Value2 = data
    Observe 4, 1, Range("G3").Value2
    Observe 4, 2, Range("H4").Value2
End Sub

Public Sub SingleKeySort()
    Range("A1:E6").Sort Key1:=Range("B2"), Order1:=xlDescending, Header:=xlYes
    Observe 5, 1, Range("A2").Value2
    Observe 5, 2, Range("D6").Value2
End Sub

Public Sub RecordedSort()
    With ActiveSheet.Sort
        .SortFields.Clear
        .SortFields.Add Key:=Range("E2:E6"), SortOn:=xlSortOnValues, Order:=xlAscending
        .SortFields.Add Key:=Range("B2:B6"), SortOn:=xlSortOnValues, Order:=xlDescending
        .SetRange Range("A1:E6")
        .Header = xlYes
        .MatchCase = False
        .Orientation = xlTopToBottom
        .Apply
    End With
    Observe 6, 1, Range("A2").Value2
    Observe 6, 2, Range("A6").Value2
End Sub

Public Sub FilterTextAndSubtotal()
    Range("A1:E6").AutoFilter Field:=5, Criteria1:="West"
    Observe 7, 1, Rows(4).Hidden
    Observe 7, 2, Application.WorksheetFunction.Subtotal(109, Range("B2:B6"))
End Sub

Public Sub FilterNumericAndShowAll()
    Range("A1:E6").AutoFilter Field:=2, Criteria1:=">=5"
    Observe 8, 1, Rows(3).Hidden
    ActiveSheet.ShowAllData
    Observe 8, 2, Rows(3).Hidden
    Observe 8, 3, ActiveSheet.AutoFilterMode
End Sub

Public Sub AdvancedUniqueCopy()
    Range("E1:E6").AdvancedFilter Action:=xlFilterCopy, CopyToRange:=Range("G1"), Unique:=True
    Observe 9, 1, Range("G2").Value2
    Observe 9, 2, Range("G3").Value2
End Sub

Public Sub CopyRelativeFormula()
    Range("D2").Copy Destination:=Range("D7")
    Observe 10, 1, "formula " & Range("D7").Formula
    Observe 10, 2, Range("D7").Value2
End Sub

Public Sub PasteValuesAndFormats()
    Range("D2:D4").NumberFormat = "0.000"
    Range("D2:D4").Copy
    Range("G2").PasteSpecial Paste:=xlPasteValuesAndNumberFormats
    Application.CutCopyMode = False
    Observe 11, 1, Range("G2").Value2
    Observe 11, 2, Range("G2").NumberFormat
    Observe 11, 3, Range("G2").HasFormula
End Sub

Public Sub PasteTranspose()
    Range("A1:C2").Copy
    Range("G2").PasteSpecial Paste:=xlPasteValues, Transpose:=True
    Application.CutCopyMode = False
    Observe 12, 1, Range("G4").Value2
    Observe 12, 2, Range("H3").Value2
End Sub

Public Sub InsertRow()
    Rows(3).Insert Shift:=xlDown, CopyOrigin:=xlFormatFromLeftOrAbove
    Range("A3").Value2 = "Restock"
    Observe 13, 1, Range("A4").Value2
    Observe 13, 2, "formula " & Range("D4").Formula
End Sub

Public Sub DeleteAndShift()
    Range("B3:C3").Delete Shift:=xlShiftUp
    Observe 14, 1, Range("B3").Value2
    Observe 14, 2, "formula " & Range("D3").Formula
End Sub

Public Sub FindNextMatch()
    Dim found As Range
    With Range("E2:E6")
        Set found = .Find(What:="West", After:=Range("E2"), LookIn:=xlValues, LookAt:=xlWhole, _
            SearchOrder:=xlByRows, SearchDirection:=xlNext, MatchCase:=False, SearchFormat:=False)
        Observe 15, 1, found.Address
        Set found = .FindNext(After:=found)
        Observe 15, 2, found.Address
    End With
End Sub

Public Sub ReplacePartOfText()
    Dim replaced As Boolean
    replaced = Range("A2:A6").Replace(What:="bolt", Replacement:="screw", LookAt:=xlPart, _
        SearchOrder:=xlByRows, MatchCase:=False, SearchFormat:=False, ReplaceFormat:=False)
    Observe 16, 1, replaced
    Observe 16, 2, Range("A2").Value2
End Sub

Public Sub MergeAndClearContents()
    Range("G2:H2").Merge
    Range("G2").Value2 = "Stock totals"
    Range("B3").ClearContents
    Observe 17, 1, Range("H2").MergeArea.Address
    Observe 17, 2, IsEmpty(Range("B3").Value2)
End Sub
