Attribute VB_Name = "StyleQuestions"
Option Explicit
Private n As Integer
Private told As String
Private failure As String

' Table styles made by a macro, ranges that people may change on a protected sheet, the texts about a table,
' and a few leftovers. Run AskStyles in a saved, macro-enabled workbook. Answers go to style-questions.tsv beside it.
Public Sub AskStyles()
    n = FreeFile
    Open ThisWorkbook.path & Application.PathSeparator & "style-questions.tsv" For Output As #n
    Application.DisplayAlerts = False
    AskTableStyles
    AskEditRanges
    AskTableTexts
    AskLeftovers
    Close #n
    Application.DisplayAlerts = True
End Sub

' What Excel reads in house.xlsx, which DNA Calc wrote, beside this workbook. Answers go to house-questions.tsv; Excel's own
' copy is house-by-excel.xlsx, and small-plain.htm is a range published without a title.
Public Sub AskHouse()
    Dim b As Workbook, s As Worksheet, t As TableStyle, o As ListObject, folder As String
    folder = ThisWorkbook.path & Application.PathSeparator
    n = FreeFile
    Open folder & "house-questions.tsv" For Output As #n
    Application.DisplayAlerts = False
    On Error Resume Next
    Set b = Workbooks.Open(folder & "house.xlsx"): told = "": told = b.Name: Say "Open", told
    Set s = b.Worksheets(1): Set o = s.ListObjects(1): Set t = b.TableStyles("House")
    told = "": told = Shown(t) & " " & b.DefaultTableStyle & " " & o.TableStyle: Say "House", told
    Say "Elements", Parts(t)
    Say "Header", Look(t.TableStyleElements(1))
    Say "Stripe", Look(t.TableStyleElements(5))
    told = "": told = t.TableStyleElements(5).StripeSize: Say "StripeSize", told
    told = "": told = o.Comment & " " & o.AlternativeText & " " & Replace(o.Summary, vbLf, "|"): Say "Texts", told
    Say "Ranges", Ranges(s.Protection.AllowEditRanges)
    Err.Clear: s.Protection.AllowEditRanges(1).Unprotect "key": told = "": told = s.Range("B2").AllowEdit: Say "Unprotect", told
    told = "": told = s.Range("A1").DisplayFormat.Interior.Color & " " & s.Range("A2").DisplayFormat.Interior.Color & " " & s.Range("A4").DisplayFormat.Interior.Color: Say "Colors", told
    Err.Clear: b.SaveAs folder & "house-by-excel.xlsx", 51: told = "": told = b.Name: Say "SaveAs", told
    b.Close False
    Set b = Workbooks.Add: b.Worksheets(1).Range("A1").Value = 1
    Err.Clear: b.PublishObjects.Add(4, folder & "small-plain.htm", b.Worksheets(1).Name, "$A$1:$B$2", 0).Publish True: Say "Publish without a title", "done"
    b.Close False
    Close #n
    Application.DisplayAlerts = True
End Sub

