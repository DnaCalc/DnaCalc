Attribute VB_Name = "Bundle3"
Option Explicit
' Questions of 1 January 2027 and what Excel answered (excel.txt). The test calls each Sub without arguments; `f` is its open file.
Private f As Integer

Private Sub Say(ByVal who As String, ByVal what As String)
    Print #f, who & " | " & what
    Debug.Print who & " | " & what
End Sub

Private Sub Failed(ByVal who As String, ByVal stepName As String)
    If Err.Number <> 0 Then Say who, stepName & ": error " & Err.Number & " " & Err.Description
    Err.Clear
End Sub

Private Function Shown(ByVal r As Range) As String
    Dim c As Range
    For Each c In r.Cells
        Shown = Shown & "[" & c.Formula & " = " & c.Text & "] "
    Next
End Function

Private Sub GroupByOneAmount()
    Dim b As Workbook, s As Worksheet, i As Long, sortBy As Variant, outText As String, r As Range, c As Range
    Set b = Workbooks.Add(xlWBATWorksheet): Set s = b.Worksheets(1)
    For i = 1 To 6
        s.Cells(i, 1).Value = Array("x", "x", "y", "y", "z", "z")(i - 1)
        s.Cells(i, 2).Value = Array("a", "b", "c", "d", "e", "f")(i - 1)
        s.Cells(i, 3).Value = Array(10, 10, 20, 5, 10, 10)(i - 1)
    Next
    For Each sortBy In Array("{-3,-2}", "{-3,2}")
        On Error Resume Next
        s.Range("F1").ClearContents
        s.Range("F1").Formula2 = "=GROUPBY(A1:B6,C1:C6,SUM,0,0," & sortBy & ",,1)"
        Failed "groupby-amount-then-more", "enter " & sortBy
        Set r = Nothing
        Set r = s.Range("F1").SpillingToRange
        outText = s.Range("F1").Text
        If Not r Is Nothing Then
            outText = ""
            For Each c In r.Cells
                outText = outText & c.Text & " "
            Next
        End If
        Say "groupby-amount-then-more", sortBy & ": " & outText
        Err.Clear
        On Error GoTo 0
    Next
    b.Close False
End Sub

Private Function FilteredList(ByVal s As Worksheet) As Range
    Dim i As Long
    s.Range("A1:C1").Value = Array("A", "B", "C")
    For i = 2 To 8
        s.Cells(i, 1).Value = IIf(i = 3 Or i = 5, "n", "y")
        s.Cells(i, 2).Value = i
        s.Cells(i, 3).Formula = "=B" & i & "*10"
    Next
    s.Range("A1:C8").AutoFilter 1, "y"
    Set FilteredList = s.Range("B1:C8")
End Function

Private Sub FilteredPasteFormulas()
    Dim b As Workbook, s As Worksheet, how As Variant, i As Long
    For Each how In Array(xlPasteFormulas, xlPasteAllExceptBorders, xlPasteFormulasAndNumberFormats)
        Set b = Workbooks.Add(xlWBATWorksheet): Set s = b.Worksheets(1)
        On Error Resume Next
        FilteredList(s).Copy
        s.Range("H1").PasteSpecial how
        Failed "filtered-paste-formulas", "paste " & how
        Application.CutCopyMode = False
        s.AutoFilterMode = False
        For i = 2 To 6
            Say "filtered-paste-formulas", "way " & how & " row " & i & ": " & Shown(s.Range("H" & i & ":I" & i))
        Next
        On Error GoTo 0
        b.Close False
    Next
End Sub

Private Sub InsertCopiedFiltered()
    Dim b As Workbook, s As Worksheet, t As Worksheet, i As Long
    Set b = Workbooks.Add(xlWBATWorksheet): Set s = b.Worksheets(1)
    Set t = b.Worksheets.Add(After:=s)
    t.Range("A2").Value = "below"
    On Error Resume Next
    Set s = b.Worksheets(1)
    FilteredList s
    s.Rows("2:6").Copy
    t.Rows(2).Insert
    Failed "insert-copied-filtered", "insert"
    Application.CutCopyMode = False
    For i = 2 To 8
        Say "insert-copied-filtered", "row " & i & ": " & Shown(t.Range("A" & i & ":C" & i))
    Next
    b.Close False
