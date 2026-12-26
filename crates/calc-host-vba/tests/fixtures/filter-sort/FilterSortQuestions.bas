Attribute VB_Name = "FilterSortQuestions"
Option Explicit
Private n As Integer
Private told As String

' Filters by color, icon and date, and sorting by color, icon and texts as numbers, as the macro recorder writes them.
' Run AskFilterSort in a saved, macro-enabled workbook. Answers go to filter-sort-questions.tsv beside it.
Public Sub AskFilterSort()
    Dim b As Workbook, s As Worksheet, r As Range, path As String, i As Long, l As ListObject, d As Variant
    n = FreeFile
    path = ThisWorkbook.path & Application.PathSeparator
    Open path & "filter-sort-questions.tsv" For Output As #n
    Application.DisplayAlerts = False
    Set b = Workbooks.Add: Set s = b.Worksheets(1)
    Fill s
    Set r = s.Range("A1:E11")
    Keep s, r, "red", 2, RGB(255, 0, 0), 8
    Keep s, r, "yellow", 2, RGB(255, 255, 0), 8
    Keep s, r, "accent", 2, s.Range("B5").Interior.Color, 8
    Keep s, r, "green, by a rule", 2, RGB(0, 255, 0), 8
    Keep s, r, "a color nobody has", 2, RGB(1, 2, 3), 8
    Keep s, r, "white", 2, RGB(255, 255, 255), 8
    Keep s, r, "color as text", 2, "255", 8
    Keep s, r, "color -1", 2, -1, 8
    Keep s, r, "color too large", 2, 16777216, 8
    Keep s, r, "no fill", 2, Empty, 12
    Keep s, r, "no fill with a color", 2, 255, 12
    Keep s, r, "red font", 5, RGB(255, 0, 0), 9
    Keep s, r, "black font", 5, RGB(0, 0, 0), 9
    Keep s, r, "automatic font", 5, Empty, 13
    Keep s, r, "no icon", 4, Empty, 14
    Keep s, r, "no icon where there is no rule", 2, Empty, 14
    For i = 1 To 3
        Keep s, r, "icon " & i, 4, b.IconSets(1).Item(i), 10
    Next i
    Keep s, r, "icon of another set", 4, b.IconSets(3).Item(1), 10
    Keep s, r, "icon as number", 4, 1, 10
    For i = 0 To 35
        Keep s, r, "dynamic " & i, 3, i, 11
    Next i
    Keep s, r, "above average", 2, 33, 11
    Keep s, r, "below average", 2, 34, 11
    Keep s, r, "dynamic text", 3, "1", 11
    Dates s, r, "a year", Array(0, "12/31/2024")
    Dates s, r, "a month", Array(1, "3/31/2025")
    Dates s, r, "a day", Array(2, "3/15/2025")
    Dates s, r, "an hour", Array(3, "3/15/2025 13:59:59")
    Dates s, r, "a minute", Array(4, "3/15/2025 13:30:0")
    Dates s, r, "a second", Array(5, "3/15/2025 13:30:0")
    Dates s, r, "two", Array(0, "12/31/2024", 1, "3/31/2025")
    Dates s, r, "a year alone", Array(0, "2024")
    Dates s, r, "a true date", Array(2, DateSerial(2025, 3, 15))
    Dates s, r, "uneven", Array(0, "12/31/2024", 1)
    Dates s, r, "level 6", Array(6, "12/31/2024")
    On Error Resume Next
    Err.Clear: r.AutoFilter 3, Array("="), 7, Array(0, "12/31/2024"): Note "a year and blanks", Shown(r) & Fault()
    r.AutoFilter 3
    Err.Clear: r.AutoFilter 2, RGB(255, 0, 0), 8: r.AutoFilter 1, "<>c5": Note "color and text", Shown(r) & Fault()
    Err.Clear: told = "": told = s.AutoFilter.Filters(2).Criteria1.Color: Note "Criteria1.Color", told & Fault()
    Err.Clear: told = "": told = s.AutoFilter.Filters(2).Criteria1.ColorIndex: Note "Criteria1.ColorIndex", told & Fault()
    Err.Clear: told = "": told = s.AutoFilter.Filters(2).Criteria1.Pattern: Note "Criteria1.Pattern", told & Fault()
    Err.Clear: told = "": told = TypeName(s.AutoFilter.Filters(2).Criteria1.Parent): Note "Criteria1.Parent", told & Fault()
    Err.Clear: s.AutoFilter.Filters(2).Criteria1.Color = 0: told = "": told = s.AutoFilter.Filters(2).Criteria1.Color: Note "Criteria1.Color put", told & Fault()
    s.AutoFilterMode = False
    Err.Clear: s.Range("A1:E11").AutoFilter 4, b.IconSets(1).Item(3), 10: told = "": told = s.AutoFilter.Filters(4).Criteria1.Index & " " & s.AutoFilter.Filters(4).Criteria1.Parent.ID & " " & TypeName(s.AutoFilter.Filters(4).Criteria1.Parent): Note "icon filter", told & Fault()
    s.AutoFilterMode = False
    Err.Clear: told = "": told = b.IconSets(1).Item(1).Index: Note "Icon part 1", told & Fault()
    Err.Clear: told = "": told = TypeName(b.IconSets(1).Item(1)): Note "Icon part 2", told & Fault()
    Err.Clear: told = "": told = TypeName(b.IconSets(1)(2)): Note "Icon part 4", told & Fault()
    Err.Clear: told = "": told = b.IconSets(1).Item(4).Index: Note "Icon 4 of 3", told & Fault()
    Err.Clear: told = "": told = b.IconSets(1).Item(0).Index: Note "Icon 0", told & Fault()
    ' A table.
    Err.Clear: Set l = s.ListObjects.Add(1, s.Range("A1:E11"), , 1): l.Range.AutoFilter 2, RGB(255, 0, 0), 8: Note "table by color", Shown(r) & " " & l.AutoFilter.Filters(2).Operator & Fault()
    l.Range.AutoFilter 2
    Err.Clear: l.Sort.SortFields.Clear: l.Sort.SortFields.Add(s.Range("B1:B11"), 1, 1, , 0).SortOnValue.Color = RGB(255, 0, 0): l.Sort.Header = 1: l.Sort.Apply: Note "table sorted by color", Shown(r) & Fault()
    l.Unlist
    Fill s
    AskSort b, s
    b.Close False
    Close #n