Private Sub AskTableStyles()
    Dim b As Workbook, s As Worksheet, t As TableStyle, u As TableStyle, e As TableStyleElement, o As ListObject, v As Variant, i As Long
    Set b = Workbooks.Add: Set s = b.Worksheets(1)
    On Error Resume Next
    told = "": told = b.TableStyles.Count: Say "TableStyles.Count", told
    told = "": told = b.TableStyles(1).Name & " " & b.TableStyles(2).Name & " " & b.TableStyles(60).Name & " " & b.TableStyles(61).Name: Say "TableStyles(1, 2, 60, 61)", told
    For i = 0 To 300 Step 50
        Err.Clear: told = "": told = b.TableStyles(i).Name: Say "TableStyles(" & i & ")", told
    Next i
    Err.Clear: told = "": told = b.TableStyles("tablestylelight3").Name: Say "TableStyles by name, other case", told
    Err.Clear: told = "": told = b.TableStyles("None such").Name: Say "TableStyles by an unknown name", told
    told = "": told = b.DefaultTableStyle & " " & TypeName(b.DefaultTableStyle): Say "DefaultTableStyle", told
    told = "": told = b.DefaultPivotTableStyle & " " & TypeName(b.DefaultPivotTableStyle): Say "DefaultPivotTableStyle", told
    ' A built-in style.
    Set t = b.TableStyles("TableStyleMedium2")
    told = "": told = Shown(t): Say "TableStyleMedium2", told
    told = "": told = TypeName(t.Parent) & " " & TypeName(b.TableStyles.Parent) & " " & TypeName(t.TableStyleElements.Parent) & " " & TypeName(t.TableStyleElements(1).Parent): Say "Parents", told
    told = "": told = t.TableStyleElements.Count: Say "TableStyleElements.Count", told
    Say "Elements of TableStyleMedium2", Parts(t)
    told = "": told = Look(t.TableStyleElements(1)): Say "TableStyleMedium2 header", told
    told = "": told = Look(t.TableStyleElements(0)): Say "TableStyleMedium2 whole", told
    told = "": told = Look(t.TableStyleElements(5)): Say "TableStyleMedium2 stripe", told
    told = "": told = Look(t.TableStyleElements(9)): Say "TableStyleMedium2 first header", told
    Err.Clear: t.TableStyleElements(1).Interior.Color = 255: Say "Changing a built-in style", Look(t.TableStyleElements(1))
    Err.Clear: t.Delete: told = "": told = b.TableStyles("TableStyleMedium2").Name: Say "Deleting a built-in style", told
    Err.Clear: t.ShowAsAvailableTableStyle = False: Say "ShowAsAvailable of a built-in style", Shown(t)
    ' One's own.
    Err.Clear: Set t = b.TableStyles.Add("House"): Say "Add", Shown(t)
    told = "": told = b.TableStyles.Count & " " & b.TableStyles(b.TableStyles.Count).Name: Say "Count after Add", told
    told = "": told = b.TableStyles(1).Name: Say "TableStyles(1) after Add", told
    Err.Clear: Set u = Nothing: Set u = b.TableStyles.Add("House"): Say "Add the same name", TypeName(u)
    Err.Clear: Set u = Nothing: Set u = b.TableStyles.Add("HOUSE"): Say "Add the same name, other case", TypeName(u)
    Err.Clear: Set u = Nothing: Set u = b.TableStyles.Add(""): told = "": told = u.Name: Say "Add an empty name", told
    Err.Clear: Set u = Nothing: Set u = b.TableStyles.Add("TableStyleLight1"): Say "Add a built-in name", TypeName(u)
    Err.Clear: Set u = Nothing: Set u = b.TableStyles.Add("With space 1"): told = "": told = u.Name: Say "Add a name with spaces", told
    Err.Clear: Set u = Nothing: Set u = b.TableStyles.Add(String(256, "x")): told = "": told = Len(u.Name): Say "Add a name of 256 letters", told
    Say "Elements of a new style", Parts(t)
    Set e = t.TableStyleElements(1)
    told = "": told = Look(e): Say "New header", told
    Err.Clear: e.Interior.Color = RGB(200, 30, 40): Say "Interior.Color", Look(e)
    told = "": told = Fill(e.Interior): Say "Interior then", told
    Err.Clear: e.Interior.ThemeColor = 5: e.Interior.TintAndShade = 0.4: told = "": told = Fill(e.Interior): Say "Interior.ThemeColor", told
    Err.Clear: e.Interior.Pattern = 17: told = "": told = Fill(e.Interior): Say "Interior.Pattern", told
    Err.Clear: e.Interior.Pattern = -4142: told = "": told = e.HasFormat & " " & Fill(e.Interior): Say "Interior.Pattern none", told
    Err.Clear: e.Font.Bold = True: Say "Font.Bold", Look(e)
    Err.Clear: e.Font.Italic = True: Say "Font.Italic", Look(e)
    Err.Clear: e.Font.Color = 255: Say "Font.Color", Look(e)
    Err.Clear: e.Font.Name = "Arial": told = "": told = Plain(e.Font.Name): Say "Font.Name", told
    Err.Clear: e.Font.Size = 14: told = "": told = Plain(e.Font.Size): Say "Font.Size", told
    Err.Clear: e.Font.Underline = 2: told = "": told = Plain(e.Font.Underline): Say "Font.Underline", told
    Err.Clear: e.Borders(9).LineStyle = 1: Say "Border below", Look(e)
    Err.Clear: e.Borders(9).Weight = 4: told = "": told = Plain(e.Borders(9).Weight) & " " & Plain(e.Borders(9).LineStyle): Say "Border below, thick", told
    Err.Clear: e.Borders(9).Weight = -4138: told = "": told = Plain(e.Borders(9).Weight) & " " & Plain(e.Borders(9).LineStyle): Say "Border below, medium", told
    Err.Clear: e.Borders(12).LineStyle = 1: told = "": told = Plain(e.Borders(12).LineStyle): Say "Border between rows", told
    Err.Clear: e.Borders(5).LineStyle = 1: told = "": told = Plain(e.Borders(5).LineStyle): Say "Border diagonal", told
    told = "": told = Plain(e.Borders.LineStyle) & " " & Plain(e.Borders.Count): Say "Borders.LineStyle", told
    Err.Clear: e.Borders.LineStyle = 1: Say "Borders.LineStyle 1", Look(e)
    ' Bands.
    Set e = t.TableStyleElements(5)
    told = "": told = Plain(e.StripeSize): Say "StripeSize", told
    For i = 0 To 10
        Err.Clear: e.StripeSize = i: told = "": told = Plain(e.StripeSize) & " " & e.HasFormat: Say "StripeSize = " & i, told
    Next i
    Err.Clear: told = "": told = Plain(t.TableStyleElements(1).StripeSize): Say "StripeSize of the header", told
    Err.Clear: t.TableStyleElements(1).StripeSize = 2: Say "StripeSize of the header = 2", "done"
    Say "Elements of House", Parts(t)
    Err.Clear: t.TableStyleElements(1).Clear: Say "Clear", Look(t.TableStyleElements(1))
    t.TableStyleElements(1).Interior.Color = RGB(200, 30, 40)
    ' The style on a table.
    s.Range("A1:B4").Value = 1: s.Range("A1:B1").Value = Array("a", "b")
    Set o = s.ListObjects.Add(1, s.Range("A1:B4"), , 1)
    told = "": told = o.TableStyle & " " & TypeName(o.TableStyle): Say "A new table's style", told
    Err.Clear: o.TableStyle = "House": told = "": told = o.TableStyle: Say "TableStyle = House", told
    told = "": told = s.Range("A1").DisplayFormat.Interior.Color & " " & s.Range("A1").Interior.Color: Say "The header's color", told
    told = "": told = s.Range("A1").DisplayFormat.Font.Bold & " " & s.Range("A2").DisplayFormat.Interior.Color: Say "Other parts of the table", told
    s.Range("A1").Interior.Color = 65535: told = "": told = s.Range("A1").DisplayFormat.Interior.Color: Say "The header's color with its own fill", told
    s.Range("A1").Interior.Pattern = -4142
    Err.Clear: o.TableStyle = "house": told = "": told = o.TableStyle: Say "TableStyle = house", told
    Err.Clear: o.TableStyle = "None such": told = "": told = o.TableStyle: Say "TableStyle = None such", told
    Err.Clear: o.TableStyle = b.TableStyles("House"): told = "": told = o.TableStyle: Say "TableStyle from a style", told
    ' Copies.
    Err.Clear: Set u = Nothing: Set u = t.Duplicate: told = "": told = u.Name: Say "Duplicate", told & " " & Parts(u)
    Err.Clear: Set u = Nothing: Set u = t.Duplicate: told = "": told = u.Name: Say "Duplicate again", told
    Err.Clear: Set u = Nothing: Set u = t.Duplicate("House two"): told = "": told = u.Name: Say "Duplicate with a name", told
    Err.Clear: Set u = Nothing: Set u = t.Duplicate("House"): told = "": told = u.Name: Say "Duplicate with a taken name", told
    Err.Clear: Set u = Nothing: Set u = b.TableStyles("TableStyleMedium2").Duplicate: told = "": told = u.Name & " " & Shown(u): Say "Duplicate a built-in style", told
    Say "Elements of that copy", Parts(u)
    Err.Clear: Set u = Nothing: Set u = b.TableStyles("PivotStyleLight16").Duplicate("Pivot copy"): told = "": told = u.Name & " " & Shown(u): Say "Duplicate a pivot style", told
    Say "Elements of PivotStyleLight16", Parts(b.TableStyles("PivotStyleLight16"))
    ' Where it is offered.
    Err.Clear: t.ShowAsAvailablePivotTableStyle = True: Say "ShowAsAvailablePivotTableStyle", Shown(t)
    Err.Clear: t.ShowAsAvailableTableStyle = False: Say "ShowAsAvailableTableStyle False", Shown(t)
    told = "": told = o.TableStyle: Say "The table then", told
    t.ShowAsAvailableTableStyle = True
    ' Defaults.
    Err.Clear: b.DefaultTableStyle = "House": told = "": told = b.DefaultTableStyle: Say "DefaultTableStyle = House", told
    s.Range("D1:E4").Value = 1
    told = "": told = s.ListObjects.Add(1, s.Range("D1:E4"), , 1).TableStyle: Say "A table made then", told
    Err.Clear: b.DefaultTableStyle = "None such": told = "": told = b.DefaultTableStyle: Say "DefaultTableStyle = None such", told
    Err.Clear: b.DefaultTableStyle = "": told = "": told = b.DefaultTableStyle: Say "DefaultTableStyle empty", told
    b.DefaultTableStyle = "House"
    ' A style that a table has goes.
    Err.Clear: t.Delete: told = "": told = o.TableStyle: Say "Delete", told
    told = "": told = b.DefaultTableStyle: Say "DefaultTableStyle after Delete", told
    Err.Clear: told = "": told = t.Name: Say "The object after Delete", told
    Err.Clear: told = "": told = b.TableStyles("House").Name: Say "House after Delete", told
    b.Close False
