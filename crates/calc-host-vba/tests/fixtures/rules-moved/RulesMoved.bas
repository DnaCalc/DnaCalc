Attribute VB_Name = "RulesMoved"
Option Explicit
' What a rule reads after its own sheet, and then the sheet of its limit, went to another workbook. 1 January 2027.
' Import into a saved workbook, run RunRulesMoved. It writes rules-moved-answers.txt beside the workbook.
' It uses only workbooks it makes itself. Excel answered on 1 January 2027: excel.tsv.
Private f As Integer

Public Sub RunRulesMoved()
    Dim how As Long
    f = FreeFile
    Open ThisWorkbook.Path & Application.PathSeparator & "rules-moved-answers.txt" For Output As #f
    Print #f, "build | " & Application.Version & "." & Application.Build & " country " & Application.International(xlCountrySetting)
    Application.DisplayAlerts = False
    Application.Calculation = xlCalculationAutomatic
    For how = 1 To 5
        Ask how
    Next
    Application.DisplayAlerts = True
    Close #f
End Sub

' 1: Rules moves, then Limits. 2: Limits moves, then Rules. 3: both move together. 4: both are copied together.
' 5: Rules alone is copied, then Limits alone.
Private Sub Ask(ByVal how As Long)
    Dim a As Workbook, b As Workbook, s As Worksheet, t As Worksheet, c As Object, v As Variant
    Set a = Workbooks.Add(xlWBATWorksheet): Set s = a.Worksheets(1): s.Name = "Rules"
    Set t = a.Worksheets.Add(After:=s): t.Name = "Limits": a.Worksheets.Add After:=t
    Set b = Workbooks.Add(xlWBATWorksheet)
    On Error Resume Next
    ' Excel ran without a.Activate. DNA Calc needs it for the text box: finding sheet-activate-other-book.
    a.Activate: s.Activate
    t.Range("D5").Value = 50: t.Range("D6").Value = 40
    s.Range("A1").Value = 40
    s.Range("A1").Validation.Add xlValidateWholeNumber, xlValidAlertStop, xlBetween, "1", "=Limits!$D$5"
    s.Range("A2").Value = 40
    s.Range("A2").Validation.Add xlValidateList, xlValidAlertStop, , "=Limits!$D$5:$D$6"
    s.Range("A1").FormatConditions.Add xlExpression, , "=A1<=Limits!$D$5"
    Set c = s.Range("B1:B3").FormatConditions.AddColorScale(2)
    c.ColorScaleCriteria(1).Type = xlConditionValueFormula: c.ColorScaleCriteria(1).Value = "=Limits!$D$5"
    s.TextBoxes.Add(180, 90, 80, 20).Formula = "=Limits!$D$5"
    s.Range("C1").Formula = "=Limits!$D$5"
    Failed how, "set up"
    Select Case how
    Case 1
        s.Move Before:=b.Worksheets(1): Failed how, "move Rules"
        Tell how, "after Rules", b
        t.Move Before:=b.Worksheets(1): Failed how, "move Limits"
    Case 2
        t.Move Before:=b.Worksheets(1): Failed how, "move Limits"
        Tell how, "after Limits", a
        s.Move Before:=b.Worksheets(1): Failed how, "move Rules"
    Case 3
        a.Worksheets(Array("Rules", "Limits")).Move Before:=b.Worksheets(1): Failed how, "move both"
    Case 4
        a.Worksheets(Array("Rules", "Limits")).Copy Before:=b.Worksheets(1): Failed how, "copy both"
    Case 5
        s.Copy Before:=b.Worksheets(1): Failed how, "copy Rules"
        Tell how, "after Rules", b
        t.Copy Before:=b.Worksheets(1): Failed how, "copy Limits"
    End Select
    b.Worksheets("Limits").Range("D5").Value = 15
    Application.CalculateFull
    Tell how, "end, limit 15", b
    b.Close False: a.Close False
End Sub

Private Sub Tell(ByVal how As Long, ByVal when As String, ByVal b As Workbook)
    Dim s As Worksheet, i As Long, text As String
    On Error Resume Next
    Set s = b.Worksheets("Rules")
    Print #f, how & " | " & when & " | cell " & s.Range("C1").Formula & " shows " & s.Range("C1").Text
    For i = 1 To 2
        text = "none": text = s.Cells(i, 1).Validation.Formula1 & " / " & s.Cells(i, 1).Validation.Formula2
        Err.Clear
        text = text & " Value " & s.Cells(i, 1).Validation.Value
        Print #f, how & " | " & when & " | validation A" & i & " " & text
    Next
    Print #f, how & " | " & when & " | conditions in A1: " & s.Range("A1").FormatConditions.Count & ", in B1: " & s.Range("B1").FormatConditions.Count
    text = "none": text = s.Range("A1").FormatConditions(1).Formula1
    Print #f, how & " | " & when & " | condition " & text
    text = "none": text = s.Range("B1").FormatConditions(1).ColorScaleCriteria(1).Value
    Print #f, how & " | " & when & " | color scale " & text
    text = "none": text = s.TextBoxes(1).Formula & " shows " & s.TextBoxes(1).Text
    Print #f, how & " | " & when & " | text box " & text
    Err.Clear
End Sub

Private Sub Failed(ByVal how As Long, ByVal stepName As String)
    If Err.Number <> 0 Then Print #f, how & " | " & stepName & ": error " & Err.Number & " " & Err.Description
    Err.Clear
End Sub
