Option Explicit
' Excel's answers: border-lines.tsv. Does an index of none take the lines of a range's borders away?

Private Function Sides(ByVal R As Range) As String
    Dim E As Variant
    For Each E In Array(7, 8, 9, 10, 11, 12)
        On Error Resume Next
        Sides = Sides & " " & E & ":" & R.Borders(E).LineStyle & "/" & R.Borders(E).ColorIndex & "/" & R.Borders(E).Weight
        If Err.Number <> 0 Then Sides = Sides & " " & E & ":error " & Err.Number
        Err.Clear
        On Error GoTo 0
    Next
End Function

Public Sub AskBorderLines()
    Dim B As Workbook, S As Worksheet, Address As Variant, Given As Variant, F As Integer, R As Range
    Set B = Workbooks.Add(xlWBATWorksheet): Set S = B.Worksheets(1)
    F = FreeFile: Open ThisWorkbook.Path & "\border-lines.tsv" For Output As #F
    For Each Address In Array("B2", "B2:C3")
        For Each Given In Array(-4142, -1, 0, -4105)
            S.Cells.Clear: Set R = S.Range(Address)
            R.Borders.LineStyle = 1: R.Borders.Weight = 4: R.Borders.ColorIndex = 5
            R.Borders.ColorIndex = Given
            Print #F, "All borders of " & Address & ", index " & Given & vbTab & Sides(R)
            S.Cells.Clear
            R.Borders.LineStyle = 1: R.Borders.ColorIndex = 5
            R.Borders(9).ColorIndex = Given
            Print #F, "Bottom border of " & Address & ", index " & Given & vbTab & Sides(R)
            S.Cells.Clear
            R.Borders.ColorIndex = Given
            Print #F, "All borders of " & Address & " without lines, index " & Given & vbTab & Sides(R)
        Next
    Next
    Close #F
    B.Close False
End Sub