End Sub

Private Sub AskSort(b As Workbook, s As Worksheet)
    Dim f As Object, v As Object, i As Long
    On Error Resume Next
    s.Sort.SortFields.Clear
    For i = 0 To 3
        Err.Clear: Set f = Nothing: Set f = s.Sort.SortFields.Add(s.Range("B2:B11"), i, 1)
        told = "": told = f.SortOn: Note "field " & i, told & Fault()
        Err.Clear: told = "": told = TypeName(f.SortOnValue): Note "field " & i & " SortOnValue", told & Fault()
        Err.Clear: told = "": told = TypeName(f.SortOnValue.Parent): Note "field " & i & " Parent", told & Fault()
        Err.Clear: told = "": told = f.SortOnValue.Color: Note "field " & i & " Color", told & Fault()
        Err.Clear: told = "": told = f.SortOnValue.ColorIndex: Note "field " & i & " ColorIndex", told & Fault()
        Err.Clear: told = "": told = f.SortOnValue.Index: Note "field " & i & " Index", told & Fault()
        Err.Clear: f.SortOnValue.Color = RGB(1, 2, 3): told = "": told = f.SortOnValue.Color: Note "field " & i & " Color put", told & Fault()
        Err.Clear: f.SetIcon b.IconSets(1).Item(2): told = "": told = f.SortOn & " " & TypeName(f.SortOnValue): Note "field " & i & " SetIcon", told & Fault()
        Err.Clear: told = "": told = f.SortOnValue.Index & " " & f.SortOnValue.Parent.ID: Note "field " & i & " icon", told & Fault()
        s.Sort.SortFields.Clear
    Next i
    ' One key, on top and at the bottom.
    ByColor s, "red on top", "B", 1, 1, RGB(255, 0, 0)
    ByColor s, "red at the bottom", "B", 1, 2, RGB(255, 0, 0)
    ByColor s, "accent on top", "B", 1, 1, s.Range("B5").Interior.Color
    ByColor s, "green, by a rule", "B", 1, 1, RGB(0, 255, 0)
    ByColor s, "a color nobody has", "B", 1, 1, RGB(1, 2, 3)
    ByColor s, "white", "B", 1, 1, RGB(255, 255, 255)
    ByColor s, "no color given", "B", 1, 1, -1
    ByColor s, "red font on top", "E", 2, 1, RGB(255, 0, 0)
    ByColor s, "red font at the bottom", "E", 2, 2, RGB(255, 0, 0)
    ByColor s, "black font", "E", 2, 1, 0
    ByColor s, "no font color given", "E", 2, 1, -1
    For i = 1 To 3
        Fill s: s.Sort.SortFields.Clear
        Err.Clear: s.Sort.SortFields.Add(s.Range("D2:D11"), 3, 1).SetIcon b.IconSets(1).Item(i): SortNow s: Note "icon " & i & " on top", Shown(s.Range("A1:E11")) & Fault()
    Next i
    Fill s: s.Sort.SortFields.Clear
    Err.Clear: s.Sort.SortFields.Add s.Range("D2:D11"), 3, 1: SortNow s: Note "no icon given", Shown(s.Range("A1:E11")) & Fault()
    ' Several keys.
    Fill s: s.Sort.SortFields.Clear: Err.Clear
    s.Sort.SortFields.Add(s.Range("B2:B11"), 1, 1).SortOnValue.Color = RGB(255, 255, 0)
    s.Sort.SortFields.Add(s.Range("B2:B11"), 1, 1).SortOnValue.Color = RGB(255, 0, 0)
    s.Sort.SortFields.Add s.Range("B2:B11"), 0, 2
    SortNow s: Note "yellow, red, then values down", Shown(s.Range("A1:E11")) & " " & s.Sort.SortFields.Count & Fault()
    Fill s: s.Sort.SortFields.Clear: Err.Clear
    s.Sort.SortFields.Add s.Range("D2:D11"), 0, 1
    s.Sort.SortFields.Add(s.Range("B2:B11"), 1, 1).SortOnValue.Color = RGB(255, 0, 0)
    s.Sort.SortFields.Add s.Range("B2:B11"), 0, 1
    SortNow s: Note "values, then red, then values", Shown(s.Range("A1:E11")) & Fault()
    Fill s: s.Sort.SortFields.Clear: Err.Clear
    s.Sort.SortFields.Add(s.Range("B2:B11"), 1, 2).SortOnValue.Color = RGB(255, 0, 0)
    s.Sort.SortFields.Add(s.Range("E2:E11"), 2, 1).SortOnValue.Color = RGB(255, 0, 0)
    SortNow s: Note "red fill last, red font first", Shown(s.Range("A1:E11")) & Fault()
    ' Texts as numbers.
    Texts s, "normal", 0, 1
    Texts s, "as numbers", 1, 1
    Texts s, "as numbers, down", 1, 2
    TextsOld s, "Range.Sort normal", 0
    TextsOld s, "Range.Sort as numbers", 1
