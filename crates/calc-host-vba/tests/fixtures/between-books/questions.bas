' What between-workbooks.ps1 asked Excel, once more in VBA: copies and cuts from one open workbook to another.
Private a As Object, z As Object, t As Object, Which As String, Out As String, Called As String, Taker As String

Private Sub Say(label As String, one As String, two As String)
    Dim s As String: s = Which & vbTab & label & vbTab & one & vbTab & two
    s = Replace(Replace(s, ThisWorkbook.Path & "\", ""), "[" & Called & "]", "[Source]")
    s = Replace(Replace(s, "[" & Taker & "]", "[Goal]"), Called & "!", "Source!")
    s = Replace(Replace(s, Taker & "!", "Goal!"), "name " & Called, "name Source")
    s = Replace(Replace(s, "name " & Taker, "name Goal"), "links " & Called, "links Source")
    s = Replace(s, "links " & Taker, "links Goal")
    If Left(two, 4) = "Book" Or InStr(two, ".xlsx") > 0 And InStr(one, "links ") = 1 Then s = Replace(Replace(s, vbTab & Called, vbTab & "Source"), vbTab & Taker, vbTab & "Goal")
    Out = Out & s & vbLf
End Sub

Private Function Shown(c As Object) As String
    Dim f As String, v As String, look As String
    f = c.Formula2
    v = CStr(c.Value2)
    look = "b1"
    If Not IsNull(c.Font.Bold) Then If Not c.Font.Bold Then look = "b0"
    look = look & " c" & c.Interior.Color & " n" & c.NumberFormat & " s" & c.Style.Name
    If f <> "" Or look <> "b0 c16777215 nGeneral sNormal" Then Shown = c.Address(False, False) & " {" & f & "} {" & v & "} {" & look & "}"
End Function

Private Sub Dump(label As String, book As Object)
    Dim w As Object, c As Object, m As Object, k As Object, h As Object, n As Object, all As String, s As String, i As Long, links As Variant
    For Each w In book.Worksheets
        all = ""
        For Each c In w.UsedRange.Cells
            s = Shown(c)
            If s <> "" Then If all = "" Then all = s Else all = all & " ; " & s
        Next
        Say label, book.Name & "!" & w.Name, all
        For Each m In w.Comments
            Say label, "note " & m.Parent.Address(False, False), m.Text
        Next
        For Each c In w.Range("A1:J14").Cells
            s = ""
            On Error Resume Next
            s = c.Validation.Type & " " & c.Validation.Formula1
            On Error GoTo 0
            If s <> "" Then Say label, "validation " & c.Address(False, False), s
        Next
        For i = 1 To w.Cells.FormatConditions.Count
            Set k = w.Cells.FormatConditions.Item(i)
            Say label, "condition " & k.AppliesTo.Address(False, False), k.Type & " " & k.Formula1
        Next
        For i = 1 To w.ListObjects.Count
            Say label, "table " & w.ListObjects(i).Name, w.ListObjects(i).Range.Address(False, False)
        Next
        For Each h In w.Hyperlinks
            Say label, "link " & h.Range.Address(False, False), h.Address & "|" & h.SubAddress
        Next
    Next
    For i = 1 To book.Names.Count
        Set n = book.Names.Item(i)
        Say label, "name " & book.Name & " " & n.Name, n.RefersTo
    Next
    links = book.LinkSources(1)
    If Not IsEmpty(links) Then Say label, "links " & book.Name, Join(links, "|")
End Sub

Private Sub Did(label As String)
    If Err.Number = 0 Then Say label, "done", "" Else Say label, "failed", Err.Number & " " & Err.Description
    Err.Clear
End Sub

Private Sub Begin(name As String)
    Dim d As Object, o As Object, r As Long, k As Object
    Which = name
    Set a = Workbooks.Add: Set d = a.Worksheets(1): d.Name = "Data"
    Set o = a.Worksheets.Add(, d): o.Name = "Other One"
    For r = 1 To 5: o.Cells(r, 1).Value2 = r * 10: Next
    a.Names.Add "Rate", "='Other One'!$A$1": a.Names.Add "Fixed", "=0.5": d.Names.Add "Mine", "=Data!$A$1"
    For r = 1 To 5: d.Cells(r, 1).Value2 = r: Next
    d.Range("F1").Value2 = 5
    d.Range("F2").Formula2 = "=F1*2": d.Range("F3").Formula2 = "=A1+1": d.Range("F4").Formula2 = "='Other One'!A2"
    d.Range("F5").Formula2 = "=SUM('Other One'!A1:A3)": d.Range("F6").Formula2 = "=Rate*2": d.Range("F7").Formula2 = "=Mine+Fixed"
    d.Range("F8").Formula2 = "=Data!A2": d.Range("F9").Formula2 = "=SUM(F1:F2)"
    d.Range("F11").Formula2 = "=INDIRECT(""A3"")": d.Range("F12").Formula2 = "=$A$4+A$5"
    d.Range("G9").Formula2 = "=VLOOKUP(20,'Other One'!$A$1:$A$5,1,FALSE)": d.Range("H9").Formula2 = "=Fixed"
    d.Range("G1").Value2 = "text": d.Range("G1").Characters(1, 2).Font.Bold = True
    d.Range("G2").Formula2 = "=SEQUENCE(2)": d.Range("G5:G6").FormulaArray = "=A1:A2*2"
    d.Range("F2").Font.Bold = True: d.Range("F2").Interior.Color = 65535: d.Range("F3").NumberFormat = "0.000"" kg""": d.Range("F4").Style = "Good"
    d.Range("G1").AddComment "A note": d.Hyperlinks.Add d.Range("H1"), "https://example.com/", , , "site"
    d.Range("H2").Validation.Add 3, 1, 1, "='Other One'!$A$1:$A$3": d.Range("H3").Validation.Add 3, 1, 1, "=$A$1:$A$3"
    d.Activate: d.Range("H4").Select
    Set k = d.Range("H4:H5").FormatConditions.Add(2, , "=H4>'Other One'!$A$1"): k.Interior.Color = 255
    d.Range("H6").Select
    Set k = d.Range("H6").FormatConditions.Add(2, , "=H6>$A$1"): k.Interior.Color = 255
    d.Range("H4").Value2 = 100
    d.Range("J1").Formula2 = "=F1+1": d.Range("J2").Formula2 = "=SUM(F1:F3)": d.Range("J3").Formula2 = "=SUM(F1:J1)": d.Range("J4").Formula2 = "=INDEX(F:F,2)": o.Range("C1").Formula2 = "=Data!F2"
    a.Names.Add "Taken", "=Data!$F$1": a.Names.Add "Part", "=Data!$F$1:$F$20"
    d.Columns(6).ColumnWidth = 22
    Set z = Workbooks.Add: Set t = z.Worksheets(1): t.Name = "Target"
    Called = a.Name: Taker = z.Name
End Sub

Private Sub Finish()
    Application.CutCopyMode = False
    On Error Resume Next
    a.Close False: z.Close False
End Sub

Private Sub PasteAt(label As String, place As String)
    On Error Resume Next
    t.Activate: t.Paste t.Range(place)
    Did label
End Sub

Private Sub Widths(label As String)
    Say "width", CStr(t.Columns(2).ColumnWidth), label
End Sub

Private Sub CopyCases()
    Begin "copy": a.Worksheets("Data").Range("F1:H12").Copy: PasteAt "paste", "B3": Dump "after", z: Widths "": Dump "source", a
    a.Worksheets("Other One").Range("A2").Value2 = 777: Dump "source changed", z
    Application.CutCopyMode = False
    a.Worksheets("Other One").Name = "Renamed": a.Worksheets("Renamed").Rows(1).Insert: Dump "source sheet renamed, row inserted", z
    a.SaveAs ThisWorkbook.Path & "\first.xlsx", 51: Called = a.Name: Dump "source saved", z
    z.SaveAs ThisWorkbook.Path & "\copy.xlsx", 51: Taker = z.Name: Dump "both saved", z
    a.Close False: Dump "source closed", z: Finish
    Begin "copy to saved": a.SaveAs ThisWorkbook.Path & "\second.xlsx", 51: Called = a.Name
    a.Worksheets("Data").Range("F1:H12").Copy: PasteAt "paste", "B3": Dump "after", z: Finish
    Dim w As Object
    Begin "copy where the names exist": z.Names.Add "Rate", "=7": z.Names.Add "Mine", "=8": Set w = z.Worksheets.Add(, t): w.Name = "Other One": w.Range("A2").Value2 = 5
    a.Worksheets("Data").Range("F1:H12").Copy: PasteAt "paste", "B3": Dump "after", z: Finish
End Sub

Private Sub Special(name As String, kind As Long)
    Begin "special " & name: a.Worksheets("Data").Range("F1:H12").Copy
    On Error Resume Next
    t.Range("B3").PasteSpecial kind
    Did "paste"
    On Error GoTo 0
    Dump "after", z: Widths "": Finish
End Sub

Private Sub SpecialCases()
    Special "values", -4163: Special "formulas", -4123: Special "formats", -4122: Special "notes", -4144: Special "validation", 6
    Special "no borders", 7: Special "widths", 8: Special "formulas and formats", 11: Special "values and formats", 12: Special "source theme", 13
    Begin "special transposed": a.Worksheets("Data").Range("F1:F4").Copy
    t.Range("B3").PasteSpecial -4104, -4142, False, True: Did "paste": Dump "after", z: Finish
    Begin "special add": t.Range("B3:B6").Value2 = 1000: a.Worksheets("Data").Range("F1:F4").Copy
    t.Range("B3").PasteSpecial -4104, 2: Did "paste": Dump "after", z: Finish
    Begin "link one": a.Worksheets("Data").Range("F2").Copy: t.Activate: t.Range("B3").Select: t.Paste , True: Did "paste": Dump "after", z: Finish
    Begin "link many": a.Worksheets("Data").Range("F1:G3").Copy: t.Activate: t.Range("B3").Select: t.Paste , True: Did "paste": Dump "after", z: Finish
End Sub

Private Sub CutTo(cells As String, label As String)
    On Error Resume Next
    a.Worksheets("Data").Range(cells).Cut t.Range("B3")
    Did label
End Sub

Private Sub CutCases()
    Begin "cut": CutTo "F1:H12", "cut": Dump "after", z: Dump "source", a: Widths CStr(a.Worksheets("Data").Columns(6).ColumnWidth): Finish
    Begin "cut one column": CutTo "F1:F3", "cut": Dump "after", z: Dump "source", a: Finish
    Begin "cut over cells that are read": t.Range("B3").Value2 = 9: t.Range("B4").Value2 = 8: t.Range("D1").Formula2 = "=B3*2": t.Range("D2").Formula2 = "=SUM(B3:B9)": z.Names.Add "Over", "=Target!$B$3"
    CutTo "F1:F2", "cut": Dump "after", z: Dump "source", a: Finish
    Begin "cut through the clipboard": a.Worksheets("Data").Range("F1:F3").Cut: PasteAt "paste", "B3": Dump "after", z: Dump "source", a
    Say "CutCopyMode", CStr(CLng(Application.CutCopyMode)), "": Finish
    Begin "cut back": CutTo "F1:F3", "cut": Out = Left(Out, InStrRev(Out, vbLf, Len(Out) - 1))
    On Error Resume Next
    t.Range("B3:B5").Cut a.Worksheets("Data").Range("F1"): Did "back"
    On Error GoTo 0
    Dump "after", z: Dump "source", a: Finish
End Sub

Private Sub TableCases()
    Dim o As Object, l As Object
    Begin "cut a table": Set o = a.Worksheets("Other One")
    o.Range("E1").Value2 = "Item": o.Range("F1").Value2 = "Price": o.Range("E2").Value2 = "x": o.Range("F2").Value2 = 3
    Set l = o.ListObjects.Add(1, o.Range("E1:F3"), , 1): l.Name = "Goods"
    o.Range("H1").Formula2 = "=SUM(Goods[Price])": o.Range("H2").Formula2 = "=Goods[[#Headers],[Item]]"
    o.Range("H1:H2").Copy: PasteAt "paste formulas on it", "H1": Dump "formulas", z
    o.Range("E1:F3").Copy: PasteAt "paste the table", "B3": Dump "after copy", z
    On Error Resume Next
    o.Range("E1:F3").Cut t.Range("B12"): Did "cut the table"
    On Error GoTo 0
    Dump "after", z: Dump "source", a: Finish
End Sub

Private Sub ColumnCases()
    Begin "whole column"
    On Error Resume Next
    a.Worksheets("Data").Columns(6).Copy t.Columns(2): Did "copy"
    Widths CStr(t.Range("B2").Formula2)
    a.Worksheets("Data").Columns(6).Cut t.Columns(4): Did "cut"
    Say "cut", CStr(t.Range("D2").Formula2), a.Worksheets("Data").Range("J1").Formula2 & " " & a.Worksheets("Data").Range("J4").Formula2
    Finish
End Sub

Public Function AskCopies() As String
    Out = "": Application.DisplayAlerts = False: CopyCases: AskCopies = Out
End Function
Public Function AskSpecials() As String
    Out = "": Application.DisplayAlerts = False: SpecialCases: AskSpecials = Out
End Function
Public Function AskCuts() As String
    Out = "": Application.DisplayAlerts = False: CutCases: AskCuts = Out
End Function
Public Function AskTables() As String
    Out = "": Application.DisplayAlerts = False: TableCases: ColumnCases: AskTables = Out
End Function

Private Sub TellLinks(s As Object, label As String)
    Dim h As Object, all As String
    For Each h In s.Hyperlinks
        If all <> "" Then all = all & " ; "
        all = all & h.Range.Address(False, False) & "=" & h.Address & "|" & h.SubAddress
    Next
    Out = Out & "hyperlinks" & vbTab & label & vbTab & all & vbLf
End Sub

Public Function AskLinks() As String
    Dim b As Object, s As Object, p As Variant
    Set b = Workbooks.Add
    Set s = b.Worksheets(1)
    s.Hyperlinks.Add s.Range("A1"), "https://example.com/a", , "tip", "one"
    s.Hyperlinks.Add s.Range("A2"), "https://example.com/b", , , "two"
    s.Range("B1").Value2 = "plain"
    s.Range("A1").Copy s.Range("D1"): TellLinks s, "copied to D1"
    s.Range("A1").Copy s.Range("D3:D5"): TellLinks s, "copied to D3:D5"
    s.Range("A1:B1").Copy s.Range("F1"): TellLinks s, "with a plain cell to F1"
    s.Range("B1").Copy s.Range("D1"): TellLinks s, "a plain cell on D1"
    s.Range("A2").Copy s.Range("D3"): TellLinks s, "another link on D3"
    For Each p In Array(-4163, -4123, -4122, 7, 11, 12, 13, 6, -4144)
        s.Range("A1").Copy
        s.Range("H1").PasteSpecial p
        TellLinks s, "special " & p & " on H1"
        s.Range("H1").Clear
        TellLinks s, "H1 cleared"
    Next
    For Each p In Array(-4163, -4123, -4122, 7, 11, 12)
        s.Range("B1").Copy
        s.Range("D4").PasteSpecial p
        TellLinks s, "special " & p & " of a plain cell on D4"
    Next
    s.Range("A1").AutoFill s.Range("A1:B1"), 1: TellLinks s, "fill handle over B1"
    s.Range("A2:A4").FillDown: TellLinks s, "fill down A2:A4"
    s.Range("A1").Cut s.Range("J1"): TellLinks s, "cut A1 to J1"
    s.Range("B9").Cut s.Range("A2"): TellLinks s, "an empty cell cut onto A2"
    b.Close False
    AskLinks = Out
End Function

Private Sub TellTables(b As Object, label As String)
    Dim w As Object, t As Object, c As Object, all As String, i As Long
    For Each w In b.Worksheets
        For i = 1 To w.ListObjects.Count
            Set t = w.ListObjects(i)
            If all <> "" Then all = all & " ; "
            all = all & w.Name & "!" & t.Name & "=" & t.Range.Address(False, False) & " style " & t.TableStyle.Name & " totals " & t.ShowTotals & " filter " & t.ShowAutoFilter
        Next
    Next
    Out = Out & "tables" & vbTab & label & vbTab & all & vbLf
    all = ""
    For Each w In b.Worksheets
        For Each c In w.UsedRange.Cells
            If c.HasFormula Then
                If all <> "" Then all = all & " ; "
                all = all & w.Name & "!" & c.Address(False, False) & " " & c.Formula2
            End If
        Next
    Next
    Out = Out & "tables" & vbTab & label & ", formulas" & vbTab & all & vbLf
End Sub

Public Function AskTableCopies() As String
    Dim b As Object, s As Object, o As Object, t As Object, r As Long
    Set b = Workbooks.Add
    Set s = b.Worksheets(1): s.Name = "Data"
    Set o = b.Worksheets.Add(, s): o.Name = "Other"
    s.Range("A1").Value2 = "Item": s.Range("B1").Value2 = "Price": s.Range("C1").Value2 = "Double"
    For r = 2 To 4
        s.Range("A" & r).Value2 = "x" & r
        s.Range("B" & r).Value2 = CDbl(r)
    Next
    Set t = s.ListObjects.Add(1, s.Range("A1:C4"), , 1)
    t.Name = "Goods"
    s.Range("C2").Formula2 = "=[@Price]*2"
    s.Range("C3").Formula2 = "=[@Price]*2"
    s.Range("C4").Formula2 = "=[@Price]*2"
    t.TableStyle = "TableStyleMedium4"
    t.ShowTotals = True
    s.Range("E1").Formula2 = "=SUM(Goods[Price])": TellTables b, "before"
    s.Range("A1:C5").Copy s.Range("H1"): TellTables b, "whole table with totals copied to H1"
    s.Range("A1:C4").Copy s.Range("L1"): TellTables b, "without the totals to L1"
    s.Range("A2:C4").Copy s.Range("P1"): TellTables b, "the rows only to P1"
    s.Range("A1:D6").Copy o.Range("A1"): TellTables b, "and cells around it to Other!A1"
    s.Range("A1:C5").Copy
    s.Range("T1").PasteSpecial -4163: TellTables b, "values to T1"
    s.Range("T8").PasteSpecial -4122: TellTables b, "formats to T8"
    s.Range("X1").PasteSpecial -4123: TellTables b, "formulas to X1"
    s.Columns(1).Resize(, 3).Copy o.Columns(8): TellTables b, "whole columns A:C to Other!H"
    s.Range("A1:C5").Cut o.Range("A20"): TellTables b, "cut to Other!A20"
    b.Close False
    AskTableCopies = Out
End Function

Private Sub TellBoth(a As Object, z As Object, label As String)
    Dim c As Object, all As String
    For Each c In z.Worksheets(1).Range("A1:A8").Cells
        all = all & c.Formula2 & "=" & c.Text & " ; "
    Next
    Out = Out & label & ": " & Replace(Replace(all, a.Name, "Source"), z.Name, "Goal") & "Rate " & Replace(z.Names("Rate").RefersTo, a.Name, "Source") & vbLf
End Sub

' Not asked in Excel: every kind of change in the source workbook, one after the other.
Public Function AskFollowing() As String
    Dim a As Object, z As Object, s As Object, o As Object, t As Object, r As Long
    Set a = Workbooks.Add
    Set z = Workbooks.Add
    Set s = a.Worksheets(1): s.Name = "Data"
    Set o = a.Worksheets.Add(, s): o.Name = "Other One"
    For r = 1 To 6
        s.Cells(r, 1).Value2 = r
        o.Cells(r, 2).Value2 = r * 10
    Next
    Set t = z.Worksheets(1)
    t.Range("A1").Formula2 = "=[" & a.Name & "]Data!A3"
    t.Range("A2").Formula2 = "=SUM([" & a.Name & "]Data!$A$2:$A$4)"
    t.Range("A3").Formula2 = "='[" & a.Name & "]Other One'!B3+A1"
    t.Range("A4").Formula2 = "=SUM([" & a.Name & "]Data!A:A)"
    z.Names.Add "Rate", "='[" & a.Name & "]Other One'!$B$2"
    t.Range("A5").Formula2 = "=Rate"
    TellBoth a, z, "before"
    s.Rows(1).Insert: TellBoth a, z, "row inserted"
    s.Rows(4).Delete: TellBoth a, z, "the read row deleted"
    s.Columns(1).Insert: TellBoth a, z, "column inserted"
    o.Name = "It's new": TellBoth a, z, "renamed"
    o.Range("B2").Cut o.Range("D5"): TellBoth a, z, "cell moved"
    o.Range("B3").Cut s.Range("F9"): TellBoth a, z, "cell moved to the other sheet"
    o.Range("D1:D2").Insert -4121: TellBoth a, z, "cells inserted"
    t.Range("A6").Formula2 = "=[" & a.Name & "]Data!B2": TellBoth a, z, "another formula"
    s.Rows(1).Insert: TellBoth a, z, "and one more row"
    a.Close False
    z.Close False
    AskFollowing = Out
End Function
