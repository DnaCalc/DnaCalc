Attribute VB_Name = "RealQuestions13"
Option Explicit
' What else ends the marks of copied cells, sorting formulas that name a sheet, chart values as a text, borders by their old
' numbers, passwords of a protected sheet, and the order of shapes, buttons and charts (dc-3zb90).
' Run AskReal13 in a new macro-enabled workbook that is saved in a folder; the answers go to real-macros-13.tsv beside it.
' Nothing is printed, no window needs an answer, no ActiveX. The workbook can be thrown away afterwards.
Private s As Worksheet
Private other As Worksheet
Private first As Worksheet
Private doing As String

Private Sub Say(ByVal label As String, ByVal answer As String)
    Print #9, label & vbTab & Replace(Replace(answer, vbCr, " "), vbLf, " ")
End Sub

Private Function Caught() As String
    If Err.Number = 0 Then Caught = "done" Else Caught = "error " & Err.Number & " " & Err.Description
    Err.Clear
End Function

Private Sub Fresh()
    On Error Resume Next
    s.Unprotect "a": Application.CutCopyMode = False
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
    Dim v As Variant, w As Worksheet
    Act = True
    Select Case i
    Case 1: doing = "Worksheets.Add": Worksheets.Add After:=s
    Case 2: doing = "copy a sheet": other.Copy After:=other
    Case 3: doing = "delete a sheet": Worksheets("Extra").Delete
    Case 4: doing = "Clear": s.Range("D2").Clear
    Case 5: doing = "ClearComments": s.Range("D2").ClearComments
    Case 6: doing = "ClearHyperlinks": s.Range("D2").ClearHyperlinks
    Case 7: doing = "Interior.Pattern": s.Range("D2").Interior.Pattern = xlGray50
    Case 8: doing = "Interior.ColorIndex none": s.Range("D2").Interior.ColorIndex = xlNone
    Case 9: doing = "HorizontalAlignment": s.Range("D2").HorizontalAlignment = xlCenter
    Case 10: doing = "UnMerge": s.Range("D2").UnMerge
    Case 11: doing = "BorderAround": s.Range("D2").BorderAround xlContinuous
    Case 12: doing = "Font.Color": s.Range("D2").Font.Color = 255
    Case 13: doing = "DisplayHeadings": ActiveWindow.DisplayHeadings = False: ActiveWindow.DisplayHeadings = True
    Case 14: doing = "DisplayZeros": ActiveWindow.DisplayZeros = False: ActiveWindow.DisplayZeros = True
    Case 15: doing = "Worksheet.Calculate": s.Calculate
    Case 16: doing = "Range.Calculate": s.Range("G1").Calculate
    Case 17: doing = "AutoOutline": s.Cells.AutoOutline
    Case 18: doing = "ClearOutline": s.Cells.ClearOutline
    Case 19: doing = "Workbook.Protect": ThisWorkbook.Protect: ThisWorkbook.Unprotect
    Case 20: doing = "PageSetup.PrintArea": s.PageSetup.PrintArea = "$A$1:$B$2"
    Case 21: doing = "PageSetup read": v = s.PageSetup.LeftHeader
    Case 22: doing = "Range.Name": s.Range("D2").Name = "Second"
    Case 23: doing = "ListRows.Add": s.ListObjects(1).ListRows.Add
    Case 24: doing = "ListObject style": s.ListObjects(1).TableStyle = "TableStyleLight1"
    Case 25: doing = "Sort.Apply": s.Sort.SortFields.Clear: s.Sort.SortFields.Add s.Range("D2:D4"): s.Sort.SetRange s.Range("D1:E4"): s.Sort.Header = xlYes: s.Sort.Apply
    Case 26: doing = "ShowAllData": s.ShowAllData
    Case 27: doing = "Validation.Delete": s.Range("D2").Validation.Delete
    Case 28: doing = "FormatConditions.Delete": s.Cells.FormatConditions.Delete
    Case 29: doing = "EnableEvents": Application.EnableEvents = False: Application.EnableEvents = True
    Case 30: doing = "Insert on another sheet": other.Rows(3).Insert
    Case 31: doing = "ChartObjects.Add": s.ChartObjects.Add 200, 200, 100, 80
    Case 32: doing = "Shape deleted": s.Shapes(1).Delete
    Case 33: doing = "Characters.Text": s.Range("H1").Characters(1, 1).Text = "q"
    Case 34: doing = "Value of many cells": s.Range("L1:M400").Value = 1
    Case 35: doing = "Formula2": s.Range("L1").Formula2 = "=A1:A2"
    Case 36: doing = "Comment.Delete": s.Range("D5").Comment.Delete
    Case 37: doing = "StandardWidth": s.StandardWidth = 9
    Case 38: doing = "Outline.ShowLevels": s.Outline.ShowLevels 1
    Case 39: doing = "Range.Show": s.Range("L5").Show
    Case 40: doing = "Iteration": Application.Iteration = True: Application.Iteration = False
    Case 41: doing = "ReferenceStyle": Application.ReferenceStyle = xlR1C1: Application.ReferenceStyle = xlA1
    Case 42: doing = "Names.Delete": ThisWorkbook.Names("Second").Delete
    Case 43: doing = "Styles.Add": ThisWorkbook.Styles.Add("Own").Delete
    Case 44: doing = "FillRight": s.Range("D1:F1").FillRight
    Case 45: doing = "Copy a shape": s.Shapes(1).Copy
    Case 46: doing = "Copy a shape, then paste": s.Shapes(1).Copy: s.Paste s.Range("L1")
    Case Else: Act = False
    End Select