End Sub

Private Sub Texts(s As Worksheet, what As String, how As Long, way As Long)
    On Error Resume Next
    FillTexts s: s.Sort.SortFields.Clear: Err.Clear
    s.Sort.SortFields.Add s.Range("H2:H16"), 0, way, , how
    s.Sort.SetRange s.Range("G1:H16"): s.Sort.Header = 1: s.Sort.MatchCase = False: s.Sort.Orientation = 1: s.Sort.SortMethod = 1: s.Sort.Apply
    Note "texts " & what, Shown(s.Range("G1:G16")) & Fault()
End Sub

Private Sub TextsOld(s As Worksheet, what As String, how As Long)
    On Error Resume Next
    FillTexts s: Err.Clear
    s.Range("G1:H16").Sort Key1:=s.Range("H1"), Order1:=1, Header:=1, DataOption1:=how
    Note "texts " & what, Shown(s.Range("G1:G16")) & Fault()
End Sub

Private Sub FillTexts(s As Worksheet)
    Dim v As Variant, i As Long
    v = Array("10", 9, "2", 100, "abc", "1e2", "$5", "50%", "1,000", " 7 ", True, "", "2025-03-15", "-3", "TRUE")
    s.Range("G1").Value = "t": s.Range("H1").Value = "value"
    s.Range("H2:H16").NumberFormat = "@"
    For i = 0 To 14
        s.Cells(i + 2, 7).Value = "t" & (i + 1)
        If VarType(v(i)) <> vbString Then s.Cells(i + 2, 8).NumberFormat = "General"
        If v(i) <> "" Then s.Cells(i + 2, 8).Value = v(i) Else s.Cells(i + 2, 8).ClearContents
    Next i
End Sub

Private Sub ByColor(s As Worksheet, what As String, column As String, kind As Long, way As Long, color As Long)
    On Error Resume Next
    Fill s: s.Sort.SortFields.Clear: Err.Clear
    If color < 0 Then
        s.Sort.SortFields.Add s.Range(column & "2:" & column & "11"), kind, way
    Else
        s.Sort.SortFields.Add(s.Range(column & "2:" & column & "11"), kind, way).SortOnValue.Color = color
    End If
    SortNow s
    Note what, Shown(s.Range("A1:E11")) & Fault()
End Sub

Private Sub SortNow(s As Worksheet)
    s.Sort.SetRange s.Range("A1:E11"): s.Sort.Header = 1: s.Sort.MatchCase = False: s.Sort.Orientation = 1: s.Sort.SortMethod = 1: s.Sort.Apply
End Sub

