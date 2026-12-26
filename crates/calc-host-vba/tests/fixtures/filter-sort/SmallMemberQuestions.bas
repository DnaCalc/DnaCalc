Attribute VB_Name = "SmallMemberQuestions"
Option Explicit
Private n As Integer
Private told As String

' Small members of the application, workbooks, sheets and ranges, and ranges published as web pages.
' Run AskSmallMembers and AskPublish in a saved, macro-enabled workbook. Answers go to small-member-questions.tsv beside it.
Public Sub AskSmallMembers()
    Dim b As Workbook, s As Worksheet, path As String, i As Long, v As Variant, o As Object, r As Range
    n = FreeFile
    path = ThisWorkbook.path & Application.PathSeparator
    Open path & "small-member-questions.tsv" For Output As #n
    Application.DisplayAlerts = False
    Set b = Workbooks.Add: Set s = b.Worksheets(1)
    On Error Resume Next
    told = "": told = Application.ProductCode: Say "ProductCode", told
    told = "": told = Application.MemoryFree: Say "MemoryFree", told
    told = "": told = Application.MemoryUsed: Say "MemoryUsed", told
    told = "": told = Application.MemoryTotal: Say "MemoryTotal", told
    told = "": told = Application.GenerateTableRefs: Say "GenerateTableRefs", told
    Err.Clear: Application.GenerateTableRefs = 0: told = "": told = Application.GenerateTableRefs: Say "GenerateTableRefs 0", told
    Err.Clear: Application.GenerateTableRefs = 5: told = "": told = Application.GenerateTableRefs: Say "GenerateTableRefs 5", told
    Application.GenerateTableRefs = 1
    Err.Clear: v = Application.FileConverters: told = "": told = TypeName(v): Say "FileConverters", told
    Err.Clear: v = Application.FileConverters(1, 1): told = "": told = TypeName(v): Say "FileConverters(1, 1)", told
    Err.Clear: v = Application.ClipboardFormats: told = "": told = Listed(v): Say "ClipboardFormats", told
    s.Range("A1").Value = 1: s.Range("A1").Copy
    Err.Clear: v = Application.ClipboardFormats: told = "": told = Listed(v): Say "ClipboardFormats after Copy", told
    Err.Clear: v = Application.ClipboardFormats(1): told = "": told = TypeName(v) & " " & v: Say "ClipboardFormats(1)", told
    Application.CutCopyMode = False
    Err.Clear: v = Application.ClipboardFormats: told = "": told = Listed(v): Say "ClipboardFormats after CutCopyMode", told
    Err.Clear: v = Application.PreviousSelections: told = "": told = TypeName(v): Say "PreviousSelections", told
    s.Range("B2").Select: Application.Goto s.Range("C3"): Application.Goto s.Range("D4:E5")
    Err.Clear: v = Application.PreviousSelections: told = "": told = TypeName(v) & " " & LBound(v) & " " & UBound(v): Say "PreviousSelections after Goto", told
    For i = 1 To 5
        Err.Clear: told = "": told = Application.PreviousSelections(i).Address(External:=False): Say "PreviousSelections(" & i & ")", told
    Next i
    Err.Clear: Application.Goto: told = "": told = Selection.Address: Say "Goto alone", told
    Err.Clear: Application.OnRepeat "Again", "Nothing": Say "OnRepeat", "done"
    Err.Clear: Application.OnRepeat "Again", "": Say "OnRepeat with an empty macro", "done"
    Err.Clear: Application.RecordMacro "x = 1", "": Say "RecordMacro", "done"
    Err.Clear: told = "": Application.Repeat: told = "done": Say "Repeat", told
    told = "": told = s.DisplayAutomaticPageBreaks & " " & s.DisplayPageBreaks: Say "DisplayAutomaticPageBreaks", told
    Err.Clear: s.DisplayAutomaticPageBreaks = True: told = "": told = s.DisplayAutomaticPageBreaks & " " & s.DisplayPageBreaks: Say "DisplayAutomaticPageBreaks True", told
    s.DisplayPageBreaks = False
    told = "": told = s.ConsolidationFunction: Say "ConsolidationFunction", told
    told = "": told = TypeName(s.ConsolidationSources): Say "ConsolidationSources", told
    Err.Clear: v = s.ConsolidationOptions: told = "": told = Listed(v): Say "ConsolidationOptions", told
    s.Range("A1:B1").Value = Array("x", "n"): s.Range("A2:B2").Value = Array("one", 1): s.Range("A3:B3").Value = Array("two", 2): s.Range("A4:B4").Value = Array("one", 3)
    Err.Clear: s.Range("H1").Consolidate Array("Sheet1!R1C1:R4C2"), -4106, True, True: told = "": told = s.Range("I2").Value & " " & s.ConsolidationFunction: Say "Consolidate", told
    Err.Clear: v = s.ConsolidationSources: told = "": told = Listed(v): Say "ConsolidationSources then", told
    Err.Clear: v = s.ConsolidationOptions: told = "": told = Listed(v): Say "ConsolidationOptions then", told
    Err.Clear: told = "": told = TypeName(s.Range("A1:B2").CalculateRowMajorOrder): Say "CalculateRowMajorOrder", told
    Err.Clear: s.Range("A1:B4").SortSpecial Key1:=s.Range("B1"), Order1:=2, Header:=1: told = "": told = s.Range("B2").Value & " " & s.Range("B3").Value & " " & s.Range("B4").Value: Say "SortSpecial", told
    Err.Clear: s.Range("A1:B4").SortSpecial 1, s.Range("A1"), 1, , s.Range("B1"), 1, , , 1: told = "": told = s.Range("B2").Value & " " & s.Range("B3").Value & " " & s.Range("B4").Value: Say "SortSpecial by place", told
    ' Validation.
    With s.Range("F1").Validation
        .Delete
        Err.Clear: .Add 1, 1, 1, "1", "10": told = "": told = .IMEMode: Say "IMEMode", told
        For i = -1 To 11
            Err.Clear: .IMEMode = i: told = "": told = .IMEMode: Say "IMEMode " & i, told
        Next i
    End With
    ' Points of the screen.
    ActiveWindow.ScrollRow = 1: ActiveWindow.ScrollColumn = 1
    Dim x As Long, y As Long
    x = ActiveWindow.PointsToScreenPixelsX(0): y = ActiveWindow.PointsToScreenPixelsY(0)
    Point "first", x + 3, y + 3
    Point "to the right", x + 200, y + 50
    Point "above", x + 200, y - 5
    Point "beside", x - 5, y + 50
    Point "far away", 30000, 30000
    s.Shapes.AddShape 1, 90, 30, 60, 30
    Point "on a shape", x + 140, y + 55
    Err.Clear: ActiveWindow.ScrollWorkbookTabs 1: Say "ScrollWorkbookTabs 1", "done"
    Err.Clear: ActiveWindow.ScrollWorkbookTabs , 1: Say "ScrollWorkbookTabs first", "done"
    Err.Clear: ActiveWindow.ScrollWorkbookTabs: Say "ScrollWorkbookTabs", "done"
    Err.Clear: ActiveWindow.ScrollWorkbookTabs 1, 1: Say "ScrollWorkbookTabs both", "done"
    told = "": told = ActiveWindow.SheetViews.Count & " " & TypeName(ActiveWindow.SheetViews(1)) & " " & ActiveWindow.SheetViews(1).DisplayGridlines: Say "SheetViews", told
    ' Number formats.
    s.Range("B2").NumberFormat = "0.000 ""kg"""
    Err.Clear: b.DeleteNumberFormat "0.000 ""kg""": told = "": told = s.Range("B2").NumberFormat: Say "DeleteNumberFormat", told
    Err.Clear: b.DeleteNumberFormat "0.00": Say "DeleteNumberFormat of a built-in", "done"
    Err.Clear: b.DeleteNumberFormat "0.0000 ""none""": Say "DeleteNumberFormat of none", "done"
    ' Read-only.
    Err.Clear: b.ChangeFileAccess 3: told = "": told = b.ReadOnly: Say "ChangeFileAccess never saved", told
    b.SaveAs path & "small-members.xlsx", 51
    Err.Clear: b.ChangeFileAccess 3: told = "": told = b.ReadOnly & " " & b.Name & " " & b.Saved: Say "ChangeFileAccess 3", told
    Err.Clear: b.ChangeFileAccess 3: told = "": told = b.ReadOnly: Say "ChangeFileAccess 3 again", told
    Set b = Workbooks("small-members.xlsx")
    Err.Clear: b.ChangeFileAccess 2: Set b = Workbooks("small-members.xlsx"): told = "": told = b.ReadOnly & " " & b.Saved: Say "ChangeFileAccess 2", told
    Err.Clear: b.ChangeFileAccess 2: told = "": told = b.ReadOnly: Say "ChangeFileAccess 2 again", told
    Err.Clear: b.ChangeFileAccess 9: told = "": told = b.ReadOnly: Say "ChangeFileAccess 9", told
    Set s = b.Worksheets(1)
    ' What is taken out before a workbook goes to others.
    For Each v In Array(1, 4, 8, 12, 18, 5, 6, 7, 9, 10, 11, 13, 14, 15, 16, 17, 19, 20, 21, 22, 23, 24, 98, 99)
        s.Range("A1").ClearComments: s.Range("A1").AddComment "note"
        b.RemovePersonalInformation = False
        b.BuiltinDocumentProperties("Title").Value = "title": b.BuiltinDocumentProperties("Company").Value = "company"
        b.CustomDocumentProperties("mine").Delete: b.CustomDocumentProperties.Add "mine", False, 4, "x"
        b.Names.Add "here", "=Sheet1!$A$1": b.Names("here").Comment = "remark"
        Err.Clear: b.RemoveDocumentInformation v: told = ""
        If Err.Number <> 0 Then told = Fault()
        told = told & " " & s.Comments.Count & " " & b.RemovePersonalInformation & " " & b.BuiltinDocumentProperties("Title").Value & "/" & b.BuiltinDocumentProperties("Company").Value & " " & b.CustomDocumentProperties.Count & " " & b.Names("here").Comment
        Err.Clear: Say "RemoveDocumentInformation " & v, told
    Next v
    b.Close False
    Close #n