End Function

Private Sub Ends()
    Dim i As Long, told As String, more As Boolean
    On Error Resume Next
    For i = 1 To 200
        Fresh
        If i = 32 Or i = 45 Or i = 46 Then s.Shapes.AddShape 1, 200, 200, 30, 30
        If i = 3 Then Worksheets.Add.Name = "Extra": s.Activate
        If i = 26 Then s.Range("D1:E4").AutoFilter 1, "3"
        If i = 23 Or i = 24 Then s.ListObjects.Add xlSrcRange, s.Range("D1:E4"), , xlYes
        If i = 36 Then s.Range("D5").AddComment "note"
        If i = 38 Then s.Rows("30:31").Group
        s.Range("A1:B2").Copy
        Err.Clear
        more = Act(i)
        If Not more And Err.Number = 0 Then Exit For
        told = Caught()
        told = told & " mode " & Application.CutCopyMode
        s.Activate
        s.Range("P20").PasteSpecial xlPasteAll
        told = told & " paste " & Left$(Caught(), 10) & " " & s.Range("P20").Value & s.Range("Q21").Value
        Say "copy " & i & " " & doing, told
    Next i
    For i = Worksheets.Count To 1 Step -1
        If Not (Worksheets(i) Is s Or Worksheets(i) Is other Or Worksheets(i) Is first) Then Worksheets(i).Delete
    Next i
    Call Fresh: s.Range("A1:B2").Copy: Err.Clear: Worksheets.Add: ActiveSheet.Paste
    Say "a new sheet, then Paste", Caught() & " " & ActiveSheet.Range("A1").Value & ActiveSheet.Range("B2").Value: ActiveSheet.Delete
End Sub

Private Function Seen(ByVal area As String) As String
    Dim c As Range
    For Each c In s.Range(area)
        If Not IsEmpty(c.Value) Then Seen = Seen & " " & c.Address(False, False) & "=" & c.Value
    Next c
End Function

