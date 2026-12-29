Attribute VB_Name = "RealQuestions11"
Option Explicit
' When copied or cut cells stop being marked, and what Insert does while cells are marked.
' Run AskReal11 in a new macro-enabled workbook that is saved in a folder; the answers go to real-macros-11.tsv beside it.
' Nothing is printed, no window needs an answer. The workbook can be thrown away afterwards.
Private s As Worksheet
Private other As Worksheet
Private doing As String

Private Sub Say(ByVal label As String, ByVal answer As String)
    Print #9, label & vbTab & Replace(Replace(answer, vbCr, " "), vbLf, " ")
End Sub

Private Function Caught() As String
    If Err.Number = 0 Then Caught = "done" Else Caught = "error " & Err.Number & " " & Err.Description
    Err.Clear
End Function

Private Sub Fresh()
    Application.CutCopyMode = False
    If s.AutoFilterMode Then s.AutoFilterMode = False
    Do While s.Shapes.Count > 0: s.Shapes(1).Delete: Loop
    Do While s.ListObjects.Count > 0: s.ListObjects(1).Delete: Loop
    s.Cells.ClearOutline: s.Cells.EntireRow.Hidden = False: s.Cells.EntireColumn.Hidden = False
    s.Cells.Clear: s.Cells.Validation.Delete: s.Cells.FormatConditions.Delete
    s.Range("A1:B2").Value = Application.Evaluate("{1,2;3,4}")
    s.Range("D1:E4").Value = Application.Evaluate("{""k"",""v"";3,""x"";1,""y"";2,""z""}")
    s.Range("G1").Formula = "=A1+1": s.Range("H1").Value = "a b"
    s.Activate: s.Range("J20").Select
End Sub

