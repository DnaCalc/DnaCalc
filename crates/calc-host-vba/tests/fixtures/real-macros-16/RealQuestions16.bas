Attribute VB_Name = "RealQuestions16"
Option Explicit
' What a macro may still change on a protected sheet: links, notes, rules, names, looks, rows, objects, tables and settings of
' the sheet, in a locked and in an unlocked cell, and with UserInterfaceOnly; ShowDetail of an outline and notes among objects (dc-3zb90).
' Run AskReal16 in a new macro-enabled workbook that is saved in a folder; the answers go to real-macros-16.tsv beside it.
' Nothing is printed, no window needs an answer, no ActiveX. The workbook can be thrown away afterwards.
Private s As Worksheet
Private c As Range
Private Doing As String
Private Found As String

Private Sub Ready(ByVal unlocked As Boolean)
    Dim one As Range
    Set s = ThisWorkbook.Worksheets.Add(After:=ThisWorkbook.Worksheets(1))
    s.Range("A1:B1").Value = "h": s.Range("A2:B4").Value = 5: s.Range("A3").Value = 2
    s.Range("D1:F6").Value = 7
    Set c = s.Range(IIf(unlocked, "E4", "E2"))
    For Each one In s.Range("E2,E4").Cells
        s.Hyperlinks.Add one, "http://example.com/a", "", "tip", "link"
        one.AddComment "note"
        one.FormatConditions.Add xlExpression, , "=1=1"
        one.FormatConditions(1).Interior.ColorIndex = 6
    Next one
    s.Range("E4:F4").Locked = False: s.Range("D8:E9").Locked = Not unlocked
    s.Shapes.AddShape(1, 300, 10, 40, 20).Name = "Fixed"
    s.Shapes.AddShape(1, 300, 50, 40, 20).Name = "Free": s.Shapes("Free").Locked = False
    s.ChartObjects.Add(300, 100, 100, 80).Chart.ChartType = xlColumnClustered
    s.ListObjects.Add xlSrcRange, s.Range("H1:I3"), , xlNo
    s.Rows("11:12").Group
    s.HPageBreaks.Add s.Range("A20")
    s.Activate: c.Select
End Sub

