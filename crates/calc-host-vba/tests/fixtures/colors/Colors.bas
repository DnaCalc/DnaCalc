Option Explicit
' What Interior, Font, Borders and Tab take as a color and as the number of one. Excel's answers: excel.tsv.
Private Out As String

Private Sub Say(ByVal What As String, ByVal Answer As String)
    Out = Out & What & vbTab & Answer & vbCrLf
End Sub

Public Sub AskColors()
    Dim B As Workbook, S As Worksheet, T As Variant, N As Variant, A As String, O As Object
    Set B = Workbooks.Add(xlWBATWorksheet): Set S = B.Worksheets(1)
    For Each N In Array("Interior", "Font", "Borders", "Tab")
        For Each T In Array("16777215", "255", " 255 ", "2,55", "red", "", 255.4, True, -1, 16777216, 33554431)
            If N = "Tab" Then Set O = S.Tab Else Set O = CallByName(S.Range("B2"), N, VbGet)
            On Error Resume Next
            O.Color = 65280: Err.Clear
            O.Color = T
            If Err.Number <> 0 Then A = "error " & Err.Number & " " & Err.Description Else A = "done"
            Err.Clear: A = A & " | " & O.Color
            On Error GoTo 0
            Say N & ".Color = " & TypeName(T) & " [" & T & "]", A
        Next
        For Each T In Array("3", "red", "", 3.6, 0, 57, -4142, -4105, -1, "-4142")
            If N = "Tab" Then Set O = S.Tab Else Set O = CallByName(S.Range("B2"), N, VbGet)
            On Error Resume Next
            O.ColorIndex = 5: Err.Clear
            O.ColorIndex = T
            If Err.Number <> 0 Then A = "error " & Err.Number & " " & Err.Description Else A = "done"
            Err.Clear: A = A & " | " & O.ColorIndex
            On Error GoTo 0
            Say N & ".ColorIndex = " & TypeName(T) & " [" & T & "]", A
        Next
    Next
    B.Close False
    Dim F As Integer: F = FreeFile
    Open ThisWorkbook.Path & "\color-and-combo.tsv" For Output As #F
    Print #F, Out;
    Close #F
End Sub