End Sub

Private Sub AskEditRanges()
    Dim b As Workbook, s As Worksheet, r As AllowEditRanges, a As AllowEditRange, c As AllowEditRange, i As Long
    Set b = Workbooks.Add: Set s = b.Worksheets(1)
    On Error Resume Next
    Set r = s.Protection.AllowEditRanges
    told = "": told = TypeName(r) & " " & r.Count: Say "AllowEditRanges", told
    Err.Clear: told = "": told = r(1).Title: Say "AllowEditRanges(1) of none", told
    Err.Clear: Set a = r.Add("Zulu", s.Range("B2:C3")): told = "": told = TypeName(a) & " " & a.Title & " " & a.Range.Address: Say "Add", told
    Err.Clear: Set c = r.Add("alpha", s.Range("E1,G1:G4"), "key"): told = "": told = c.Title & " " & c.Range.Address: Say "Add with a password, two areas", told
    Say "Order", Ranges(r)
    Err.Clear: Set c = Nothing: Set c = r.Add("ZULU", s.Range("A9")): Say "Add a taken title", TypeName(c)
    Err.Clear: Set c = Nothing: Set c = r.Add("", s.Range("A10")): told = "": told = c.Title: Say "Add an empty title", told
    Err.Clear: Set c = Nothing: Set c = r.Add("1 two", s.Range("A11")): told = "": told = c.Title: Say "Add a title with a space", told
    Err.Clear: Set c = Nothing: Set c = r.Add("a-b!", s.Range("A12")): told = "": told = c.Title: Say "Add a title with signs", told
    Err.Clear: Set c = Nothing: Set c = r.Add("Over", s.Range("B3:D5")): told = "": told = c.Range.Address: Say "Add over another range", told
    Err.Clear: Set c = Nothing: Set c = r.Add("Else", b.Worksheets.Add.Range("A1")): Say "Add a range of another sheet", TypeName(c)
    s.Activate
    Say "Order then", Ranges(r)
    Err.Clear: told = "": told = r("zulu").Title: Say "By title", told
    Err.Clear: told = "": told = r("None").Title: Say "By an unknown title", told
    Err.Clear: told = "": told = r(0).Title: Say "By 0", told
    told = "": told = TypeName(a.Users) & " " & a.Users.Count: Say "Users", told
    Err.Clear: a.Title = "Mike": told = "": told = a.Title: Say "Title", told
    Say "Order after Title", Ranges(r)
    Err.Clear: a.Title = "alpha": told = "": told = a.Title: Say "Title taken", told
    Err.Clear: Set a.Range = s.Range("B2:B9"): told = "": told = a.Range.Address: Say "Range", told
    Err.Clear: a.ChangePassword "door": Say "ChangePassword", "done"
    Err.Clear: a.Unprotect "wrong": Say "Unprotect on an open sheet, wrong", "done"
    ' On the protected sheet.
    s.Protect "pw"
    Err.Clear: s.Range("A1").Value = 1: told = "": told = s.Range("A1").Value: Say "A locked cell", told
    Err.Clear: s.Range("B2").Value = 1: told = "": told = s.Range("B2").Value: Say "A cell of a range with a password", told
    told = "": told = s.Range("B2").AllowEdit & " " & s.Range("A1").AllowEdit & " " & s.Range("B2:B9").AllowEdit & " " & s.Range("A1:B9").AllowEdit: Say "AllowEdit before", told
    Err.Clear: a.Unprotect "wrong": Say "Unprotect, wrong", "done"
    told = "": told = s.Range("B2").AllowEdit: Say "AllowEdit after the wrong one", told
    Err.Clear: a.Unprotect "door": Say "Unprotect", "done"
    told = "": told = s.Range("B2").AllowEdit: Say "AllowEdit then", told
    Err.Clear: s.Range("B2").Value = 5: told = "": told = s.Range("B2").Value: Say "The cell then", told
    Err.Clear: s.Range("D5").Value = 5: told = "": told = s.Range("D5").Value & " " & s.Range("D5").AllowEdit: Say "A cell of a range without a password", told
    Err.Clear: Set c = Nothing: Set c = r.Add("Late", s.Range("H1")): Say "Add on a protected sheet", TypeName(c)
    Err.Clear: a.Title = "Late": told = "": told = a.Title: Say "Title on a protected sheet", told
    Err.Clear: a.Delete: Say "Delete on a protected sheet", CStr(r.Count)
    s.Unprotect "pw"
    s.Protect "pw"
    told = "": told = s.Range("B2").AllowEdit: Say "AllowEdit after protecting again", told
    s.Unprotect "pw"
    i = r.Count
    Err.Clear: a.Delete: Say "Delete", CStr(i - r.Count)
    Err.Clear: told = "": told = a.Title: Say "The object after Delete", told
    ' The range follows the cells.
    Set a = r("Over"): s.Rows(1).Insert
    told = "": told = a.Range.Address: Say "Range after a row was inserted", told
    s.Copy After:=b.Worksheets(b.Worksheets.Count)
    Say "On a copy of the sheet", Ranges(b.ActiveSheet.Protection.AllowEditRanges)
    b.Close False