Private Function Act(ByVal I As Long) As Boolean
    Dim o As Object, square As Shape
    Act = True
    Set square = s.Shapes(IIf(c.Locked, "Fixed", "Free"))
    Select Case I
    Case 1: Doing = "Hyperlink.SubAddress": c.Hyperlinks(1).SubAddress = "'x'!A1": Found = c.Hyperlinks(1).SubAddress
    Case 2: Doing = "Hyperlink.Address": c.Hyperlinks(1).Address = "http://example.com/b": Found = c.Hyperlinks(1).Address
    Case 3: Doing = "Hyperlink.ScreenTip": c.Hyperlinks(1).ScreenTip = "other": Found = c.Hyperlinks(1).ScreenTip
    Case 4: Doing = "Hyperlink.TextToDisplay": c.Hyperlinks(1).TextToDisplay = "other": Found = c.Value
    Case 5: Doing = "Hyperlink.Delete": c.Hyperlinks(1).Delete: Found = c.Hyperlinks.Count & " " & c.Font.Underline
    Case 6: Doing = "Hyperlinks.Delete": c.Hyperlinks.Delete: Found = c.Hyperlinks.Count
    Case 7: Doing = "ClearHyperlinks": c.ClearHyperlinks: Found = c.Hyperlinks.Count
    Case 8: Doing = "Hyperlinks.Add": s.Hyperlinks.Add c.Offset(0, 1), "http://example.com/c": Found = s.Hyperlinks.Count & c.Offset(0, 1).Value
    Case 9: Doing = "Comment.Text": c.Comment.Text "other": Found = c.Comment.Text
    Case 10: Doing = "Comment.Visible": c.Comment.Visible = True: Found = c.Comment.Visible
    Case 11: Doing = "Comment.Delete": c.Comment.Delete: Found = s.Comments.Count
    Case 12: Doing = "ClearComments": c.ClearComments: Found = s.Comments.Count
    Case 13: Doing = "AddComment": c.Offset(0, 1).AddComment "new": Found = s.Comments.Count
    Case 14: Doing = "NoteText": c.NoteText "new": Found = c.Comment.Text
    Case 15: Doing = "FormatConditions.Delete": c.FormatConditions.Delete: Found = c.FormatConditions.Count
    Case 16: Doing = "FormatCondition.Delete": c.FormatConditions(1).Delete: Found = c.FormatConditions.Count
    Case 17: Doing = "FormatConditions.Add": c.FormatConditions.Add xlExpression, , "=2=2": Found = c.FormatConditions.Count
    Case 18: Doing = "FormatCondition.Modify": c.FormatConditions(1).Modify xlExpression, , "=3=3": Found = c.FormatConditions(1).Formula1
    Case 19: Doing = "FormatCondition.Interior": c.FormatConditions(1).Interior.ColorIndex = 4: Found = c.FormatConditions(1).Interior.ColorIndex
    Case 20: Doing = "FormatCondition.StopIfTrue": c.FormatConditions(1).StopIfTrue = False: Found = c.FormatConditions(1).StopIfTrue
    Case 21: Doing = "Range.Name": c.Name = "given": Found = c.Name.Name
    Case 22: Doing = "Names.Add": s.Names.Add "own", c: Found = s.Names.Count
    Case 23: Doing = "Locked as it is": c.Locked = c.Locked: Found = c.Locked
    Case 24: Doing = "Interior.Color": c.Interior.Color = 255: Found = c.Interior.Color
    Case 25: Doing = "NumberFormat": c.NumberFormat = "0.0": Found = c.NumberFormat
    Case 26: Doing = "Style": c.Style = "Normal": Found = c.Style.Name
    Case 27: Doing = "RowHeight": c.RowHeight = 30: Found = c.RowHeight
    Case 28: Doing = "ColumnWidth": c.ColumnWidth = 20: Found = c.ColumnWidth
    Case 29: Doing = "Columns.AutoFit": c.EntireColumn.AutoFit: Found = "fitted"
    Case 30: Doing = "Hidden": c.EntireRow.Hidden = True: Found = c.EntireRow.Hidden
    Case 31: Doing = "Hidden as it is": c.EntireRow.Hidden = False: Found = c.EntireRow.Hidden
    Case 32: Doing = "ShowDetail": s.Rows(13).ShowDetail = False: Found = s.Rows(11).Hidden
    Case 33: Doing = "Outline.ShowLevels": s.Outline.ShowLevels 1: Found = s.Rows(11).Hidden
    Case 34: Doing = "Group": s.Rows(15).Group: Found = s.Rows(15).OutlineLevel
    Case 35: Doing = "Merge": s.Range("D8:E9").Merge: Found = s.Range("D8").MergeCells
    Case 36: Doing = "UnMerge of nothing": s.Range("D8:E9").UnMerge: Found = s.Range("D8").MergeCells
    Case 37: Doing = "HPageBreaks.Add": s.HPageBreaks.Add s.Range("A30"): Found = s.HPageBreaks.Count
    Case 38: Doing = "HPageBreak.Delete": s.HPageBreaks(1).Delete: Found = s.HPageBreaks.Count
    Case 39: Doing = "ResetAllPageBreaks": s.ResetAllPageBreaks: Found = s.HPageBreaks.Count
    Case 40: Doing = "PageSetup.PrintArea": s.PageSetup.PrintArea = "$A$1:$B$2": Found = s.PageSetup.PrintArea
    Case 41: Doing = "PageSetup.PrintTitleRows": s.PageSetup.PrintTitleRows = "$1:$1": Found = s.PageSetup.PrintTitleRows
    Case 42: Doing = "PageSetup.Orientation": s.PageSetup.Orientation = xlLandscape: Found = s.PageSetup.Orientation
    Case 43: Doing = "Tab.ColorIndex": s.Tab.ColorIndex = 3: Found = s.Tab.ColorIndex
    Case 44: Doing = "Worksheet.Name": s.Name = "Renamed": Found = s.Name
    Case 45: Doing = "StandardWidth": s.StandardWidth = 12: Found = s.StandardWidth
    Case 46: Doing = "FreezePanes": ActiveWindow.FreezePanes = True: Found = ActiveWindow.FreezePanes
    Case 47: Doing = "DisplayGridlines": ActiveWindow.DisplayGridlines = False: Found = ActiveWindow.DisplayGridlines
    Case 48: Doing = "ClearContents of an empty cell": s.Range("D8").ClearContents: Found = s.Range("D8").Value
    Case 49: Doing = "Replace without a hit": Found = c.Replace("zzz", "y")
    Case 50: Doing = "Replace": Found = c.Replace("link", "y") & c.Value
    Case 51: Doing = "RemoveDuplicates": s.Range("A1:B4").RemoveDuplicates 1, xlYes: Found = s.Range("A4").Value
    Case 52: Doing = "AutoFilter": s.Range("A1:B4").AutoFilter 1, ">2": Found = s.AutoFilterMode
    Case 53: Doing = "AdvancedFilter": s.Range("A1:B4").AdvancedFilter xlFilterInPlace: Found = s.FilterMode
    Case 54: Doing = "Subtotal": s.Range("A1:B4").Subtotal 1, xlSum, Array(2): Found = s.Range("A9").Value
    Case 55: Doing = "TextToColumns": c.TextToColumns c, xlDelimited: Found = c.Value
    Case 56: Doing = "ListObjects.Add": s.ListObjects.Add xlSrcRange, s.Range("K1:L3"), , xlNo: Found = s.ListObjects.Count
    Case 57: Doing = "ListRows.Add": s.ListObjects(1).ListRows.Add: Found = s.ListObjects(1).ListRows.Count
    Case 58: Doing = "ListObject.TableStyle": s.ListObjects(1).TableStyle = "TableStyleLight1": Found = s.ListObjects(1).TableStyle.Name
    Case 59: Doing = "ListObject.ShowTotals": s.ListObjects(1).ShowTotals = True: Found = s.ListObjects(1).ShowTotals
    Case 60: Doing = "ListObject.Name": s.ListObjects(1).Name = "Other" & s.Index & I: Found = Left$(s.ListObjects(1).Name, 5)
    Case 61: Doing = "ListObject.Unlist": s.ListObjects(1).Unlist: Found = s.ListObjects.Count
    Case 62: Doing = "Shapes.AddShape": s.Shapes.AddShape 1, 5, 5, 20, 20: Found = "added"
    Case 63: Doing = "Shape.Left": square.Left = 320: Found = square.Left
    Case 64: Doing = "Shape.Visible": square.Visible = False: Found = square.Visible
    Case 65: Doing = "Shape.Name": square.Name = "Mine": Found = square.Name
    Case 66: Doing = "Shape.OnAction": square.OnAction = "AskReal16": Found = square.OnAction <> ""
    Case 67: Doing = "Shape.Fill": square.Fill.ForeColor.RGB = 255: Found = square.Fill.ForeColor.RGB
    Case 68: Doing = "Shape text": square.TextFrame2.TextRange.Text = "abc": Found = square.TextFrame2.TextRange.Text
    Case 69: Doing = "Shape.AlternativeText": square.AlternativeText = "alt": Found = square.AlternativeText
    Case 70: Doing = "Shape.Placement": square.Placement = xlFreeFloating: Found = square.Placement
    Case 71: Doing = "Shape.Locked": square.Locked = Not square.Locked: Found = square.Locked = c.Locked
    Case 72: Doing = "Shape.Delete": square.Delete: Found = "deleted"
    Case 73: Doing = "Shape.Copy and Paste": square.Copy: s.Paste: Found = "pasted"
    Case 74: Doing = "ChartObjects.Add": s.ChartObjects.Add 5, 5, 50, 50: Found = s.ChartObjects.Count
    Case 75: Doing = "ChartObject.Left": s.ChartObjects(1).Left = 320: Found = s.ChartObjects(1).Left
    Case 76: Doing = "Chart.HasTitle": s.ChartObjects(1).Chart.HasTitle = True: Found = s.ChartObjects(1).Chart.HasTitle
    Case 77: Doing = "ScrollArea": s.ScrollArea = "A1:F20": Found = s.ScrollArea
    Case 78: Doing = "Scenarios.Add": s.Scenarios.Add "one", c, Array(1): Found = s.Scenarios.Count
    Case 79: Doing = "Range.FormulaHidden": c.FormulaHidden = True: Found = c.FormulaHidden
    Case 80: Doing = "Characters.Font": c.Characters(1, 1).Font.Bold = True: Found = c.Characters(1, 1).Font.Bold
    Case 81: Doing = "BorderAround": c.BorderAround xlContinuous: Found = c.Borders(xlEdgeTop).LineStyle
    Case 82: Doing = "Range.Dirty": c.Dirty: Found = "dirty"
    Case 83: Doing = "Range.Delete": s.Range("D8").Delete xlShiftUp: Found = s.Range("D8").Value
    Case 84: Doing = "Rows.Insert": s.Rows(8).Insert: Found = s.Rows(12).OutlineLevel
    Case 85: Doing = "Copy to another sheet": c.Copy ThisWorkbook.Worksheets(1).Range("A1"): Found = ThisWorkbook.Worksheets(1).Range("A1").Value
    Case 86: Doing = "Cut": c.Cut ThisWorkbook.Worksheets(1).Range("A1"): Found = c.Value
    Case 87: Doing = "EnableOutlining": s.EnableOutlining = True: Found = s.EnableOutlining
    Case 88: Doing = "Visible": s.Visible = xlSheetHidden: Found = s.Visible
    Case 89: Doing = "Comment.Shape.Width": c.Comment.Shape.Width = 150: Found = c.Comment.Shape.Width
    Case 90: Doing = "Worksheet.Move": s.Move Before:=ThisWorkbook.Worksheets(1): Found = s.Index
    Case Else: Act = False
    End Select