' Ten rows: labels, numbers with fills, dates, numbers with icons, texts with font colors.
Private Sub Fill(s As Worksheet)
    Dim i As Long, c As Object
    s.AutoFilterMode = False
    s.Cells.Clear
    s.Range("A1:E1").Value = Array("label", "number", "date", "icon", "text")
    For i = 1 To 10
        s.Cells(i + 1, 1).Value = "c" & i
        s.Cells(i + 1, 2).Value = Array(30, 10, 50, 20, 40, 70, 60, 90, 80, 25)(i - 1)
        s.Cells(i + 1, 4).Value = Array(1, 5, 9, 1, 5, 9, 1, 5, 9, 5)(i - 1)
        s.Cells(i + 1, 5).Value = "text" & (i Mod 3)
    Next i
    s.Range("D11").ClearContents
    s.Range("C2").Value = DateSerial(2024, 1, 10): s.Range("C3").Value = DateSerial(2024, 12, 31): s.Range("C4").Value = DateSerial(2025, 3, 1)
    s.Range("C5").Value = DateSerial(2025, 3, 15) + TimeSerial(13, 30, 0): s.Range("C6").Value = DateSerial(2025, 3, 15) + TimeSerial(13, 45, 10): s.Range("C7").Value = DateSerial(2025, 5, 5)
    s.Range("C8").Value = DateSerial(2025, 8, 20): s.Range("C10").Value = "word"
    s.Range("C11").Value = DateSerial(2023, 11, 2)
    s.Range("C2:C11").NumberFormat = "yyyy-mm-dd hh:mm:ss"
    s.Range("B2").Interior.Color = RGB(255, 0, 0): s.Range("B6").Interior.Color = RGB(255, 0, 0)
    s.Range("B3").Interior.Color = RGB(255, 255, 0): s.Range("B9").Interior.Color = RGB(255, 255, 0)
    s.Range("B5").Interior.ThemeColor = 5
    s.Range("B8").Interior.Color = RGB(255, 255, 255)
    Set c = s.Range("B2:B11").FormatConditions.Add(1, 3, "=70"): c.Interior.Color = RGB(0, 255, 0)
    s.Range("E3").Font.Color = RGB(255, 0, 0): s.Range("E7").Font.Color = RGB(255, 0, 0)
    s.Range("E5").Font.Color = RGB(0, 0, 0)
    Set c = s.Range("D2:D11").FormatConditions.AddIconSetCondition: c.IconSet = s.Parent.IconSets(1)
End Sub

Private Sub Keep(s As Worksheet, r As Range, what As String, field As Long, criterion As Variant, operator As Long)
    Dim f As Object, kind As String
    On Error Resume Next
    Err.Clear
    If IsEmpty(criterion) Then
        r.AutoFilter Field:=field, Operator:=operator
    Else
        r.AutoFilter Field:=field, Criteria1:=criterion, Operator:=operator
    End If
    ' What the days from today on show depends on the day.
    If operator = 11 And Not IsObject(criterion) Then If Val(criterion) >= 1 And Val(criterion) <= 16 Then Note what, "asked" & Fault() Else Note what, Shown(r) & Fault()
    If operator <> 11 Then Note what, Shown(r) & Fault()
    Err.Clear: Set f = s.AutoFilter.Filters(field): told = "": told = f.On & " " & f.Operator: Note what & ", operator", told & Fault()
    Err.Clear: told = "": told = f.Count: Note what & ", Count", told & Fault()
    Err.Clear: told = "": told = TypeName(f.Criteria1): kind = told: Note what & ", kind", told & Fault()
    If kind = "Interior" Or kind = "Font" Then
        Err.Clear: told = "": told = f.Criteria1.Color & " " & f.Criteria1.ColorIndex: Note what & ", color", told & Fault()
    ElseIf kind <> "" And kind <> "Icon" Then
        Err.Clear: told = "": told = f.Criteria1: Note what & ", criterion", told & Fault()
    End If
    s.AutoFilterMode = False
End Sub

Private Sub Dates(s As Worksheet, r As Range, what As String, parts As Variant)
    Dim f As Object
    On Error Resume Next
    Err.Clear: r.AutoFilter Field:=3, Operator:=7, Criteria2:=parts: Note what, Shown(r) & Fault()
    Err.Clear: Set f = s.AutoFilter.Filters(3): told = "": told = f.On & " " & f.Operator: Note what & ", operator", told & Fault()
    Err.Clear: told = "": told = TypeName(f.Criteria1): Note what & ", Criteria1", told & Fault()
    Err.Clear: told = "": told = TypeName(f.Criteria2): Note what & ", Criteria2", told & Fault()
    s.AutoFilterMode = False
End Sub

' The labels of the rows that show, in their order.
Private Function Shown(r As Range) As String
    Dim i As Long, all As String
    For i = 2 To r.Rows.Count
        If Not r.Rows(i).EntireRow.Hidden Then all = all & Mid(r.Cells(i, 1).Value, 2) & " "
    Next i
    Shown = all
End Function

Private Function Fault() As String
    If Err.Number <> 0 Then Fault = " error " & Err.Number & " " & Replace(Replace(Err.Description, vbCr, " "), vbLf, " "): Err.Clear
End Function

Private Sub Note(what As String, words As String)
    Print #n, what & vbTab & words
End Sub