End Sub

Private Sub FallbackPrice()
    Dim b As Workbook, s As Worksheet, v As Variant, i As Long
    On Error Resume Next
    Set b = Workbooks.Add(xlWBATWorksheet): Set s = b.Worksheets(1)
    For i = 2 To 4
        s.Cells(i, 1).Value = Array("Milk", "Bread", "")(i - 2)
        s.Cells(i, 2).Value = Array(100, 75, "")(i - 2)
        s.Cells(i, 3).Value = Array("Milk", "Bread", "Tea")(i - 2)
        s.Cells(i, 4).Value = Array(2, 1, 10)(i - 2)
        s.Cells(i + 4, 4).Formula2 = "=XLOOKUP(C" & i & ",A2:A3,B2:B3,E2)"
        s.Cells(i + 4, 5).Formula2 = "=D" & i & "*D" & i + 4
    Next
    s.Range("A4:B4").ClearContents
    s.Range("B6").Formula2 = "=SUMPRODUCT(D2:D4,XLOOKUP(C2:C4,A2:A3,B2:B3,E2))"
    s.Range("B7").Formula2 = "=SUMPRODUCT(D2:D4,XLOOKUP(C2:C4,A2:A3,B2:B3,E2+0))"
    s.Range("B8").Formula2 = "=SUM(E6:E8)"
    s.Range("B9").Formula2 = "=2*B2+B3+10*E2"
    s.Range("B10").Formula2 = "=SUM(XLOOKUP(C2:C4,A2:A3,B2:B3,E2))"
    Failed "fallback-price", "build"
    For Each v In Array("25", "50", "=NA()")
        s.Range("E2").Formula = v
        Application.CalculateFull
        For i = 6 To 10
            Say "fallback-price", "E2 " & v & " B" & i & " " & s.Range("B" & i).Formula2 & " = " & s.Range("B" & i).Text
        Next
    Next
    b.Close False
End Sub

Private Sub SheetActivateOtherBook()
    Dim a As Workbook, b As Workbook, box As Object
    Set a = Workbooks.Add(xlWBATWorksheet): a.Worksheets(1).Name = "Main"
    a.Worksheets.Add(After:=a.Worksheets(1)).Name = "Limits"
    a.Worksheets("Limits").Range("D5").Value = 100
    Set b = Workbooks.Add(xlWBATWorksheet)
    On Error Resume Next
    b.Activate
    Set box = a.Worksheets("Main").TextBoxes.Add(20, 20, 80, 20)
    box.Formula = "=Limits!$D$5"
    Failed "sheet-activate-other-book", "without Activate"
    Say "sheet-activate-other-book", "without Activate: formula [" & box.Formula & "] text [" & box.Text & "] the other workbook is active " & (ActiveWorkbook Is a)
    a.Worksheets("Main").Activate
    Say "sheet-activate-other-book", "after Activate of its worksheet: the other workbook is active " & (ActiveWorkbook Is a)
    a.Close False: b.Close False
End Sub

Private Sub TextUnderConditionalFormat()
    Dim b As Workbook, s As Worksheet
    Set b = Workbooks.Add(xlWBATWorksheet): Set s = b.Worksheets(1)
    s.Range("A1").Value = 5: s.Range("A1").NumberFormat = """USD ""0.00"
    On Error Resume Next
    s.Range("A1").FormatConditions.Add(xlCellValue, xlGreater, "0").NumberFormat = """EUR ""0.00"
    Failed "cf-text", "add rule"
    Say "cf-text", "Text [" & s.Range("A1").Text & "] DisplayFormat.NumberFormat [" & s.Range("A1").DisplayFormat.NumberFormat & "]"
    b.Close False
End Sub