' One thing that a macro does while A1:B2 is marked.
Private Function Act(ByVal i As Long) As Boolean
    Dim v As Variant
    Act = True
    Select Case i
    Case 1: doing = "nothing"
    Case 2: doing = "Value of another cell": s.Range("D10").Value = 5
    Case 3: doing = "Value, the same again": s.Range("D2").Value = 3
    Case 4: doing = "Value of a marked cell": s.Range("A1").Value = 9
    Case 5: doing = "Value on another sheet": other.Range("D10").Value = 5
    Case 6: doing = "Formula": s.Range("D10").Formula = "=A1"
    Case 7: doing = "ClearContents of used cells": s.Range("D2").ClearContents
    Case 8: doing = "ClearContents of empty cells": s.Range("Z99").ClearContents
    Case 9: doing = "ClearFormats": s.Range("D2").ClearFormats
    Case 10: doing = "Interior.Color": s.Range("D2").Interior.Color = 255
    Case 11: doing = "Font.Bold": s.Range("D2").Font.Bold = True
    Case 12: doing = "NumberFormat": s.Range("D2").NumberFormat = "0.00"
    Case 13: doing = "Borders": s.Range("D2").Borders.LineStyle = xlContinuous
    Case 14: doing = "ColumnWidth": s.Columns(4).ColumnWidth = 20
    Case 15: doing = "RowHeight": s.Rows(9).RowHeight = 30
    Case 16: doing = "AutoFit": s.Columns("A:H").AutoFit
    Case 17: doing = "Hide a row": s.Rows(9).Hidden = True
    Case 18: doing = "Hide a column": s.Columns(12).Hidden = True
    Case 19: doing = "Delete rows": s.Rows("30:31").Delete
    Case 20: doing = "Delete cells": s.Range("D30").Delete xlUp
    Case 21: doing = "Merge": s.Range("D30:E30").Merge
    Case 22: doing = "Sort": s.Range("D1:E4").Sort s.Range("D1"), xlAscending, Header:=xlYes
    Case 23: doing = "AutoFilter": s.Range("D1:E4").AutoFilter 1, "3"
    Case 24: doing = "AutoFilter off": s.AutoFilterMode = False
    Case 25: doing = "Replace, found": s.Range("H1").Replace "a", "c", xlPart
    Case 26: doing = "Replace, not found": s.Range("H1").Replace "q", "c", xlPart
    Case 27: doing = "Find": v = s.Range("H1").Find("a", , xlValues, xlPart) Is Nothing
    Case 28: doing = "FillDown": s.Range("D1:D9").FillDown
    Case 29: doing = "AutoFill": s.Range("A1:A2").AutoFill s.Range("A1:A5")
    Case 30: doing = "TextToColumns": s.Range("H1").TextToColumns s.Range("H1"), xlDelimited, Space:=True
    Case 31: doing = "RemoveDuplicates": s.Range("D1:E4").RemoveDuplicates 1, xlYes
    Case 32: doing = "AddComment": s.Range("D5").AddComment "note"
    Case 33: doing = "Validation.Add": s.Range("D5").Validation.Add xlValidateWholeNumber, xlValidAlertStop, xlGreater, "1"
    Case 34: doing = "FormatConditions.Add": s.Range("D5").FormatConditions.Add xlCellValue, xlGreater, "=1"
    Case 35: doing = "Hyperlinks.Add": s.Hyperlinks.Add s.Range("D5"), "", "Asked!A1", , "go"
    Case 36: doing = "Shapes.AddShape": s.Shapes.AddShape 1, 200, 200, 30, 30
    Case 37: doing = "Shape text": s.Shapes(1).TextFrame.Characters.Text = "t"
    Case 38: doing = "Names.Add": ThisWorkbook.Names.Add "Named", "=Asked!$A$1"
    Case 39: doing = "Calculate": Application.Calculate
    Case 40: doing = "Calculation manual": Application.Calculation = xlCalculationManual
    Case 41: doing = "Calculation automatic": Application.Calculation = xlCalculationAutomatic
    Case 42: doing = "Select cells": s.Range("L5").Select
    Case 43: doing = "Select another sheet": other.Select
    Case 44: doing = "Goto": Application.Goto s.Range("L6"), True
    Case 45: doing = "ScrollRow": ActiveWindow.ScrollRow = 3: ActiveWindow.ScrollRow = 1
    Case 46: doing = "Zoom": ActiveWindow.Zoom = 90: ActiveWindow.Zoom = 100
    Case 47: doing = "FreezePanes": ActiveWindow.FreezePanes = True: ActiveWindow.FreezePanes = False
    Case 48: doing = "DisplayGridlines": ActiveWindow.DisplayGridlines = False: ActiveWindow.DisplayGridlines = True
    Case 49: doing = "ScreenUpdating": Application.ScreenUpdating = False: Application.ScreenUpdating = True
    Case 50: doing = "StatusBar": Application.StatusBar = "x": Application.StatusBar = False
    Case 51: doing = "Protect and Unprotect": s.Protect: s.Unprotect
    Case 52: doing = "Tab.Color": s.Tab.Color = 255
    Case 53: doing = "rename a sheet": other.Name = "Second": other.Name = "Other"
    Case 54: doing = "move a sheet": other.Move s: other.Move , s
    Case 55: doing = "Sheets.Add and Delete": Worksheets.Add.Delete
    Case 56: doing = "hide a sheet": other.Visible = xlSheetHidden: other.Visible = xlSheetVisible
    Case 57: doing = "Copy with a Destination": s.Range("D1").Copy s.Range("D20")
    Case 58: doing = "Paste": s.Paste s.Range("D20")
    Case 59: doing = "PasteSpecial": s.Range("D20").PasteSpecial xlPasteValues
    Case 60: doing = "PasteSpecial, then Value": s.Range("D20").PasteSpecial xlPasteValues: s.Range("D30").Value = 1
    Case 61: doing = "PageSetup": s.PageSetup.LeftHeader = "x"
    Case 62: doing = "Group rows": s.Rows("30:31").Group: s.Rows("30:31").Ungroup
    Case 63: doing = "ListObjects.Add": s.ListObjects.Add xlSrcRange, s.Range("D1:E4"), , xlYes
    Case 64: doing = "SaveCopyAs": ThisWorkbook.SaveCopyAs ThisWorkbook.Path & Application.PathSeparator & "real-macros-11-copy.xlsm"
    Case 65: doing = "Save": ThisWorkbook.Save
    Case 66: doing = "Workbooks.Add and Close": Workbooks.Add.Close False
    Case 67: doing = "Characters.Font": s.Range("H1").Characters(1, 1).Font.Bold = True
    Case 68: doing = "Locked": s.Range("D2").Locked = False
    Case 69: doing = "Style": s.Range("D2").Style = "Good"
    Case 70: doing = "WrapText": s.Range("D2").WrapText = True
    Case 71: doing = "Shape moved": s.Shapes.AddShape(1, 200, 200, 30, 30).Name = "Box": s.Range("A1:B2").Copy: s.Shapes("Box").Left = 220
    Case 72: doing = "Intersect and Evaluate": v = Application.Evaluate("SUM(A1:A2)")
    Case 73: doing = "GoalSeek": v = s.Range("G1").GoalSeek(5, s.Range("A1"))
    Case 74: doing = "SpecialCells Select": s.Cells.SpecialCells(xlCellTypeConstants).Select
    Case 75: doing = "DoEvents": DoEvents
    Case 76: doing = "FormulaArray": s.Range("D10:D11").FormulaArray = "=A1:A2"
    Case 77: doing = "Subtotal": s.Range("D1:E4").Subtotal 1, xlCount, Array(2)
    Case 78: doing = "AdvancedFilter": s.Range("D1:E4").AdvancedFilter xlFilterCopy, , s.Range("L1")
    Case Else: Act = False
    End Select