' Insert again and again while cells are marked.
Private Sub InsertsAgain()
    Dim i As Long
    On Error Resume Next
    Call Fresh: s.Rows(1).Copy
    For i = 1 To 3
        Err.Clear: s.Rows(5).Insert: Say "row 1 inserted, time " & i, Caught() & " mode " & Application.CutCopyMode & Seen("A1:H9")
    Next i
    Call Fresh: s.Range("A1:B1").Copy
    For i = 1 To 3
        Err.Clear: s.Range("A5").Insert xlShiftDown: Say "A1:B1 inserted, time " & i, Caught() & " mode " & Application.CutCopyMode & Seen("A1:C9")
    Next i
    Call Fresh: s.Range("A1:B1").Copy: s.Range("A5").Insert xlShiftDown: s.Range("L1").PasteSpecial xlPasteValues
    Err.Clear: s.Range("A5").Insert xlShiftDown: Say "Insert, PasteSpecial, Insert", Caught() & " mode " & Application.CutCopyMode & Seen("A1:C9")
    Call Fresh: s.Range("A3:B3").Value = 7: s.Range("A3:B3").Copy: s.Range("A1").Insert xlShiftDown: Err.Clear: s.Range("L1").PasteSpecial xlPasteValues
    Say "Insert above the marked cells, then PasteSpecial", Caught() & " mode " & Application.CutCopyMode & Seen("A1:M5")
    Call Fresh: s.Range("A1:A3").Copy: Err.Clear: s.Range("D5").Insert: Say "A1:A3 at D5", Caught() & Seen("D1:G9")
    Call Fresh: s.Range("A1:B2").Cut: Err.Clear: s.Range("B5").Insert xlShiftDown: Say "cut A1:B2 at B5", Caught() & Seen("A1:E9")
    Call Fresh: s.Range("A1:B2").Cut: Err.Clear: s.Range("D1").Insert xlShiftToRight: Say "cut A1:B2 at D1 to the right", Caught() & Seen("A1:K4")
    Call Fresh: other.Cells.Clear: other.Range("A1:B2").Value = 8: other.Range("A3").Value = 9: other.Range("A1:B2").Cut: Err.Clear: s.Range("A5").Insert xlShiftDown
    Say "cut on another sheet", Caught() & Seen("A1:C9") & " there " & other.UsedRange.Address(False, False) & " " & other.Range("A1").Value & " " & other.Range("A3").Value
End Sub

' Sorting formulas that name a sheet.
Private Sub Sorted()
    Dim one As Variant, how As Variant
    On Error Resume Next
    other.Cells.Clear: other.Range("A1:C6").Formula = "=ROW()*10+COLUMN()"
    For Each how In Array("Range.Sort", "Sort.Apply")
        For Each one In Array("=C1*2", "=Asked!C1*2", "=Other!A1", "=Other!$A$1", "=Other!A$1+C1", "=SUM(Other!A1:B1)", "=SUM(Asked!C1:D1)", "=C2", "=Asked!C2", "=SUM(C$1:C1)")
            s.Cells.Clear
            s.Range("A1").Value = 3: s.Range("A2").Value = 1: s.Range("A3").Value = 2
            s.Range("C1:D4").Formula = "=ROW()"
            s.Range("B1:B3").Formula = one: Err.Clear
            If how = "Range.Sort" Then
                s.Range("A1:B3").Sort s.Range("A1"), xlAscending, Header:=xlNo
            Else
                s.Sort.SortFields.Clear: s.Sort.SortFields.Add s.Range("A1:A3")
                s.Sort.SetRange s.Range("A1:B3"): s.Sort.Header = xlNo: s.Sort.Apply
            End If
            Say how & " " & one, Caught() & " " & s.Range("A1").Value & s.Range("A2").Value & s.Range("A3").Value & " " & s.Range("B1").Formula & " " & s.Range("B2").Formula & " " & s.Range("B3").Formula
        Next one
    Next how
    s.Cells.Clear: s.Range("A1:C1").Value = Array(3, 1, 2): s.Range("A2").Formula = "=Asked!A5": s.Range("B2").Formula = "=Asked!B5": s.Range("C2").Formula = "=Other!C5"
    Err.Clear: s.Range("A1:C2").Sort s.Range("A1"), xlAscending, Header:=xlNo, Orientation:=xlLeftToRight
    Say "columns sorted", Caught() & " " & s.Range("A1").Value & s.Range("B1").Value & s.Range("C1").Value & " " & s.Range("A2").Formula & " " & s.Range("B2").Formula & " " & s.Range("C2").Formula
End Sub

Private Function Listed(ByVal v As Variant) As String
    Dim one As Variant
    If Not IsArray(v) Then Listed = TypeName(v) & " " & CStr(v): Exit Function
    For Each one In v: Listed = Listed & TypeName(one) & " " & CStr(one) & ";": Next one
End Function