Private Sub AutoFillNumberThenEmpty()
    Dim b As Workbook, s As Worksheet, i As Long, outText As String
    Set b = Workbooks.Add(xlWBATWorksheet): Set s = b.Worksheets(1)
    s.Range("B2").Value = 17
    On Error Resume Next
    s.Range("B2:B3").AutoFill s.Range("B2:B10")
    Failed "autofill-number-empty", "fill"
    For i = 2 To 10
        outText = outText & "[" & s.Cells(i, 2).Formula & "] "
    Next
    Say "autofill-number-empty", outText
    b.Close False
End Sub

Private Sub FormulaInMerged()
    Dim b As Workbook, s As Worksheet
    Set b = Workbooks.Add(xlWBATWorksheet): Set s = b.Worksheets(1)
    s.Range("B2:C2").Merge
    On Error Resume Next
    s.Range("C2").Formula = "=1+1"
    Failed "merged-formula", "set"
    Say "merged-formula", "C2 [" & s.Range("C2").Formula & "] B2 [" & s.Range("B2").Formula & "]"
    s.Range("B2:C2").UnMerge
    Say "merged-formula", "after Unmerge C2 [" & s.Range("C2").Formula & "]"
    b.Close False
End Sub

Private Sub RemoveDuplicateDates()
    Dim b As Workbook, s As Worksheet
    Set b = Workbooks.Add(xlWBATWorksheet): Set s = b.Worksheets(1)
    s.Range("A1:A2").Value = 46388
    s.Range("A1").NumberFormat = "yyyy-mm-dd": s.Range("A2").NumberFormat = "d mmmm yyyy"
    On Error Resume Next
    s.Range("A1:A2").RemoveDuplicates 1, xlNo
    Failed "duplicate-dates", "remove"
    Say "duplicate-dates", "A1 [" & s.Range("A1").Text & "] A2 [" & s.Range("A2").Text & "]"
    b.Close False
End Sub

Private Sub ChartTwoColumns()
    Dim b As Workbook, s As Worksheet, way As Variant, v As Variant, x As Variant, outText As String, ch As Object
    For Each way In Array("A3 filled", "A3 empty")
        Set b = Workbooks.Add(xlWBATWorksheet): Set s = b.Worksheets(1)
        s.Range("A2").Value = "East": s.Range("B2").Value = "Pens": s.Range("B3").Value = "Ink"
        If way = "A3 filled" Then s.Range("A3").Value = "West"
        s.Range("C2").Value = 5: s.Range("C3").Value = 7
        On Error Resume Next
        Set ch = s.ChartObjects.Add(150, 10, 300, 200).Chart
        With ch.SeriesCollection.NewSeries
            .Values = s.Range("C2:C3")
            .XValues = s.Range("A2:B3")
        End With
        v = ch.SeriesCollection(1).XValues
        outText = ""
        For Each x In v
            outText = outText & "[" & x & "] "
        Next
        Failed "chart-two-columns", CStr(way)
        Say "chart-two-columns", way & ": " & outText
        On Error GoTo 0
        b.Close False
    Next
End Sub

Private Sub GoToLockedCell()
    Dim b As Workbook, s As Worksheet
    Set b = Workbooks.Add(xlWBATWorksheet): Set s = b.Worksheets(1)
    s.Range("A1").Locked = False
    s.Protect
    s.EnableSelection = xlUnlockedCells
    s.Range("A1").Select
    On Error Resume Next
    Application.Goto s.Range("C4")
    Failed "goto-locked", "Goto"
    Say "goto-locked", "Application.Goto: active " & ActiveCell.Address
    ExecuteExcel4Macro "FORMULA.GOTO(""R6C3"")"
    Failed "goto-locked", "FORMULA.GOTO"
    Say "goto-locked", "FORMULA.GOTO: active " & ActiveCell.Address
    b.Close False
End Sub