End Sub

Private Sub AskTableTexts()
    Dim b As Workbook, s As Worksheet, o As ListObject
    Set b = Workbooks.Add: Set s = b.Worksheets(1)
    On Error Resume Next
    s.Range("A1:B3").Value = 1
    Set o = s.ListObjects.Add(1, s.Range("A1:B3"), , 1)
    told = "": told = "[" & o.Comment & "] [" & o.AlternativeText & "] [" & o.Summary & "]": Say "Texts of a new table", told
    Err.Clear: o.Comment = "Sales of the week": told = "": told = o.Comment & " " & b.Names.Count: Say "Comment", told
    Err.Clear: o.AlternativeText = "Title": o.Summary = "Line one" & vbLf & "line two": told = "": told = o.AlternativeText & " " & Replace(o.Summary, vbLf, "|"): Say "AlternativeText and Summary", told
    Err.Clear: o.Comment = String(256, "x"): told = "": told = Len(o.Comment): Say "Comment of 256 letters", told
    Err.Clear: o.Comment = String(300, "x"): told = "": told = Len(o.Comment): Say "Comment of 300 letters", told
    Err.Clear: o.Comment = "": told = "": told = "[" & o.Comment & "]": Say "Comment empty", told
    b.Close False
End Sub

Private Sub AskLeftovers()
    Dim b As Workbook, s As Worksheet, v As Variant
    On Error Resume Next
    ' The format of a rule that sets nothing, and then one thing after the other.
    Set b = Workbooks.Add: Set s = b.Worksheets(1)
    s.Range("A1:A3").FormatConditions.Add 2, , "=TRUE"
    With s.Range("A1").FormatConditions(1)
        told = "": told = Fill(.Interior): Say "A rule's Interior", told
        Say "A rule's Font", Letters(.Font)
        .Interior.Color = 255: told = "": told = Fill(.Interior): Say "A rule's Interior.Color", told
        .Interior.Pattern = 17: told = "": told = Fill(.Interior): Say "A rule's Interior.Pattern", told
        .Font.Bold = True: Say "A rule's Font.Bold", Letters(.Font)
        .Font.Color = 255: Say "A rule's Font.Color", Letters(.Font)
        .Font.Italic = False: Say "A rule's Font.Italic False", Letters(.Font)
    End With
    b.Close False
    ' What Workbooks.Add makes from a number.
    For Each v In Array(-4167, 0, 1, 2, 5)
        Set b = Nothing: Err.Clear
        Set b = Workbooks.Add(v): told = "": told = TypeName(b) & " " & b.Sheets.Count & " " & TypeName(b.Sheets(1)): Say "Workbooks.Add " & v, told
        If Not b Is Nothing Then b.Close False
    Next v
    ' Formats alone take merged cells along.
    Set b = Workbooks.Add: Set s = b.Worksheets(1)
    s.Range("A1:B2").Merge: s.Range("A1").Value = 7
    s.Range("A1:C3").Copy
    Err.Clear: s.Range("E1").PasteSpecial -4122: told = "": told = s.Range("E1").MergeArea.Address & " " & s.Range("E1").Value: Say "Formats pasted from merged cells", told
    s.Range("E6:F6").Merge: s.Range("H1:J3").Copy
    Err.Clear: s.Range("E5").PasteSpecial -4122: told = "": told = s.Range("E6").MergeArea.Address: Say "Formats pasted over merged cells", told
    s.Range("L1:M1").Merge
    s.Range("A1:C3").Copy
    Err.Clear: s.Range("L1").PasteSpecial -4163: told = "": told = s.Range("L1").MergeArea.Address & " " & s.Range("L1").Value: Say "Values pasted from merged cells", told
    Application.CutCopyMode = False
    b.Close False