Private Sub Charted()
    Dim c As Chart, one As Variant
    On Error Resume Next
    For Each one In Array("2", "{1,2}", "={1,2}", "Asked!$A$1:$A$2", "=Asked!$A$1:$A$2", "A1:A2", "x", "")
        Fresh
        Set c = s.ChartObjects.Add(200, 200, 200, 150).Chart: c.ChartType = xlColumnClustered
        c.SeriesCollection.NewSeries.Values = s.Range("A1:B1"): Err.Clear
        c.SeriesCollection(1).Values = one: Say "Values = " & one, Caught() & " " & Listed(c.SeriesCollection(1).Values) & " " & c.SeriesCollection(1).Formula
        Err.Clear: c.SeriesCollection(1).XValues = one: Say "XValues = " & one, Caught() & " " & Listed(c.SeriesCollection(1).XValues) & " " & c.SeriesCollection(1).Formula
        Err.Clear: c.SeriesCollection(1).Name = one: Say "Name = " & one, Caught() & " " & c.SeriesCollection(1).Name & " " & c.SeriesCollection(1).Formula
    Next one
End Sub

' Which sides of B2:C3 get a line.
Private Sub Bordered()
    Dim one As Variant, c As Range, k As Long, told As String
    On Error Resume Next
    For Each one In Array(-4131, -4152, -4160, -4107, 1, 2, 3, 4, 7, 8, 9, 10, 11, 12)
        Call Fresh: s.Range("B2:C3").Borders(one).LineStyle = xlContinuous
        told = Caught()
        For Each c In s.Range("B2:C3")
            told = told & " " & c.Address(False, False) & ":"
            For k = 7 To 10: told = told & IIf(c.Borders(k).LineStyle = xlContinuous, k & ",", ""): Next k
        Next c
        Say "Borders(" & one & ")", told
    Next one
End Sub

Private Sub Locks()
    Dim one As Variant, two As Variant
    On Error Resume Next
    For Each one In Array("", "a")
        For Each two In Array("", "a", "b")
            Fresh
            s.Protect one: Err.Clear: s.Protect two
            Say "protected with '" & one & "', then with '" & two & "'", Caught() & " " & s.ProtectContents
            s.Unprotect "a": Say "protected with '" & one & "', then with '" & two & "': Unprotect with a", Caught() & " " & s.ProtectContents
            s.Unprotect "b": s.Unprotect "a"
        Next two
        If one = "" Then
            Call Fresh: s.Protect: Err.Clear: s.Protect: Say "protected twice without", Caught() & " " & s.ProtectContents
            Err.Clear: s.Protect UserInterfaceOnly:=True: Say "protected, then UserInterfaceOnly", Caught() & " " & s.ProtectionMode
            Err.Clear: s.Protect: Say "then protected again", Caught() & " " & s.ProtectionMode
            s.Protect UserInterfaceOnly:=True: s.Unprotect: Err.Clear: s.Protect: Say "UserInterfaceOnly, unprotected, protected", Caught() & " " & s.ProtectionMode
        End If
        s.Unprotect "a"
    Next one
    Call Fresh: s.Range("D2:D3").Validation.Add xlValidateWholeNumber, xlValidAlertStop, xlGreater, "1": s.Range("D3").Locked = False: s.Protect
    For Each one In Array("D2", "D3", "D5")
        Err.Clear: s.Range(one).Validation.Delete: Say "protected: Validation.Delete " & one, Caught()
        Err.Clear: s.Range(one).Validation.Add xlValidateWholeNumber, xlValidAlertStop, xlGreater, "1": Say "protected: Validation.Add " & one, Caught()
        Err.Clear: s.Range(one).Interior.Pattern = xlSolid: Say "protected: Interior.Pattern " & one, Caught()
        Err.Clear: s.Range(one).NumberFormat = "0.0": Say "protected: NumberFormat " & one, Caught()
    Next one
    s.Unprotect
End Sub

Private Function Names(ByVal w As Worksheet) As String
    Dim one As Shape
    For Each one In w.Shapes: Names = Names & one.Name & "(" & one.ZOrderPosition & "," & one.ID & ") ": Next one
End Function