Private Sub AtTextsplit()
    Dim b As Workbook, s As Worksheet, i As Long, c As Variant
    Set b = Workbooks.Add(xlWBATWorksheet): Set s = b.Worksheets(1)
    s.Range("A1").Value = "a-b:c": s.Range("A2").Value = True
    On Error Resume Next
    s.Range("D1").Formula = "=TEXTSPLIT(A1,IF(A2,{""-"","":""},"":""))"
    Failed "at-textsplit", "enter TEXTSPLIT"
    Say "at-textsplit", "Formula " & s.Range("D1").Formula & " | Formula2 " & s.Range("D1").Formula2 & " | " & s.Range("D1").Text
    s.Range("D3").Formula = s.Range("D1").Formula
    Say "at-textsplit", "entered again: " & s.Range("D3").Formula2 & " HasArray " & s.Range("D3").HasArray
    s.Range("H1").Formula = "=SUM(COUNTIFS(A1:A4,D1:D3,C1:C4,E1:E3,B1:B4,D1:D3))"
    Failed "at-textsplit", "enter COUNTIFS"
    Say "at-textsplit", "COUNTIFS Formula " & s.Range("H1").Formula & " | Formula2 " & s.Range("H1").Formula2
    b.Close False
End Sub

Private Function TwoRowTable(ByVal s As Worksheet) As ListObject
    s.Range("A1").Value = "Name": s.Range("B1").Value = "Amount"
    s.Range("A2").Value = "x": s.Range("B2").Value = 10
    s.Range("A3").Value = "y": s.Range("B3").Value = 20
    Set TwoRowTable = s.ListObjects.Add(xlSrcRange, s.Range("A1:B3"), , xlYes)
End Function

Private Sub TotalsRowFormats()
    Dim b As Workbook, s As Worksheet, lo As ListObject, c As Range
    Set b = Workbooks.Add(xlWBATWorksheet): Set s = b.Worksheets(1)
    Set lo = TwoRowTable(s)
    On Error Resume Next
    With s.Range("A3:B3")
        .Font.Bold = True: .Interior.Color = vbYellow: .NumberFormat = "0.00"
    End With
    s.Range("B2:B3").Validation.Add xlValidateWholeNumber, xlValidAlertStop, xlLessEqual, "100"
    s.Range("B2:B3").FormatConditions.Add(xlCellValue, xlGreater, "5").Font.Italic = True
    Failed "totals-row-formats", "set up"
    lo.ShowTotals = True
    Failed "totals-row-formats", "ShowTotals"
    For Each c In lo.TotalsRowRange.Cells
        Dim v As String
        v = "no rule"
        v = "validation type " & c.Validation.Type
        Err.Clear
        Say "totals-row-formats", c.Address(False, False) & " bold " & c.Font.Bold & " fill " & c.Interior.Color & " format " & c.NumberFormat & " | " & v & " | conditions " & c.FormatConditions.Count
    Next
    b.Close False
End Sub

Private Sub TotalsRowReferences()
    Dim b As Workbook, s As Worksheet, lo As ListObject
    Set b = Workbooks.Add(xlWBATWorksheet): Set s = b.Worksheets(1)
    Set lo = TwoRowTable(s)
    On Error Resume Next
    lo.ShowTotals = True
    lo.ListColumns(2).TotalsCalculation = xlTotalsCalculationSum
    s.Range("F1").Formula = "=B4": s.Range("F2").Formula = "=SUM(B2:B4)"
    Failed "totals-row-references", "set up"
    Say "totals-row-references", "shown: F1 " & s.Range("F1").Formula & " = " & s.Range("F1").Text & " | F2 " & s.Range("F2").Formula & " = " & s.Range("F2").Text
    lo.ShowTotals = False
    Failed "totals-row-references", "hide"
    Say "totals-row-references", "hidden: F1 " & s.Range("F1").Formula & " = " & s.Range("F1").Text & " | F2 " & s.Range("F2").Formula & " = " & s.Range("F2").Text
    lo.ShowTotals = True
    Failed "totals-row-references", "show again"
    Say "totals-row-references", "shown again: F1 " & s.Range("F1").Formula & " = " & s.Range("F1").Text & " | F2 " & s.Range("F2").Formula & " = " & s.Range("F2").Text
    b.Close False