End Sub

' Ranges as web pages. Answers go to publish-questions.tsv, the pages to small-*.htm beside it.
Public Sub AskPublish()
    Dim b As Workbook, path As String
    n = FreeFile
    path = ThisWorkbook.path & Application.PathSeparator
    Open path & "publish-questions.tsv" For Output As #n
    Application.DisplayAlerts = False
    Set b = Workbooks.Add
    Publish b, b.Worksheets(1), path
    b.Close False
    Close #n
End Sub

' A range as a web page, as the macro for mails with a range in them writes it.
Private Sub Publish(b As Workbook, s As Worksheet, path As String)
    Dim o As Object, c As Object
    On Error Resume Next
    s.Cells.Clear
    s.Range("A1:D1").Value = Array("Item", "Price", "Date", "Note")
    s.Range("A2:D2").Value = Array("Apples & pears", 1234.5, DateSerial(2025, 3, 15), "<b>")
    s.Range("A3:D3").Value = Array("Plums", -7.25, DateSerial(2025, 4, 1), "a  b")
    s.Range("A4").Value = "Merged": s.Range("A4:B5").Merge: s.Range("C4").Value = True: s.Range("D4").Formula = "=1/0"
    s.Range("A1:D1").Font.Bold = True: s.Range("A1:D1").Interior.Color = RGB(31, 78, 121): s.Range("A1:D1").Font.Color = RGB(255, 255, 255)
    s.Range("B2:B3").NumberFormat = "#,##0.00;[Red]-#,##0.00": s.Range("C2:C3").NumberFormat = "d mmm yyyy"
    s.Range("A1:D5").Borders.LineStyle = 1: s.Range("A1:D1").Borders(9).Weight = 4
    s.Range("D2").Font.Italic = True: s.Range("D3").HorizontalAlignment = -4108: s.Range("D3").WrapText = True: s.Range("A4").VerticalAlignment = -4160
    s.Range("A3").Font.Name = "Arial": s.Range("A3").Font.Size = 14: s.Range("A3").Font.Underline = 2
    s.Hyperlinks.Add s.Range("D5"), "https://example.com/", , , "link"
    s.Columns(1).ColumnWidth = 20: s.Rows(3).RowHeight = 30: s.Columns(6).Hidden = True
    told = "": told = b.PublishObjects.Count & " " & TypeName(b.PublishObjects): Say "PublishObjects", told
    Err.Clear: Set o = b.PublishObjects.Add(SourceType:=4, Filename:=path & "small-range.htm", Sheet:=s.Name, Source:=s.Range("A1:D5").Address, HtmlType:=0)
    told = "": told = TypeName(o) & " " & b.PublishObjects.Count: Say "Add", told
    told = "": told = TypeName(o.DivID) & " " & (o.DivID Like "*_#*"): Say "DivID", told
    told = "": told = o.SourceType: Say "SourceType", told
    told = "": told = o.Sheet: Say "Sheet", told
    told = "": told = o.Source: Say "Source", told
    told = "": told = Replace(o.Filename, path, ""): Say "Filename", told
    told = "": told = o.HtmlType: Say "HtmlType", told
    told = "": told = o.Title: Say "Title", told
    told = "": told = o.AutoRepublish: Say "AutoRepublish", told
    Err.Clear: o.Publish True: told = "": told = Dir(path & "small-range.htm"): Say "Publish", told
    Err.Clear: o.Title = "A title": o.Publish True: told = "": told = o.Title: Say "Title put", told
    FileCopy path & "small-range.htm", path & "small-titled.htm"
    Err.Clear: Set c = b.PublishObjects.Add(1, path & "small-sheet.htm", s.Name, "", 0): c.Publish True: told = "": told = Dir(path & "small-sheet.htm") & " " & c.Source & " " & c.SourceType: Say "sheet", told
    Err.Clear: Set c = b.PublishObjects.Add(4, path & "small-f.htm", s.Name, "$E$1:$G$2", 0): c.Publish True: told = "": told = Dir(path & "small-f.htm"): Say "empty with a hidden column", told
    Err.Clear: Set c = b.PublishObjects.Add(4, path & "small-x.htm", "none", "$A$1", 0): told = "": told = TypeName(c): Say "no such sheet", told
    Err.Clear: Set c = b.PublishObjects.Add(4, path & "small-x.htm", s.Name, "nonsense", 0): c.Publish True: told = "": told = Dir(path & "small-x.htm"): Say "no such range", told
    Err.Clear: Set c = b.PublishObjects.Add(4, path & "none\small-x.htm", s.Name, "$A$1", 0): c.Publish True: Say "no such folder", "done"
    told = "": told = b.PublishObjects(1).Source & " " & TypeName(b.PublishObjects.Item(1).Parent) & " " & TypeName(b.PublishObjects.Parent): Say "Item", told
    Err.Clear: b.PublishObjects(1).Delete: told = "": told = b.PublishObjects.Count: Say "Delete", told
    Err.Clear: b.PublishObjects.Delete: told = "": told = b.PublishObjects.Count: Say "Delete all", told
    told = "": told = TypeName(b.WebOptions) & " " & b.WebOptions.Encoding & " " & b.WebOptions.RelyOnCSS & " " & b.WebOptions.AllowPNG & " " & b.WebOptions.OrganizeInFolder & " " & b.WebOptions.UseLongFileNames & " " & b.WebOptions.DownloadComponents & " " & b.WebOptions.RelyOnVML & " " & b.WebOptions.ScreenSize & " " & b.WebOptions.PixelsPerInch & " " & b.WebOptions.TargetBrowser & " " & b.WebOptions.FolderSuffix: Say "WebOptions", told
    Err.Clear: b.SaveAs path & "small-book.htm", 44: told = "": told = b.FileFormat & " " & b.Name: Say "SaveAs web page", told
End Sub

Private Sub Point(what As String, x As Long, y As Long)
    Dim o As Object
    On Error Resume Next
    Set o = ActiveWindow.RangeFromPoint(x, y)
    told = TypeName(o)
    If told = "Range" Then told = told & " " & o.Address
    Say "RangeFromPoint " & what, told
End Sub

Private Function Listed(v As Variant) As String
    Dim one As Variant, all As String
    If Not IsArray(v) Then Listed = TypeName(v): Exit Function
    For Each one In v
        all = all & " " & one
    Next one
    Listed = LBound(v) & " to " & UBound(v) & ":" & all
End Function

Private Function Fault() As String
    If Err.Number <> 0 Then Fault = " error " & Err.Number & " " & Replace(Replace(Err.Description, vbCr, " "), vbLf, " "): Err.Clear
End Function

' An error in the words leaves the line out of the call, so the next line says what it was.
Private Sub Say(what As String, words As Variant)
    Print #n, what & vbTab & words & Fault()
End Sub