End Sub

Private Function Shown(ByVal t As TableStyle) As String
    Dim one As Variant
    Caught
    On Error Resume Next
    one = "-": one = t.BuiltIn: Shown = one
    one = "-": one = t.ShowAsAvailableTableStyle: Shown = Shown & " " & one
    one = "-": one = t.ShowAsAvailablePivotTableStyle: Shown = Shown & " " & one
    one = "-": one = t.ShowAsAvailableSlicerStyle: Shown = Shown & " " & one
    one = "-": one = t.ShowAsAvailableTimelineStyle: Shown = Shown & " " & one
    Err.Clear
End Function

' The numbers of the parts of a style that have a format, up to 27.
Private Function Parts(ByVal t As TableStyle) As String
    Dim i As Long, on_ As Boolean
    Caught
    On Error Resume Next
    For i = 0 To 27
        on_ = False: on_ = t.TableStyleElements(i).HasFormat
        If on_ Then Parts = Parts & " " & i
    Next i
    Parts = Trim(Parts)
    Err.Clear
End Function

Private Function Plain(ByVal v As Variant) As String
    If IsNull(v) Then
        Plain = "Null"
    ElseIf IsEmpty(v) Then
        Plain = "Empty"
    Else
        Plain = CStr(v)
    End If
End Function