End Function

Private Sub Say(ByVal label As String, ByVal answer As String)
    Print #9, label & vbTab & Replace(Replace(answer, vbCr, " "), vbLf, " ")
End Sub

Private Function Caught() As String
    If Err.Number = 0 Then Caught = "done" Else Caught = "error " & Err.Number & " " & Err.Description
    Err.Clear
End Function

Private Function Hid(ByVal first As Long, ByVal last As Long) As String
    Dim I As Long
    For I = first To last: Hid = Hid & IIf(s.Rows(I).Hidden, "h", "-"): Next I
End Function

Private Function Shows(ByVal r As Range) As String
    On Error Resume Next
    Err.Clear: Shows = r.ShowDetail
    Shows = Shows & " " & Caught()
End Function

' Range.ShowDetail of rows and columns with an outline, and where notes stand among the objects.
Private Sub Outlined()
    Dim one As Variant, square As Shape
    On Error Resume Next
    Set s = ThisWorkbook.Worksheets.Add
    s.Rows("2:5").Group: s.Rows("3:4").Group: s.Columns("B:C").Group: Err.Clear
    For Each one In Array(1, 2, 3, 5, 6, 7)
        Say "ShowDetail of row " & one, Shows(s.Rows(one))
    Next one
    Say "ShowDetail of A6", Shows(s.Range("A6"))
    Say "ShowDetail of rows 5 to 6", Shows(s.Rows("5:6"))
    Say "ShowDetail of column D", Shows(s.Columns(4))
    Say "ShowDetail of column B", Shows(s.Columns(2))
    s.Rows(5).ShowDetail = False: Say "row 5 closed", Caught() & " " & Hid(1, 7) & " " & Shows(s.Rows(5)) & Shows(s.Rows(6))
    s.Rows(6).ShowDetail = False: Say "row 6 closed", Caught() & " " & Hid(1, 7) & " " & Shows(s.Rows(6))
    s.Rows(6).ShowDetail = True: Say "row 6 opened", Caught() & " " & Hid(1, 7) & " " & Shows(s.Rows(5))
    s.Rows(5).ShowDetail = True: Say "row 5 opened", Caught() & " " & Hid(1, 7)
    s.Rows(3).ShowDetail = False: Say "row 3 closed", Caught() & " " & Hid(1, 7)
    s.Rows(1).ShowDetail = False: Say "row 1 closed", Caught() & " " & Hid(1, 7)
    s.Rows(3).ShowDetail = True: s.Range("A6").ShowDetail = False: Say "A6 closed", Caught() & " " & Hid(1, 7)
    s.Columns(4).ShowDetail = False: Say "column D closed", Caught() & " " & s.Columns(2).Hidden & Shows(s.Columns(4))
    s.Outline.SummaryRow = xlSummaryAbove: s.Outline.ShowLevels 3: Err.Clear
    s.Rows(1).ShowDetail = False: Say "summary above, row 1 closed", Caught() & " " & Hid(1, 7) & " " & Shows(s.Rows(1))
    s.Shapes.AddShape 1, 10, 10, 20, 20: s.Range("F2").AddComment "note": s.Shapes.AddShape 9, 40, 10, 20, 20
    s.Range("F4").AddComment "other"
    For Each square In s.Shapes: Say "object " & square.ZOrderPosition, square.Type & " " & square.Name & " " & Caught(): Next square
    s.Range("F2").Comment.Shape.ZOrder msoBringToFront: Say "note to the front", Caught() & " " & s.Range("F2").Comment.Shape.ZOrderPosition
    s.Shapes(1).ZOrder msoBringToFront: Say "the first object to the front", Caught()
    For Each square In s.Shapes: Say "then object " & square.ZOrderPosition, square.Type & " " & square.Name & " " & Caught(): Next square
    s.Delete
End Sub

Public Sub AskReal16()
    Dim I As Long, way As Long, more As Boolean, told As String
    Application.DisplayAlerts = False
    Open ThisWorkbook.Path & Application.PathSeparator & "real-macros-16.tsv" For Output As #9
    Print #9, "version" & vbTab & Application.Version & " " & Application.Build
    For way = 1 To 3
        For I = 1 To 200
            Ready way = 2
            If way = 3 Then s.Protect UserInterfaceOnly:=True Else s.Protect
            Found = "": told = "": more = True
            On Error Resume Next
            Err.Clear
            more = Act(I)
            If Err.Number <> 0 Then told = "error " & Err.Number & " " & Err.Description: Err.Clear: more = True
            Application.CutCopyMode = False
            On Error GoTo 0
            If more Then Print #9, Array("", "locked", "unlocked", "macros free")(way) & ", " & Doing & vbTab & Replace(Replace(told, vbCr, " "), vbLf, " ") & vbTab & Found
            s.Unprotect
            s.Delete
            If Not more Then Exit For
        Next I
    Next way
    Outlined
    Close #9
    Application.DisplayAlerts = True
End Sub
