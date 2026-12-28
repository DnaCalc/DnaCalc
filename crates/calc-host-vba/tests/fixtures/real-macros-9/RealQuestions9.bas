Attribute VB_Name = "RealQuestions9"
Option Explicit
' Find with an empty text, Replace past data validation, the panes of a window with frozen rows and columns, the Office Assistant.
' Run AskReal9 in a new macro-enabled workbook that is saved in a folder; the answers go to real-macros-9.tsv beside it.
' Nothing is printed, no window needs an answer. The workbook can be thrown away afterwards.
Private Doing As String
Private Found As String

Private Function At(ByVal R As Range) As String
    If R Is Nothing Then At = "Nothing" Else At = R.Address(0, 0)
End Function

Private Sub Fill(ByVal S As Worksheet)
    S.Cells.Clear
    S.Cells.Validation.Delete
    S.Range("A1").Value = "h": S.Range("A2").Value = "x": S.Range("A3").Formula = "=""""": S.Range("A5").Value = "y"
    S.Range("C1:C4").Value = 1
    S.Range("D9").Value = "last"
    S.Range("F1").Formula2 = "=SEQUENCE(3,1,1,0)"
    S.Range("G1").Value = 5: S.Range("G1").NumberFormat = ";;;"
    S.Range("H1").Value = "'"
End Sub

Private Function Panes(ByVal W As Window) As String
    Dim I As Long
    On Error Resume Next
    Panes = W.Panes.Count & " active " & W.ActivePane.Index
    For I = 1 To W.Panes.Count
        Panes = Panes & " | " & W.Panes(I).Index & " row " & W.Panes(I).ScrollRow & " column " & W.Panes(I).ScrollColumn & " from " & W.Panes(I).VisibleRange.Cells(1).Address(0, 0)
        If Err.Number <> 0 Then Panes = Panes & " error " & Err.Number: Err.Clear
    Next
End Function

Private Sub Act(ByVal S As Worksheet, ByVal I As Long)
    Dim W As Window
    Set W = ActiveWindow
    If I >= 30 And I < 50 Then
        W.FreezePanes = False: W.Split = False: W.ScrollRow = 1: W.ScrollColumn = 1
        W.SplitRow = IIf(I = 32, 0, 2): W.SplitColumn = IIf(I = 31, 0, 1): W.FreezePanes = True
    End If
    Select Case I
    Case 1: Doing = "formulas, whole": Found = At(S.Columns(1).Find("", , xlFormulas, xlWhole, xlByRows))
    Case 2: Doing = "formulas, part": Found = At(S.Columns(1).Find("", , xlFormulas, xlPart, xlByRows))
    Case 3: Doing = "values, whole": Found = At(S.Columns(1).Find("", , xlValues, xlWhole, xlByRows))
    Case 4: Doing = "values, part": Found = At(S.Columns(1).Find("", , xlValues, xlPart, xlByRows))
    Case 5: Doing = "column full to its last used row": Found = At(S.Columns(3).Find("", , xlFormulas, xlWhole))
    Case 6: Doing = "column with nothing in it": Found = At(S.Columns(12).Find("", , xlFormulas, xlWhole))
    Case 7: Doing = "a range that is full": Found = At(S.Range("C1:C4").Find("", , xlFormulas, xlWhole))
    Case 8: Doing = "one empty cell": Found = At(S.Range("C5").Find("", , xlFormulas, xlWhole))
    Case 9: Doing = "one empty cell outside the used range": Found = At(S.Range("M20").Find("", , xlFormulas, xlWhole))
    Case 10: Doing = "previous": Found = At(S.Columns(1).Find("", , xlFormulas, xlWhole, xlByRows, xlPrevious))
    Case 11: Doing = "previous in cells": Found = At(S.Cells.Find("", , xlFormulas, xlWhole, xlByRows, xlPrevious))
    Case 12: Doing = "cells, by rows": Found = At(S.Cells.Find("", , xlFormulas, xlWhole, xlByRows))
    Case 13: Doing = "cells, by columns": Found = At(S.Cells.Find("", , xlFormulas, xlWhole, xlByColumns))
    Case 14: Doing = "after the last cell of the column": Found = At(S.Columns(1).Find("", S.Cells(S.Rows.Count, 1), xlFormulas, xlWhole))
    Case 15: Doing = "spilled numbers": Found = At(S.Range("F1:F5").Find("", , xlFormulas, xlWhole)) & " " & At(S.Range("F1:F5").Find("", , xlValues, xlWhole))
    Case 16: Doing = "a number that isn't shown": Found = At(S.Range("G1:G2").Find("", S.Range("G2"), xlValues, xlWhole))
    Case 17: Doing = "an apostrophe only": Found = At(S.Range("H1:H2").Find("", S.Range("H2"), xlFormulas, xlWhole)) & " " & At(S.Range("H1:H2").Find("", S.Range("H2"), xlValues, xlWhole))
    Case 18: Doing = "found, then the next": Found = At(S.Range("A1:A6").Find("", , xlFormulas, xlWhole)): Found = Found & " " & At(S.Range("A1:A6").FindNext(S.Range("A4")))
    Case 19: Doing = "in notes": Found = At(S.Columns(1).Find("", , xlNotes, xlWhole))
    Case 20: Doing = "what: Empty": Found = At(S.Columns(1).Find(Empty, , xlFormulas, xlWhole))
    Case 21: Doing = "what: an empty cell": Found = At(S.Columns(1).Find(S.Range("Z1"), , xlFormulas, xlWhole))
    Case 22: Doing = "a hidden row": S.Rows(4).Hidden = True: Found = At(S.Columns(1).Find("", , xlFormulas, xlWhole)) & " " & At(S.Columns(1).Find("", , xlValues, xlWhole)): S.Rows(4).Hidden = False
    Case 23: Doing = "a merged cell": S.Range("A3:A4").Merge: Found = At(S.Columns(1).Find("", , xlFormulas, xlWhole)): S.Range("A3:A4").UnMerge
    Case 24: Doing = "Replace past data validation": S.Range("A1:A2").Validation.Add 3, 1, 1, "h,x": S.Range("A1:A2").Replace "x", "q", 1: Found = S.Range("A2").Value
    Case 25: Doing = "Replace nothing by a text, column A": S.Range("A1:A20").Replace "", "new", 1: Found = S.Range("A3").Formula & " " & S.Range("A4").Value & " " & S.Range("A9").Value & " " & S.Range("A10").Value
    Case 30: Doing = "frozen at B3": Found = Panes(W)
    Case 31: Doing = "frozen rows only": Found = Panes(W)
    Case 32: Doing = "frozen columns only": Found = Panes(W)
    Case 33: Doing = "Panes(1).Activate": W.Panes(1).Activate: Found = Panes(W) & " cell " & ActiveCell.Address(0, 0)
    Case 34: Doing = "Panes(2).Activate": W.Panes(2).Activate: Found = Panes(W) & " cell " & ActiveCell.Address(0, 0)
    Case 35: Doing = "A1 selected, ActivePane": S.Range("A1").Select: Found = Panes(W)
    Case 36: Doing = "H20 selected, ActivePane": S.Range("H20").Select: Found = Panes(W)
    Case 37: Doing = "Panes(1).ScrollRow = 5": W.Panes(1).ScrollRow = 5: Found = Panes(W)
    Case 38: Doing = "Panes(4).ScrollRow = 9": W.Panes(4).ScrollRow = 9: W.Panes(4).ScrollColumn = 4: Found = Panes(W)
    Case 39: Doing = "Panes(3).ScrollRow = 9": W.Panes(3).ScrollRow = 9: Found = Panes(W)
    Case 40: Doing = "Panes(1).SmallScroll 3": W.Panes(1).SmallScroll 3: Found = Panes(W)
    Case 41: Doing = "Panes(5)": Found = W.Panes(5).Index
    Case 42: Doing = "ScrollRow of the window": W.ScrollRow = 12: Found = W.ScrollRow & " " & Panes(W)
    Case 50: Doing = "the Assistant": Found = TypeName(Application.Assistant)
    Case 51: Doing = "Assistant.Visible": Found = Application.Assistant.Visible
    Case 52: Doing = "Assistant.Visible = True": Application.Assistant.Visible = True: Found = Application.Assistant.Visible
    Case 53: Doing = "Assistant.Move": Application.Assistant.Move 750, 10: Found = "moved"
    Case 54: Doing = "Calculation = True": Application.Calculation = True: Found = Application.Calculation
    Case Else: Doing = ""
    End Select
End Sub

Public Sub AskReal9()
    Dim S As Worksheet, I As Long, Told As String
    Application.DisplayAlerts = False
    Set S = ThisWorkbook.Worksheets.Add
    S.Name = "Asked"
    Open ThisWorkbook.Path & Application.PathSeparator & "real-macros-9.tsv" For Output As #9
    Print #9, "version" & vbTab & Application.Version & " " & Application.Build
    Print #9, "action" & vbTab & "error" & vbTab & "found"
    For I = 1 To 54
        ThisWorkbook.Activate
        S.Activate
        Fill S
        Told = "": Found = ""
        On Error Resume Next
        Act S, I
        If Err.Number <> 0 Then Told = Err.Number & " " & Err.Description: Err.Clear
        On Error GoTo 0
        If Doing <> "" Then Print #9, I & " " & Doing & vbTab & Told & vbTab & Found
    Next
    Application.Calculation = xlCalculationAutomatic
    Close #9
    Application.DisplayAlerts = True
End Sub