End Sub

Private Sub ActiveListName()
    Dim r As Worksheet, o As OLEObject, src As Variant
    Set r = ThisWorkbook.Worksheets.Add(After:=ThisWorkbook.Worksheets(1)): r.Name = "Results"
    r.Range("A1").Value = "apple": r.Range("A2").Value = "pear"
    ThisWorkbook.Names.Add "Kinds", "=Results!$A$1:$A$2"
    For Each src In Array("Kinds", "Results!A1:A2")
        Set o = ThisWorkbook.Worksheets(1).OLEObjects.Add(ClassType:="Forms.ComboBox.1", Left:=20, Top:=20, Width:=120, Height:=20)
        o.ListFillRange = src
        Say "activex-list-name", "set " & src & ": ListFillRange [" & o.ListFillRange & "] ListCount " & o.Object.ListCount
        o.Delete
    Next
End Sub

Private Sub TwoThirds()
    Dim s As Worksheet
    Set s = Workbooks.Add(xlWBATWorksheet).Worksheets(1)
    s.Range("A1").Formula2 = CDbl(2 / 3)
    Say "two-thirds", "Formula2: the same double " & (s.Range("A1").Value2 = CDbl(2 / 3)) & ", reads as " & TypeName(s.Range("A1").Formula2) & " " & s.Range("A1").Formula2
    s.Range("A1").Formula = CDbl(2 / 3)
    Say "two-thirds", "Formula: the same double " & (s.Range("A1").Value2 = CDbl(2 / 3)) & ", reads as " & TypeName(s.Range("A1").Formula)
    s.Range("A1").FormulaR1C1 = CDbl(2 / 3)
    Say "two-thirds", "FormulaR1C1: the same double " & (s.Range("A1").Value2 = CDbl(2 / 3))
    s.Range("B1:B3").Formula2 = s.Evaluate("{1;2;3}/3")
    Say "two-thirds", "an array by Formula2: the same double " & (s.Range("B2").Value2 = CDbl(2 / 3))
End Sub

Private Sub ErrorWords()
    Dim s As Worksheet, k As Variant
    Set s = Workbooks.Add(xlWBATWorksheet).Worksheets(1)
    s.Range("B1").Formula = "=ERROR.TYPE(A1)"
    For Each k In Array("#CALC!", "#SPILL!", "#N/A", "#DIV/0!", "#GETTING_DATA", "#FIELD!", "#BUSY!", "#calc!")
        s.Range("A1").Formula = k
        Say "error-words", k & ": error " & IsError(s.Range("A1").Value) & ", type " & s.Range("B1").Text
    Next
End Sub

Private Sub GroupBySorts()
    Dim s As Worksheet, k As Variant, c As Range, outText As String
    Set s = Workbooks.Add(xlWBATWorksheet).Worksheets(1)
    s.Range("A1:C6").Value = s.Evaluate("{""x"",""a"",10;""x"",""b"",10;""y"",""c"",20;""y"",""d"",5;""z"",""e"",10;""z"",""f"",10}")
    For Each k In Array("-3,,1", "-2,,1", "{-3;-2},,1", "{-3,-2}", "{-3,2}", "-3", "{1,-3},,1", "{-3},,1")
        s.Range("F1").Formula2 = "=GROUPBY(A1:B6,C1:C6,SUM,0,0," & k & ")"
        outText = ""
        For Each c In s.Range("F1:H6").Cells
            outText = outText & "[" & c.Text & "]"
        Next
        Say "groupby", k & ": " & Replace(outText, "[]", "")
    Next
End Sub

Private Sub ByReference(ByRef x As Variant, ByVal y As Variant)
    x = y
End Sub

Private Sub FixedText()
    Dim a As String * 4
    a = "ab": ByReference a, "longer": Say "fixed-text", "longer text [" & a & "]"
    a = "ab": ByReference a, "x": Say "fixed-text", "shorter text [" & a & "]"
    a = "ab": ByReference a, 12: Say "fixed-text", "a number [" & a & "]"
End Sub
