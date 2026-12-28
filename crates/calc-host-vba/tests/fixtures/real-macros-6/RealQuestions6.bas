Attribute VB_Name = "RealQuestions6"
Option Explicit
' Which actions of a macro make Excel calculate volatile formulas under automatic calculation.
' Run AskReal6 in a new macro-enabled workbook that is saved in a folder; the answers go to real-macros-6.tsv beside it.
' Nothing is printed, no window needs an answer. The workbook can be thrown away afterwards.
Private Ticks As Long
Private Plains As Long
Private Doing As String

Public Function Tick() As Long
    Application.Volatile
    Ticks = Ticks + 1
    Tick = Ticks
End Function

Public Function Plain(ByVal X As Variant) As Long
    Plains = Plains + 1
    Plain = Plains
End Function

Private Sub Act(ByVal S As Worksheet, ByVal T As Worksheet, ByVal I As Long)
    Dim N As Variant
    Select Case I
    Case 1: Doing = "nothing"
    Case 2: Doing = "enter a number": S.Range("H1").Value = 5
    Case 3: Doing = "enter the same number again": S.Range("H1").Value = 5
    Case 4: Doing = "clear an empty cell": S.Range("H9").ClearContents
    Case 5: Doing = "clear a used cell": S.Range("H1").ClearContents
    Case 6: Doing = "fill colour": S.Range("H1").Interior.ColorIndex = 6
    Case 7: Doing = "font bold": S.Range("H1").Font.Bold = True
    Case 8: Doing = "border": S.Range("H1").Borders(xlEdgeTop).LineStyle = xlContinuous
    Case 9: Doing = "alignment": S.Range("H1").HorizontalAlignment = xlCenter
    Case 10: Doing = "number format of an empty cell": S.Range("H1").NumberFormat = "0.00"
    Case 11: Doing = "number format of a used cell": S.Range("D1").NumberFormat = "0.00"
    Case 12: Doing = "number format of a volatile cell": S.Range("A1").NumberFormat = "0.0000"
    Case 13: Doing = "style": S.Range("H2").Style = "Normal"
    Case 14: Doing = "clear formats": S.Range("H1:H3").ClearFormats
    Case 15: Doing = "locked": S.Range("H1").Locked = False
    Case 16: Doing = "column width": S.Columns(9).ColumnWidth = 20
    Case 17: Doing = "column autofit": S.Columns(9).AutoFit
    Case 18: Doing = "row height": S.Rows(20).RowHeight = 30
    Case 19: Doing = "row autofit": S.Rows(20).AutoFit
    Case 20: Doing = "hide a column": S.Columns(9).Hidden = True
    Case 21: Doing = "show a column": S.Columns(9).Hidden = False
    Case 22: Doing = "hide a row": S.Rows(20).Hidden = True
    Case 23: Doing = "hide a hidden row": S.Rows(20).Hidden = True
    Case 24: Doing = "show a row": S.Rows(20).Hidden = False
    Case 25: Doing = "hide a row under SUBTOTAL": S.Rows(3).Hidden = True
    Case 26: Doing = "show a row under SUBTOTAL": S.Rows(3).Hidden = False
    Case 27: Doing = "hide a row on another sheet": T.Rows(20).Hidden = True
    Case 28: Doing = "hide a row by its height": S.Rows(20).RowHeight = 0
    Case 29: Doing = "show it by its height": S.Rows(20).RowHeight = 15
    Case 30: Doing = "hide a sheet": T.Visible = xlSheetHidden
    Case 31: Doing = "show a sheet": T.Visible = xlSheetVisible
    Case 32: Doing = "sheet very hidden": T.Visible = xlSheetVeryHidden
    Case 33: Doing = "show it": T.Visible = xlSheetVisible
    Case 34: Doing = "rename a sheet": T.Name = "Other name"
    Case 35: Doing = "move a sheet": T.Move Before:=S
    Case 36: Doing = "tab colour": T.Tab.ColorIndex = 3
    Case 37: Doing = "add a sheet": ThisWorkbook.Worksheets.Add(After:=T).Name = "Extra": S.Activate
    Case 38: Doing = "copy a sheet": T.Copy After:=T: ActiveSheet.Name = "Copied": S.Activate
    Case 39: Doing = "delete a sheet": ThisWorkbook.Worksheets("Extra").Delete
    Case 40: Doing = "activate a sheet": T.Activate
    Case 41: Doing = "activate back": S.Activate
    Case 42: Doing = "select": S.Range("C5").Select
    Case 43: Doing = "add a name for a cell": ThisWorkbook.Names.Add "Here", "=" & S.Name & "!$C$5"
    Case 44: Doing = "change that name": ThisWorkbook.Names("Here").RefersTo = "=" & S.Name & "!$C$6"
    Case 45: Doing = "hide that name": ThisWorkbook.Names("Here").Visible = False
    Case 46: Doing = "delete that name": ThisWorkbook.Names("Here").Delete
    Case 47: Doing = "add a comment": S.Range("H5").AddComment "text"
    Case 48: Doing = "delete a comment": S.Range("H5").Comment.Delete
    Case 49: Doing = "add a shape": S.Shapes.AddShape(1, 300, 300, 40, 20).Name = "Box"
    Case 50: Doing = "move a shape": S.Shapes("Box").Left = 320
    Case 51: Doing = "text of a shape": S.Shapes("Box").TextFrame.Characters.Text = "text"
    Case 52: Doing = "delete a shape": S.Shapes("Box").Delete
    Case 53: Doing = "add a chart": S.ChartObjects.Add(300, 300, 100, 80).Name = "Graph"
    Case 54: Doing = "source of a chart": S.ChartObjects("Graph").Chart.SetSourceData S.Range("D1:D6")
    Case 55: Doing = "delete a chart": S.ChartObjects("Graph").Delete
    Case 56: Doing = "add a hyperlink": S.Hyperlinks.Add S.Range("H6"), "", S.Name & "!A1", , "there"
    Case 57: Doing = "delete a hyperlink": S.Range("H6").Hyperlinks.Delete
    Case 58: Doing = "add a validation": S.Range("H7").Validation.Add xlValidateList, , , "a,b"
    Case 59: Doing = "delete a validation": S.Range("H7").Validation.Delete
    Case 60: Doing = "add a conditional format": S.Range("H7").FormatConditions.Add xlExpression, , "=TRUE"
    Case 61: Doing = "delete a conditional format": S.Range("H7").FormatConditions.Delete
    Case 62: Doing = "merge": S.Range("H7:I7").Merge
    Case 63: Doing = "unmerge": S.Range("H7:I7").UnMerge
    Case 64: Doing = "insert a row below everything": S.Rows(40).Insert
    Case 65: Doing = "delete a row below everything": S.Rows(40).Delete
    Case 66: Doing = "insert a column right of everything": S.Columns(30).Insert
    Case 67: Doing = "insert a cell": S.Range("H30").Insert xlShiftDown
    Case 68: Doing = "copy a cell": S.Range("D1").Copy S.Range("H10")
    Case 69: Doing = "paste formats": S.Range("D1").Copy: S.Range("H11").PasteSpecial xlPasteFormats: Application.CutCopyMode = False
    Case 70: Doing = "cut a cell": S.Range("H10").Cut S.Range("H12")
    Case 71: Doing = "sort": S.Range("D1:D6").Sort S.Range("D1"), xlDescending, Header:=xlNo
    Case 72: Doing = "filter on": S.Range("D1:D6").AutoFilter
    Case 73: Doing = "filter a value": S.Range("D1:D6").AutoFilter 1, ">2"
    Case 74: Doing = "show all": S.ShowAllData
    Case 75: Doing = "filter off": S.AutoFilterMode = False
    Case 76: Doing = "group rows": S.Rows("20:22").Group
    Case 77: Doing = "close the group": S.Outline.ShowLevels 1
    Case 78: Doing = "open the group": S.Outline.ShowLevels 2
    Case 79: Doing = "ungroup": S.Rows("20:22").Ungroup
    Case 80: Doing = "protect": S.Protect
    Case 81: Doing = "unprotect": S.Unprotect
    Case 82: Doing = "page setup": S.PageSetup.Orientation = xlLandscape
    Case 83: Doing = "print area": S.PageSetup.PrintArea = "$A$1:$D$6"
    Case 84: Doing = "page break": S.HPageBreaks.Add S.Range("A10")
    Case 85: Doing = "gridlines off": ActiveWindow.DisplayGridlines = False
    Case 86: Doing = "freeze": S.Range("B2").Select: ActiveWindow.FreezePanes = True
    Case 87: Doing = "zoom": ActiveWindow.Zoom = 90
    Case 88: Doing = "scroll": ActiveWindow.ScrollRow = 5
    Case 89: Doing = "screen updating off": Application.ScreenUpdating = False
    Case 90: Doing = "screen updating on": Application.ScreenUpdating = True
    Case 91: Doing = "a list object": S.ListObjects.Add(xlSrcRange, S.Range("K1:K3"), , xlYes).Name = "List"
    Case 92: Doing = "style of the list": S.ListObjects("List").TableStyle = "TableStyleLight1"
    Case 93: Doing = "list back to cells": S.ListObjects("List").Unlist
    Case 94: Doing = "text to columns": S.Range("M1").Value = "a b": S.Range("M1").TextToColumns DataType:=xlDelimited, Space:=True
    Case 95: Doing = "replace without a find": S.Range("D1:D6").Replace "zz", "y", xlPart
    Case 96: Doing = "document property": ThisWorkbook.BuiltinDocumentProperties("Title").Value = "t"
    Case 97: Doing = "Saved = True": ThisWorkbook.Saved = True
    Case 98: Doing = "manual": Application.Calculation = xlCalculationManual
    Case 99: Doing = "fill colour while manual": S.Range("H1").Interior.ColorIndex = 7
    Case 100: Doing = "back to automatic": Application.Calculation = xlCalculationAutomatic
    Case 101: Doing = "manual and back, nothing between": Application.Calculation = xlCalculationManual: Application.Calculation = xlCalculationAutomatic
    Case 102: Doing = "Range.Calculate of an empty cell": S.Range("H20").Calculate
    Case 103: Doing = "Worksheet.Calculate of the other sheet": T.Calculate
    Case 104: Doing = "Application.Calculate": Application.Calculate
    Case 105: Doing = "save": ThisWorkbook.Save
    Case 106: Doing = "events off and on": Application.EnableEvents = False: Application.EnableEvents = True
    Case 107: Doing = "a number while events are off": Application.EnableEvents = False: S.Range("H1").Value = 7: Application.EnableEvents = True
    Case 108: Doing = "enter text": S.Range("H1").Value = "text"
    Case 109: Doing = "enter a formula": S.Range("H1").Formula = "=1+1"
    Case 110: Doing = "three cells at once": S.Range("H1:H3").Value = 1
    Case 111: Doing = "three cells one by one": For Each N In Array(1, 2, 3): S.Cells(N, 8).Value = N: Next
    Case 112: Doing = "evaluate": N = Application.Evaluate("1+1")
    Case 113: Doing = "read a volatile cell": N = S.Range("A1").Value
    End Select
