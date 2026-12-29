Attribute VB_Name = "PrintExtent"
' What a sheet prints when formats reach past its data. One line for each case, tab-separated:
' case, what was done, pages, rows of the horizontal breaks (count), vertical breaks (count), used range.
' Data: B3 holds 1. The sheet has no print area. Needs a printer (Microsoft Print to PDF). Writes nothing to disk but the answers.
Option Explicit
Dim S As Worksheet, Doing As String, Out As String

Sub Main()
    Dim I As Integer, B As Workbook
    Set B = Workbooks.Add(xlWBATWorksheet)
    For I = 1 To 24
        Set S = B.Worksheets.Add
        S.Range("B3").Value = 1
        Doing = ""
        On Error Resume Next
        Err.Clear
        Prepare I
        If Err.Number <> 0 Then Doing = Doing & " (error " & Err.Number & ")"
        Err.Clear
        Dim P As String, H As String, V As String
        P = "?": P = CStr(S.PageSetup.Pages.Count)
        If Err.Number <> 0 Then P = "error " & Err.Number: Err.Clear
        H = "?": H = CStr(S.HPageBreaks.Count)
        If Err.Number <> 0 Then H = "error " & Err.Number: Err.Clear
        V = "?": V = CStr(S.VPageBreaks.Count)
        If Err.Number <> 0 Then V = "error " & Err.Number: Err.Clear
        On Error GoTo 0
        Out = Out & Format(I, "00") & vbTab & Doing & vbTab & P & vbTab & H & vbTab & V & vbTab & S.UsedRange.Address(False, False) & vbCrLf
    Next
    B.Close False
    Dim F As Integer: F = FreeFile
    Open ThisWorkbook.Path & "\print-extent.tsv" For Output As #F
    Print #F, Out;
    Close #F
End Sub

Private Sub Prepare(ByVal I As Integer)
    Select Case I
    Case 1: Doing = "nothing else"
    Case 2: Doing = "all cells white": S.Cells.Interior.Color = vbWhite
    Case 3: Doing = "all cells yellow": S.Cells.Interior.Color = vbYellow
    Case 4: Doing = "column AZ yellow": S.Columns("AZ").Interior.Color = vbYellow
    Case 5: Doing = "row 500 yellow": S.Rows(500).Interior.Color = vbYellow
    Case 6: Doing = "AZ500 yellow": S.Range("AZ500").Interior.Color = vbYellow
    Case 7: Doing = "AZ500 white": S.Range("AZ500").Interior.Color = vbWhite
    Case 8: Doing = "AZ500 border": S.Range("AZ500").Borders(xlEdgeBottom).LineStyle = xlContinuous
    Case 9: Doing = "AZ500 number format": S.Range("AZ500").NumberFormat = "0.00"
    Case 10: Doing = "AZ500 bold": S.Range("AZ500").Font.Bold = True
    Case 11: Doing = "AZ500 centered": S.Range("AZ500").HorizontalAlignment = xlCenter
    Case 12: Doing = "AZ500 unlocked": S.Range("AZ500").Locked = False
    Case 13: Doing = "AY499:AZ500 merged": S.Range("AY499:AZ500").Merge
    Case 14: Doing = "AZ500 empty text": S.Range("AZ500").Formula = "="""""
    Case 15: Doing = "AZ500 apostrophe": S.Range("AZ500").Value = "'"
    Case 16: Doing = "AZ500 note": S.Range("AZ500").AddComment "x"
    Case 17: Doing = "AZ500 validation": S.Range("AZ500").Validation.Add xlValidateWholeNumber, xlValidAlertStop, xlBetween, "1", "5"
    Case 18: Doing = "AZ500 conditional fill, true": S.Range("AZ500").FormatConditions.Add(xlExpression, , "=TRUE").Interior.Color = vbYellow
    Case 19: Doing = "row 500 height 40": S.Rows(500).RowHeight = 40
    Case 20: Doing = "column AZ width 20": S.Columns("AZ").ColumnWidth = 20
    Case 21: Doing = "C1:C20000 yellow": S.Range("C1:C20000").Interior.Color = vbYellow
    Case 22: Doing = "all white, then A500 number format": S.Cells.Interior.Color = vbWhite: S.Range("A500").NumberFormat = "0.00"
    Case 23: Doing = "column AZ right border": S.Columns("AZ").Borders(xlEdgeRight).LineStyle = xlContinuous
    Case 24: Doing = "row 500 bottom border": S.Rows(500).Borders(xlEdgeBottom).LineStyle = xlContinuous
    End Select
End Sub