' The order and the names of shapes, buttons and charts.
Private Sub Ordered()
    Dim b As Workbook, w As Worksheet, p As String, one As Variant
    On Error Resume Next
    p = ThisWorkbook.Path & Application.PathSeparator & "real-macros-13-order.xlsx"
    Set b = Workbooks.Add(xlWBATWorksheet): Set w = b.Worksheets(1)
    w.Shapes.AddShape 1, 10, 10, 40, 20: w.Buttons.Add 60, 10, 40, 20: w.ChartObjects.Add 110, 10, 80, 60
    w.Shapes.AddShape 9, 200, 10, 40, 20: w.CheckBoxes.Add 250, 10, 60, 20: w.Shapes.AddShape 5, 320, 10, 40, 20
    Say "names", Caught() & " " & Names(w)
    For Each one In Array(1, 2, 3): w.Shapes(one).AlternativeText = "text " & one: Next one
    Say "alternative texts", Caught() & " " & w.Shapes(1).AlternativeText & "/" & w.Shapes(2).AlternativeText & "/" & w.Shapes(3).AlternativeText & "/" & w.Shapes(5).AlternativeText
    b.SaveAs p, xlOpenXMLWorkbook: b.Close False: Set b = Workbooks.Open(p): Set w = b.Worksheets(1)
    Say "opened again", Caught() & " " & Names(w)
    w.Shapes.AddShape 1, 10, 100, 40, 20: w.Buttons.Add 60, 100, 40, 20: w.Shapes.AddShape 1, 110, 100, 40, 20: Say "three more", Caught() & " " & Names(w)
    w.Shapes("Button 2").ZOrder msoBringToFront: Say "button to the front", Caught() & " " & Names(w)
    w.Shapes("Chart 3").ZOrder msoSendToBack: Say "chart to the back", Caught() & " " & Names(w)
    w.Shapes("Chart 3").ZOrder msoBringForward: Say "chart forward", Caught() & " " & Names(w)
    w.Shapes("Rectangle 1").ZOrder msoSendBackward: Say "rectangle backward", Caught() & " " & Names(w)
    w.ChartObjects(1).BringToFront: Say "ChartObject to the front", Caught() & " " & Names(w)
    w.Buttons(1).SendToBack: Say "Button to the back", Caught() & " " & Names(w)
    b.Save: b.Close False: Set b = Workbooks.Open(p): Say "saved and opened again", Caught() & " " & Names(b.Worksheets(1)): b.Close False
    Kill p
End Sub

Private Sub Others()
    Dim v As Variant, w As Object
    On Error Resume Next
    Call Fresh: Set w = Windows("not there.xlsx"): Say "Windows of a name", Caught()
    Set w = Windows(99): Say "Windows(99)", Caught()
    Set w = Workbooks("not there.xlsx"): Say "Workbooks of a name", Caught()
    s.Buttons.Add 100, 50, -20, 10: Say "a button of negative width", Caught() & " " & s.Buttons.Count & " " & s.Buttons(1).Left & " " & s.Buttons(1).Width
    s.Shapes.AddShape 1, 100, 50, -20, 10: Say "a shape of negative width", Caught() & " " & s.Shapes.Count
    s.ChartObjects.Add 100, 50, -20, 10: Say "a chart of negative width", Caught() & " " & s.ChartObjects.Count
    Call Fresh: s.Range("A1").Select: ActiveWindow.ScrollRow = 1: ActiveWindow.ScrollColumn = 1: Err.Clear: ActiveWindow.FreezePanes = True
    Say "FreezePanes at A1", Caught() & " " & ActiveWindow.SplitRow & " " & ActiveWindow.SplitColumn & " of " & ActiveWindow.VisibleRange.Address(False, False) & " " & ActiveWindow.Panes.Count: ActiveWindow.FreezePanes = False
    s.Range("D1").Value = "text": Err.Clear: v = s.Range("G1").GoalSeek(5, s.Range("D1")): Say "GoalSeek that changes a text", Caught() & " " & v
    s.Range("G1").Formula = "=D1&""x""": Err.Clear: v = s.Range("G1").GoalSeek(5, s.Range("A1")): Say "GoalSeek of a text", Caught() & " " & v
End Sub

Public Sub AskReal13()
    Application.DisplayAlerts = False
    Set first = ThisWorkbook.Worksheets(1)
    Set other = ThisWorkbook.Worksheets.Add: other.Name = "Other"
    Set s = ThisWorkbook.Worksheets.Add: s.Name = "Asked"
    Open ThisWorkbook.Path & Application.PathSeparator & "real-macros-13.tsv" For Output As #9
    Print #9, "version" & vbTab & Application.Version & " " & Application.Build & " " & Application.International(xlCountrySetting)
    Ends
    InsertsAgain
    Sorted
    Charted
    Bordered
    Locks
    Ordered
    Others
    Application.CutCopyMode = False
    Close #9
    Application.DisplayAlerts = True
End Sub