End Sub

Public Sub AskReal6()
    Dim S As Worksheet, T As Worksheet, I As Long, Told As String
    Dim Mine As Double, Other As Double, Was As Long, Kept As Long
    Application.DisplayAlerts = False
    Application.Calculation = xlCalculationAutomatic
    Set S = ThisWorkbook.Worksheets.Add
    S.Name = "Asked"
    Set T = ThisWorkbook.Worksheets.Add(After:=S)
    T.Name = "Second"
    S.Activate
    For I = 1 To 6: S.Cells(I, 4).Value = I: Next
    S.Range("K1").Value = "Head": S.Range("K2").Value = 1: S.Range("K3").Value = 2
    S.Range("A1").Formula = "=RAND()"
    S.Range("A2").Formula = "=Tick()"
    S.Range("A3").Formula = "=SUBTOTAL(109,D1:D6)"
    S.Range("A4").Formula = "=Plain(D2)"
    S.Range("A5").Formula = "=Plain(A1)"
    T.Range("A1").Formula = "=RAND()"
    Open ThisWorkbook.Path & Application.PathSeparator & "real-macros-6.tsv" For Output As #9
    Print #9, "version" & vbTab & Application.Version & " " & Application.Build
    Print #9, "action" & vbTab & "RAND drawn again" & vbTab & "on the other sheet" & vbTab & "calls of a volatile function" & vbTab & "calls of a plain function" & vbTab & "SUBTOTAL" & vbTab & "error"
    For I = 1 To 113
        Mine = S.Range("A1").Value: Other = T.Range("A1").Value: Was = Ticks: Kept = Plains
        Told = ""
        On Error Resume Next
        Act S, T, I
        If Err.Number <> 0 Then Told = Err.Number & " " & Err.Description: Err.Clear
        On Error GoTo 0
        Print #9, I & " " & Doing & vbTab & (S.Range("A1").Value <> Mine) & vbTab & (T.Range("A1").Value <> Other) & vbTab & (Ticks - Was) & vbTab & (Plains - Kept) & vbTab & S.Range("A3").Text & vbTab & Told
    Next
    Close #9
    Application.DisplayAlerts = True
End Sub