End Function

Private Sub Ends(ByVal cut As Boolean)
    Dim i As Long, told As String, more As Boolean
    On Error Resume Next
    For i = 1 To 200
        Fresh
        If i = 37 Then s.Shapes.AddShape 1, 200, 200, 30, 30
        If i = 24 Then s.Range("D1:E4").AutoFilter 1, "3"
        If cut Then s.Range("A1:B2").Cut Else s.Range("A1:B2").Copy
        Err.Clear
        more = Act(i)
        If Not more And Err.Number = 0 Then Exit For
        told = Caught()
        told = told & " mode " & Application.CutCopyMode
        s.Activate
        s.Range("P20").PasteSpecial xlPasteAll
        told = told & " paste " & Left$(Caught(), 10) & " " & s.Range("P20").Value & s.Range("Q21").Value
        Say IIf(cut, "cut ", "copy ") & i & " " & doing, told
    Next i
End Sub

Private Function Seen() As String
    Dim c As Range
    For Each c In s.UsedRange
        If Not IsEmpty(c.Value) Then
            Seen = Seen & " " & c.Address(False, False) & "=" & c.Value
            If Len(Seen) > 700 Then Exit Function
        End If
    Next c
End Function

' Insert at TO while FROM is marked.
Private Sub Inserts()
    Dim v As Variant, part() As String, cut As Variant
    On Error Resume Next
    For Each cut In Array(False, True)
        For Each v In Array("A1:B2>5:5", "A1:B2>5:6", "A1:B2>5:7", "A1:B2>5:8", "A1:B2>C:C", "A1:B2>C:D", "A1:B2>C:E", "A1:B2>D5", "A1:B2>D5:E6", _
                "A1:B2>D5:D8", "A1:B2>D5:F5", "A1:C1>5:5", "A1:C1>5:7", "A1:C2>D:D", "1:1>5:5", "1:1>5:7", "1:2>5:5", "1:2>5:7", "1:2>5:8", "1:1>A5", "1:1>B5", _
                "1:1>C:C", "A:A>D:D", "A:A>D:F", "A:B>D:D", "A:B>D:F", "A:A>D1", "A:A>D5", "A:A>5:5", "A:A>5:7", "A:C>5:7", "A:K>11:20", "A1>5:5", "A1>C:C", "A1:A3>5:5", "A1:A3>5:8")
            Fresh
            s.Range("A6").Value = "a6": s.Range("D7").Value = "d7": s.Range("F5").Value = "f5"
            part = Split(v, ">")
            If cut Then s.Range(part(0)).Cut Else s.Range(part(0)).Copy
            Err.Clear
            s.Range(part(1)).Insert
            Say IIf(cut, "cut ", "copy ") & v, Caught() & " mode " & Application.CutCopyMode & Seen()
        Next v
    Next cut
    For Each v In Array("down>A1:B2>D5:D6", "right>A1:B2>D5:D6", "right>A1:B2>5:6", "down>A1:B2>C:D", "right>1:1>5:5", "down>A:A>D:D")
        Fresh
        s.Range("D7").Value = "d7": s.Range("F5").Value = "f5"
        part = Split(v, ">")
        s.Range(part(1)).Copy: Err.Clear
        s.Range(part(2)).Insert IIf(part(0) = "down", xlShiftDown, xlShiftToRight)
        Say "shift " & v, Caught() & " mode " & Application.CutCopyMode & Seen()
    Next v
    Call Fresh: s.Range("A1:B2").Copy: s.Range("D10").Value = 5: Err.Clear: s.Rows(5).Insert
    Say "Insert after a Value", Caught() & " mode " & Application.CutCopyMode & Seen()
    Call Fresh: s.Range("A1:B2").Copy: s.Rows(30).Delete: Err.Clear: s.Rows(5).Insert
    Say "Insert after a Delete", Caught() & " mode " & Application.CutCopyMode & Seen()
    Call Fresh: s.Range("A1:B2").Copy: s.Rows(5).Insert: Err.Clear: s.Rows(5).Insert
    Say "Insert twice", Caught() & " mode " & Application.CutCopyMode & Seen()
    Call Fresh: other.Range("A1:B1").Value = Array(7, 8): other.Range("A1:B1").Copy: Err.Clear: s.Rows(5).Insert
    Say "Insert from another sheet", Caught() & " mode " & Application.CutCopyMode & Seen()