Private Function Fill(ByVal i As Interior) As String
    Dim v As Variant
    Caught
    On Error Resume Next
    v = "-": v = i.Pattern: Fill = Plain(v)
    v = "-": v = i.Color: Fill = Fill & " " & Plain(v)
    v = "-": v = i.ColorIndex: Fill = Fill & " " & Plain(v)
    v = "-": v = i.ThemeColor: Fill = Fill & " " & Plain(v)
    v = "-": v = Format(i.TintAndShade, "0.00"): Fill = Fill & " " & Plain(v)
    v = "-": v = i.PatternColorIndex: Fill = Fill & " " & Plain(v)
    Err.Clear
End Function

Private Function Letters(ByVal f As Font) As String
    Dim v As Variant
    Caught
    On Error Resume Next
    v = "-": v = f.Bold: Letters = Plain(v)
    v = "-": v = f.Italic: Letters = Letters & " " & Plain(v)
    v = "-": v = f.FontStyle: Letters = Letters & " " & Plain(v)
    v = "-": v = f.Color: Letters = Letters & " " & Plain(v)
    v = "-": v = f.ColorIndex: Letters = Letters & " " & Plain(v)
    v = "-": v = f.Name: Letters = Letters & " " & Plain(v)
    v = "-": v = f.Size: Letters = Letters & " " & Plain(v)
    Err.Clear
