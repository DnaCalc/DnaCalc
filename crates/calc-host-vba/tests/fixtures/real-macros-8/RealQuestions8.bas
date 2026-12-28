Attribute VB_Name = "RealQuestions8"
Option Explicit
' Booleans where numbers are wanted and the other way round, "=" alone in a cell, sorting parts of a table, Toolbars, icons chosen one by one.
' Run AskReal8 in a new macro-enabled workbook that is saved in a folder; the answers go to real-macros-8.tsv beside it.
' Nothing is printed, no window needs an answer. The workbook can be thrown away afterwards.
Private Doing As String
Private Found As String

Private Function Listed(ByVal R As Range) As String
    Dim C As Range
    For Each C In R.Cells: Listed = Listed & C.Text & ",": Next
End Function

Private Sub Table(ByVal S As Worksheet)
    Dim I As Long
    Do While S.ListObjects.Count > 0: S.ListObjects(1).Delete: Loop
    S.Cells.ClearOutline
    S.Cells.Clear
    S.Range("A1:C1").Value = Array("kind", "first", "second")
    For I = 2 To 7: S.Cells(I, 1).Value = "k" & I \ 4: S.Cells(I, 2).Value = 10 - I: S.Cells(I, 3).Value = I: Next
End Sub

Private Function Shown(ByVal R As Object) As String
    Dim I As Long
    On Error Resume Next
    Shown = "set " & R.IconSet.ID
    If Err.Number <> 0 Then Shown = "set: error " & Err.Number: Err.Clear
    Shown = Shown & ", reversed " & R.ReverseOrder & ", icons"
    For I = 1 To R.IconCriteria.Count: Shown = Shown & " " & R.IconCriteria(I).Icon: Next
End Function