End Sub

' What a paste takes: the cells as they were at Copy, or as they are.
Private Sub Later()
    On Error Resume Next
    Call Fresh: s.Range("A1:B2").Copy: s.Range("A1").Interior.Color = 255: Err.Clear
    s.Range("P20").PasteSpecial xlPasteAll
    Say "coloured after Copy", Caught() & " " & s.Range("P20").Interior.Color
    Call Fresh: s.Range("G1").Copy: s.Columns(7).ColumnWidth = 30: Err.Clear
    s.Range("P20").PasteSpecial xlPasteColumnWidths
    Say "wider after Copy", Caught() & " " & s.Columns(16).ColumnWidth
    Call Fresh: s.Range("A1:J1").Copy: Err.Clear: s.Columns("A:J").PasteSpecial xlPasteFormats
    Say "one row on whole columns, formats", Caught()
    Call Fresh: s.Range("A1:J1").Copy: Err.Clear: s.Columns("P:Y").PasteSpecial xlPasteValues
    Say "one row on whole columns, values", Caught() & " " & s.UsedRange.Address(False, False)
    s.Columns("P:Y").Clear
End Sub

Public Sub AskReal11()
    Application.DisplayAlerts = False
    Set other = ThisWorkbook.Worksheets.Add: other.Name = "Other"
    Set s = ThisWorkbook.Worksheets.Add: s.Name = "Asked"
    Open ThisWorkbook.Path & Application.PathSeparator & "real-macros-11.tsv" For Output As #9
    Print #9, "version" & vbTab & Application.Version & " " & Application.Build & " " & Application.International(xlCountrySetting)
    Ends False
    Ends True
    Inserts
    Later
    Application.CutCopyMode = False
    Close #9
    Application.DisplayAlerts = True
End Sub