End Function

Private Function Look(ByVal e As TableStyleElement) As String
    Dim v As Variant, i As Variant
    Caught
    On Error Resume Next
    v = "-": v = e.HasFormat: Look = Plain(v)
    Err.Clear
    v = "-": v = Fill(e.Interior): Look = Look & " | " & Plain(v)
    Err.Clear
    v = "-": v = Letters(e.Font): Look = Look & " | " & v
    Look = Look & " |"
    For Each i In Array(7, 8, 9, 10, 11, 12)
        v = "-": v = e.Borders(i).LineStyle: Look = Look & " " & Plain(v)
    Next i
    v = "-": v = e.Borders(8).Color: Look = Look & " " & Plain(v)
    v = "-": v = e.Borders(8).Weight: Look = Look & " " & Plain(v)
    Err.Clear
End Function

Private Function Ranges(ByVal r As AllowEditRanges) As String
    Dim i As Long
    Caught
    On Error Resume Next
    For i = 1 To r.Count
        Ranges = Ranges & " " & r(i).Title & "=" & r(i).Range.Address
    Next i
    Ranges = Trim(Ranges)
    Err.Clear
End Function

' What went wrong before the answer is made: every On Error line clears it.
Private Sub Caught()
    If Err.Number <> 0 Then failure = failure & " error " & Err.Number & " " & Replace(Replace(Err.Description, vbCr, " "), vbLf, " ")
End Sub

Private Sub Say(ByVal question As String, ByVal answer As String)
    Caught
    Print #n, question & vbTab & answer & failure
    failure = ""
    Err.Clear
End Sub