Private Sub Act(ByVal S As Worksheet, ByVal I As Long)
    Dim B As Workbook, L As ListObject, R As Object
    If I > 40 Then Set R = S.Range("B2:B7").FormatConditions.AddIconSetCondition
    Select Case I
    Case 1: Doing = "Subtotal, SummaryBelowData True": S.Range("A2").Subtotal 1, xlSum, Array(2, 3), True, False, True: Found = Listed(S.Range("A1:C11"))
    Case 2: Doing = "Subtotal, SummaryBelowData False": S.Range("A2").Subtotal 1, xlSum, Array(2, 3), True, False, False: Found = Listed(S.Range("A1:C11"))
    Case 3: Doing = "Subtotal, Replace 1, PageBreaks 0": S.Range("A2").Subtotal 1, xlSum, Array(2, 3), 1, 0, 1: Found = Listed(S.Range("A1:C11"))
    Case 4: Doing = "value =": S.Range("E1").Value = "=": Found = "[" & S.Range("E1").Formula & "] " & TypeName(S.Range("E1").Value) & " prefix [" & S.Range("E1").PrefixCharacter & "]"
    Case 5: Doing = "formula =": S.Range("E1").Formula = "=": Found = "[" & S.Range("E1").Formula & "] " & TypeName(S.Range("E1").Value)
    Case 6: Doing = "value = and a space": S.Range("E1").Value = "= ": Found = "[" & S.Range("E1").Formula & "] " & TypeName(S.Range("E1").Value)
    Case 7: Doing = "value ==": S.Range("E1").Value = "==": Found = "[" & S.Range("E1").Formula & "] " & TypeName(S.Range("E1").Value)
    Case 8: Doing = "value +": S.Range("E1").Value = "+": Found = "[" & S.Range("E1").Formula & "] " & TypeName(S.Range("E1").Value)
    Case 9: Doing = "value -": S.Range("E1").Value = "-": Found = "[" & S.Range("E1").Formula & "] " & TypeName(S.Range("E1").Value)
    Case 10: Doing = "value @": S.Range("E1").Value = "@": Found = "[" & S.Range("E1").Formula & "] " & TypeName(S.Range("E1").Value)
    Case 11: Doing = "array with =": S.Range("E1:F1").Value = Array("=", 1): Found = "[" & S.Range("E1").Formula & "] " & S.Range("F1").Formula
    Case 12: Doing = "one column of a table sorted": S.ListObjects.Add 1, S.Range("A1:C7"), , 1: S.Range("B2:B7").Sort S.Range("B2"), 1, Header:=2: Found = Listed(S.Range("A1:C7"))
    Case 13: Doing = "some rows of a table sorted": S.ListObjects.Add 1, S.Range("A1:C7"), , 1: S.Range("A3:C5").Sort S.Range("B3"), 1, Header:=2: Found = Listed(S.Range("A1:C7"))
    Case 14: Doing = "a table with its header sorted": S.ListObjects.Add 1, S.Range("A1:C7"), , 1: S.Range("A1:C7").Sort S.Range("B1"), 1, Header:=1: Found = Listed(S.Range("A1:C7"))
    Case 15: Doing = "a table with its header, xlGuess": S.ListObjects.Add 1, S.Range("A1:C7"), , 1: S.Range("A1:C7").Sort S.Range("B1"), 1, Header:=0: Found = Listed(S.Range("A1:C7"))
    Case 16: Doing = "a table with its header, xlNo": S.ListObjects.Add 1, S.Range("A1:C7"), , 1: S.Range("A1:C7").Sort S.Range("B1"), 1, Header:=2: Found = Listed(S.Range("A1:C7"))
    Case 17: Doing = "rows of a table and rows below it": S.ListObjects.Add 1, S.Range("A1:C5"), , 1: S.Range("A2:C7").Sort S.Range("B2"), 1, Header:=2: Found = Listed(S.Range("A1:C7"))
    Case 18: Doing = "a cell of a table, Sort": S.ListObjects.Add 1, S.Range("A1:C7"), , 1: S.Range("B4").Sort S.Range("B1"), 1: Found = Listed(S.Range("A1:C7"))
    Case 19: Doing = "table and a column beside it": S.ListObjects.Add 1, S.Range("A1:C7"), , 1: S.Range("D2:D7").Value = 5: S.Range("A2:D7").Sort S.Range("B2"), 1, Header:=2: Found = Listed(S.Range("A1:D7"))
    Case 20: Doing = "Close 0": Set B = Workbooks.Add: B.Worksheets(1).Range("A1").Value = 1: B.Close 0: Found = Workbooks.Count
    Case 21: Doing = "Close xlDoNotSaveChanges, a saved book": Set B = Workbooks.Add: B.Saved = True: B.Close 2: Found = Workbooks.Count
    Case 22: Doing = "Protect 1 0": S.Protect "", 1, 1, 0: Found = S.ProtectContents & S.ProtectDrawingObjects & S.ProtectScenarios: S.Unprotect ""
    Case 23: Doing = "Protect text True": S.Protect "", "True", "False": Found = S.ProtectContents & S.ProtectDrawingObjects: S.Unprotect ""
    Case 24: Doing = "Select 0": S.Select 0: Found = ActiveWindow.SelectedSheets.Count
    Case 25: Doing = "PasteSpecial SkipBlanks 0 Transpose 1": S.Range("A1:C1").Copy: S.Range("H1").PasteSpecial xlPasteAll, xlNone, 0, 1: Found = Listed(S.Range("H1:H3"))
    Case 26: Doing = "Sort MatchCase 0": S.Range("A1:C7").Sort Key1:=S.Range("B1"), Order1:=True, Header:=True, MatchCase:=0: Found = Listed(S.Range("A1:C7"))
    Case 27: Doing = "Cells(True, 1)": Found = S.Cells(True, 1).Address
    Case 28: Doing = "Range(...)(True)": Found = S.Range("B2:C3")(True).Address
    Case 29: Doing = "Offset(True, True)": Found = S.Range("C3").Offset(True, True).Address
    Case 30: Doing = "Resize(True)": Found = S.Range("C3").Resize(True).Address
    Case 31: Doing = "HorizontalAlignment True": S.Range("A1").HorizontalAlignment = True: Found = S.Range("A1").HorizontalAlignment
    Case 32: Doing = "ColorIndex True": S.Range("A1").Interior.ColorIndex = True: Found = S.Range("A1").Interior.ColorIndex
    Case 33: Doing = "Underline True": S.Range("A1").Font.Underline = True: Found = S.Range("A1").Font.Underline
    Case 34: Doing = "Worksheets(True)": Found = ThisWorkbook.Worksheets(True).Name
    Case 35: Doing = "Toolbars.Count": Found = Application.Toolbars.Count
    Case 36: Doing = "Toolbars(1)": Found = Application.Toolbars(1).Name & " " & Application.Toolbars(1).Visible & " " & Application.Toolbars(1).BuiltIn
    Case 37: Doing = "a text box: OutlineFont True": With S.Shapes.AddTextbox(1, 200, 10, 90, 30).OLEFormat.Object: .Text = "note": .Font.OutlineFont = True: Found = .Font.OutlineFont: .Delete: End With
    Case 38: Doing = "a text box: Shadow True": With S.Shapes.AddTextbox(1, 200, 10, 90, 30).OLEFormat.Object: .Text = "note": .Font.Shadow = True: Found = .Font.Shadow: .Delete: End With
    Case 39: Doing = "a text box: ColorIndex 3": With S.Shapes.AddTextbox(1, 200, 10, 90, 30).OLEFormat.Object: .Text = "note": .Font.ColorIndex = 3: Found = .Font.ColorIndex & " " & .Font.Color: .Delete: End With
    Case 41: Doing = "icons at first: IconSet.ID, Reverse, icons": Found = Shown(R)
    Case 42: Doing = "icon 1 none": R.IconCriteria(1).Icon = -1: Found = Shown(R)
    Case 43: Doing = "icon 2 a gold star": R.IconCriteria(2).Icon = 42: Found = Shown(R)
    Case 44: Doing = "reversed, then icon 1 none": R.ReverseOrder = True: R.IconCriteria(1).Icon = -1: Found = Shown(R)
    Case 45: Doing = "icon 1 none, then reversed": R.IconCriteria(1).Icon = -1: R.ReverseOrder = True: Found = Shown(R)
    Case 46: Doing = "icon 1 none, reversed twice": R.IconCriteria(1).Icon = -1: R.ReverseOrder = True: R.ReverseOrder = False: Found = Shown(R)
    Case 47: Doing = "icon 1 set to what it is": R.IconCriteria(1).Icon = R.IconCriteria(1).Icon: Found = Shown(R)
    Case 48: Doing = "icon 1 none, then its first icon again": R.IconCriteria(1).Icon = -1: R.IconCriteria(1).Icon = 12: Found = Shown(R)
    Case 49: Doing = "icon 1 none, then another set": R.IconCriteria(1).Icon = -1: R.IconSet = ThisWorkbook.IconSets(7): Found = Shown(R)
    Case 50: Doing = "icon 53": R.IconCriteria(1).Icon = 53: Found = Shown(R)
    Case 51: Doing = "icon 0": R.IconCriteria(1).Icon = 0: Found = Shown(R)
    Case 52: Doing = "filter, no icon": R.IconCriteria(1).Icon = -1: S.Range("A1:C7").AutoFilter 2, , 14: Found = S.Range("A1:A7").SpecialCells(12).Address: S.AutoFilterMode = False
    Case 53: Doing = "icon 1 none, value hidden, column fitted": R.IconCriteria(1).Icon = -1: R.ShowIconOnly = True: S.Columns(2).AutoFit: Found = S.Columns(2).Width & " " & Shown(R)
    Case 54: Doing = "sheet copied, icon 1 none": R.IconCriteria(1).Icon = -1: S.Copy After:=S: Found = Shown(ActiveSheet.Range("B2").FormatConditions(1)): ActiveSheet.Delete
    End Select
End Sub

Public Sub AskReal8()
    Dim S As Worksheet, I As Long, Told As String
    Application.DisplayAlerts = False
    Set S = ThisWorkbook.Worksheets.Add
    S.Name = "Asked"
    Open ThisWorkbook.Path & Application.PathSeparator & "real-macros-8.tsv" For Output As #9
    Print #9, "version" & vbTab & Application.Version & " " & Application.Build
    Print #9, "action" & vbTab & "error" & vbTab & "found"
    For I = 1 To 54
        ThisWorkbook.Activate
        S.Activate
        Table S
        Told = "": Found = ""
        On Error Resume Next
        Act S, I
        If Err.Number <> 0 Then Told = Err.Number & " " & Err.Description: Err.Clear
        Application.CutCopyMode = False
        On Error GoTo 0
        Print #9, I & " " & Doing & vbTab & Told & vbTab & Found
    Next
    Close #9
    Application.DisplayAlerts = True
End Sub
