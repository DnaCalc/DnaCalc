//! What the PivotTable members of the object model answer and change, against Excel's own answers (dc-2y7n7.1):
//! `fixtures/pivot-answers/answers.tsv` holds what Excel 16.0.20625 says. The macros below ask in the same order as the
//! script that asked Excel, because the numbers of the caches and worksheets depend on what was made before.
use super::ordinary_macros::run_with;

const PARTS: &str = r#"
Private book As Object, data As Object, pt As Object, said As String, state As String, thing As String
Private Sub Say(ByVal what As String, ByVal member As String, ByVal answer As String)
 said = said & state & vbTab & what & vbTab & member & vbTab & answer & vbLf
End Sub
Private Function Told() As String
 Told = Trim("refused " & IIf(Err.Description Like "Application-defined*", "", Err.Description))
 Err.Clear
End Function
Private Function Words(ByVal v As Variant) As String
 Words = "-"
 If IsEmpty(v) Or IsNull(v) Then Exit Function
 Words = CStr(v)
End Function
' A member as PowerShell shows it: nothing, and what can't be read, is "-".
Private Function Got(ByVal owner As Object, ByVal member As String) As String
 Dim o As Object, v As Variant
 On Error Resume Next
 Got = "-"
 Select Case member
 Case "TableRange1", "TableRange2", "RowRange", "ColumnRange", "DataBodyRange", "DataLabelRange", "PageRange", "PageRangeCells", "LabelRange", "DataRange"
  Set o = CallByName(owner, member, vbGet)
  If Err.Number = 0 Then Got = o.Address(False, False)
 Case "DataPivotField", "CurrentPage", "TableStyle2"
  Set o = CallByName(owner, member, vbGet)
  If Err.Number = 0 Then Got = o.Name
  Err.Clear
 Case Else
  v = CallByName(owner, member, vbGet)
  If Err.Number = 0 Then Got = Words(v)
 End Select
 Err.Clear
End Function
Private Sub Members(ByVal what As String, ByVal owner As Object, ByVal names As String)
 Dim name
 For Each name In Split(names)
  Say what, name, Got(owner, name)
 Next
End Sub
Private Function Shown(ByVal t As Object) As String
 Dim c
 On Error Resume Next
 For Each c In t.TableRange2.Cells
  If c.Formula <> "" Then Shown = Shown & ";" & c.Address(False, False) & "=" & c.Text
 Next
 Shown = Mid(Shown, 2)
End Function
Private Sub Fields(ByVal names As String, ByVal gets As String)
 Dim name, i, v
 On Error Resume Next
 For Each name In Split(names)
  Members "field " & name, pt.PivotFields(name), gets
  For i = 1 To 12
   v = pt.PivotFields(name).Subtotals(i)
   If Err.Number <> 0 Then Say "field " & name, "Subtotals(" & i & ")", Told() Else Say "field " & name, "Subtotals(" & i & ")", CStr(v)
  Next
 Next
End Sub
Private Sub Lists()
 Dim l, c, i, text
 On Error Resume Next
 For Each l In Split("PivotFields RowFields ColumnFields PageFields DataFields VisibleFields HiddenFields")
  Set c = CallByName(pt, l, IIf(l = "PivotFields", vbMethod, vbGet))
  text = ""
  For i = 1 To c.Count
   text = text & " | " & c.Item(i).Name
  Next
  Say "list", l, c.Count & ": " & IIf(c.Count = 0, "-", Mid(text, 4))
 Next
 Say "table", "cells", Shown(pt)
End Sub
Private Function NewSheet(ByVal name As String) As Object
 Set NewSheet = book.Worksheets.Add(, book.Worksheets(book.Worksheets.Count))
 If name <> "" Then NewSheet.Name = name
End Function
Private Sub NewTable(ByVal name As String)
 Call NewSheet(name)
 Set pt = book.PivotCaches().Create(1, "Data!R1C1:R7C6", 8).CreatePivotTable(name & "!R5C1", "P" & name, , 8)
End Sub
Private Sub Way(ByVal label As String, ByVal source As Variant, ByVal place As Variant, Optional ByVal name As Variant)
 Dim t
 On Error Resume Next
 Set t = book.PivotCaches().Create(1, source).CreatePivotTable(place, name)
 If Err.Number <> 0 Then Say label, "", Told(): Exit Sub
 Select Case label
 Case "ranges": Say label, "", t.Name & " " & t.TableRange1.Address(False, False) & " " & t.SourceData
 Case "name in use": Say label, "", t.Name
 Case "place omitted": Say label, "", t.Parent.Name & " " & t.TableRange1.Address(False, False) & " sheets " & thing & " to " & book.Worksheets.Count
 Case Else: Say label, "", t.Name & " " & t.Parent.Name & "!" & t.TableRange1.Address(False, False) & " " & t.SourceData
 End Select
End Sub
' The answer of a step, and the cells after it. A step begins with the name that Excel's answers give it.
Private Sub Step(ByVal label As String, ByVal answer As Variant)
 If Err.Number <> 0 Then Say label, "answer", Told() Else Say label, "answer", Words(answer)
 If label <> "TableRange2.Clear" Then Say label, "cells", Shown(pt)
End Sub
Private Sub Filter(ByVal label As String, ByVal kind As Long, ByVal value As Variant, ByVal measured As Boolean)
 Dim f
 On Error Resume Next
 If measured Then
  Set f = pt.PivotFields("Region").PivotFilters.Add2(kind, pt.DataFields(1), value)
 Else
  Set f = pt.PivotFields("Region").PivotFilters.Add2(kind, , value)
 End If
 If Err.Number <> 0 Then
  Say label, "answer", Told()
 Else
  Say label, "answer", "type " & f.FilterType & " value " & f.Value1 & " active " & f.Active & " order " & f.Order
  If Err.Number <> 0 Then Say label, "answer", Told()
 End If
 Say label, "cells", Shown(pt)
 Say label, "Count", pt.PivotFields("Region").PivotFilters.Count
 If Err.Number <> 0 Then Say label, "Count", Told()
 pt.PivotFields("Region").ClearAllFilters
 If Err.Number <> 0 Then Say label, "clear", Told() Else Say label, "clear", "cleared"
End Sub
"#;

/// TABLE, FIELD, CACHE and ITEM stand for the members that Excel was asked for.
const CASES: &str = r#" On Error Resume Next
 Dim r0, c0, rows, cache, s, f, d, n
 Set book = Application.Workbooks.Add(): Set data = book.Worksheets(1): data.Name = "Data"
 rows = Array(Array("Region", "Product", "Year", "Amount", "Qty", "Note"), Array("East", "Nuts", 2024, 10, 1, "a"), Array("West", "Bolts", 2024, 20, 2, ""), Array("East", "Bolts", 2025, 30, 3, "b"), Array("North", "Nuts", 2025, 40, 4, "c"), Array("West", "Nuts", 2025, 50, 5, ""), Array("East", "Bolts", 2024, 60, 6, "d"))
 For r0 = 0 To 6: For c0 = 0 To 5
  If rows(r0)(c0) <> "" Then data.Cells(r0 + 1, c0 + 1).Value2 = rows(r0)(c0)
 Next: Next
 state = "caches": Say "none", "Count", book.PivotCaches().Count
 Set d = book.PivotCaches().Item(1): Say "none", "Item(1)", Told()
 Set cache = book.PivotCaches().Create(1, "Data!R1C1:R7C6", 8)
 Say "created, no table", "Count", book.PivotCaches().Count
 Members "created, no table", cache, "CACHE"
 Set s = book.Worksheets.Add(, data): s.Name = "Frame"
 Set pt = cache.CreatePivotTable("Frame!R5C1", "PFrame", , 8)
 Say "with a table", "Count", book.PivotCaches().Count
 Members "with a table", cache, "CACHE"
 state = "frame": Members "table", pt, "TABLE"
 Lists
 Fields "Region Amount", "FIELD"
 state = "caches": cache.CreatePivotTable "Frame!R40C1", "PSecond"
 Say "second table on the same object", "Count", book.PivotCaches().Count
 book.PivotCaches().Create(1, "Data!R1C1:R7C6").CreatePivotTable "Frame!R60C1", "PThird"
 Say "same source, another Create", "Count", book.PivotCaches().Count
 state = "create"
 For n = 1 To 7
  NewSheet "S" & n
 Next
 data.Activate
WAYS
 Way "ranges", data.Range("A1:F7"), NewSheet("").Range("A5")
 Way "name in use", data.Range("A1:F7"), NewSheet("").Range("A5"), "PFrame"
 Way "over another", data.Range("A1:F7"), book.Worksheets("Frame").Range("A5")
 thing = book.Worksheets.Count: data.Activate
 Way "place omitted", data.Range("A1:F7"), ""
 state = "steps": NewTable "Steps": Err.Clear
 r = Empty: Set f = pt.PivotFields("Region"): f.Orientation = 1: f.Position = 1: Step "Region to rows", r
STEPS
 state = "full": NewTable "Full"
 pt.PivotFields("Region").Orientation = 1: pt.PivotFields("Product").Orientation = 1: pt.PivotFields("Year").Orientation = 2: pt.PivotFields("Note").Orientation = 3
 pt.AddDataField pt.PivotFields("Amount"), "Total", -4157: pt.AddDataField pt.PivotFields("Qty"), , -4112
 Members "table", pt, "TABLE"
 Lists
 Fields "Region Product Year Note Amount Qty Total Values", "FIELD"
 For Each n In Split("ITEM")
  Members "item Region East", pt.PivotFields("Region").PivotItems("East"), n
  Members "item Year 2025", pt.PivotFields("Year").PivotItems("2025"), n
 Next
 state = "filters": NewTable "Filters"
 pt.PivotFields("Region").Orientation = 1: pt.AddDataField pt.PivotFields("Amount")
 Filter "caption equals", 15, "East", False
 Filter "caption contains", 21, "st", False
 Filter "value greater than", 9, 60, True
 Filter "top 1", 1, 1, True
 Filter "value filter without a value field", 9, 60, False
 state = "manual update": pt.ManualUpdate = True: pt.PivotFields("Product").Orientation = 1: Say "on", "", Shown(pt)
 pt.ManualUpdate = False: Say "off", "", Shown(pt)
 r = said"#;

/// Each way to write the records and the place, and Excel's name for it. All of them are refused, for the place in A1 form.
const WAYS: [(&str, &str, &str); 7] = [
    ("text A1", "Data!A1:F7", "S1!A5"),
    ("text A1 with quotes and dollars", "'Data'!$A$1:$F$7", "'S2'!$A$5"),
    ("text without a sheet, Data active", "A1:F7", "S3!A5"),
    ("wrong text", "Nowhere!A1:F7", "S4!A5"),
    ("header only", "Data!A1:F1", "S5!A5"),
    ("place without a sheet", "Data!A1:F7", "A5"),
    ("place of two cells", "Data!A1:F7", "S7!A5:B6"),
];

/// A step on the table: Excel's name for it, and what it does. `r = ` or `Set r = ` says what is answered.
const STEPS: &[(&str, &str)] = &[
    ("Product to rows, no position", r#"pt.PivotFields("Product").Orientation = 1"#),
    ("Product to position 1", r#"pt.PivotFields("Product").Position = 1"#),
    ("Product to position 5 of 2", r#"pt.PivotFields("Product").Position = 5"#),
    ("Product to position 0", r#"pt.PivotFields("Product").Position = 0"#),
    ("AddDataField Amount", r#"r = pt.AddDataField(pt.PivotFields("Amount"), "Sum of Amount", -4157).Name"#),
    ("AddDataField Qty with nothing else", r#"r = pt.AddDataField(pt.PivotFields("Qty")).Name"#),
    ("AddDataField Note with nothing else", r#"r = pt.AddDataField(pt.PivotFields("Note")).Name"#),
    ("AddDataField Amount again", r#"r = pt.AddDataField(pt.PivotFields("Amount")).Name"#),
    ("AddDataField Qty with a caption in use", r#"r = pt.AddDataField(pt.PivotFields("Qty"), "Sum of Amount").Name"#),
    ("AddDataField Qty with the name of a field", r#"r = pt.AddDataField(pt.PivotFields("Qty"), "Amount").Name"#),
    ("Year to columns", r#"pt.PivotFields("Year").Orientation = 2"#),
    ("Values to rows", "pt.DataPivotField.Orientation = 1"),
    ("Values to rows, position 1", "pt.DataPivotField.Position = 1"),
    ("Values hidden", "pt.DataPivotField.Orientation = 0"),
    ("Count of Note hidden", r#"pt.PivotFields("Count of Note").Orientation = 0"#),
    ("Amount hidden, which stands in the values twice", r#"pt.PivotFields("Amount").Orientation = 0"#),
    ("Sum of Qty to position 1", r#"pt.PivotFields("Sum of Qty").Position = 1"#),
    ("Sum of Qty as average", r#"pt.PivotFields("Sum of Qty").Function = -4106"#),
    ("caption of a value field that is a field", r#"pt.DataFields(1).Caption = "Qty""#),
    ("caption of a value field", r#"pt.DataFields(1).Caption = "Pieces""#),
    ("number format of a value field", r#"pt.DataFields(1).NumberFormat = "0.00""#),
    ("caption of a row field", r#"pt.PivotFields("Region").Caption = "Area""#),
    ("Name of a row field", r#"pt.PivotFields("Area").Name = "Zone""#),
    ("the field by its old name", r#"r = pt.PivotFields("Region").Name"#),
    ("Year to the filters", r#"pt.PivotFields("Year").Orientation = 3"#),
    ("Note to the filters, no position", r#"pt.PivotFields("Note").Orientation = 3"#),
    ("CurrentPage 2025 as text", r#"pt.PivotFields("Year").CurrentPage = "2025""#),
    ("CurrentPage 2024 as a number", r#"pt.PivotFields("Year").CurrentPage = 2024"#),
    ("CurrentPage of an item that is not there", r#"pt.PivotFields("Year").CurrentPage = "1999""#),
    ("CurrentPage (All)", r#"pt.PivotFields("Year").CurrentPage = "(All)""#),
    ("CurrentPage of a row field", r#"pt.PivotFields("Zone").CurrentPage = "East""#),
    ("ticks of a filter field without several items", r#"pt.PivotFields("Year").PivotItems("2025").Visible = False"#),
    ("several items", r#"pt.PivotFields("Year").EnableMultiplePageItems = True"#),
    ("ticks of a filter field with several items", r#"pt.PivotFields("Year").PivotItems("2025").Visible = False"#),
    ("ClearAllFilters of the field", r#"pt.PivotFields("Year").ClearAllFilters"#),
    ("hide East", r#"pt.PivotFields("Zone").PivotItems("East").Visible = False"#),
    ("hide West", r#"pt.PivotFields("Zone").PivotItems("West").Visible = False"#),
    ("hide the last item", r#"pt.PivotFields("Zone").PivotItems("North").Visible = False"#),
    ("ClearManualFilter", r#"pt.PivotFields("Zone").ClearManualFilter"#),
    ("AutoSort Zone down by its labels", r#"pt.PivotFields("Zone").AutoSort 2, "Zone""#),
    ("AutoSort Zone up by a value field", r#"pt.PivotFields("Zone").AutoSort 1, "Pieces""#),
    ("AutoSort by the source name of a value field", r#"pt.PivotFields("Zone").AutoSort 1, "Qty""#),
    ("AutoSort by nothing there", r#"pt.PivotFields("Zone").AutoSort 1, "Nothing""#),
    ("Position of an item while sorted", r#"pt.PivotFields("Zone").PivotItems("West").Position = 1"#),
    ("AutoSort manual", r#"pt.PivotFields("Zone").AutoSort -4135, "Zone""#),
    ("Position of an item", r#"pt.PivotFields("Zone").PivotItems("West").Position = 1"#),
    ("caption of an item", r#"pt.PivotFields("Zone").PivotItems("West").Caption = "Far west""#),
    ("Subtotals(1) of Product off", r#"pt.PivotFields("Product").Subtotals(1) = False"#),
    ("Subtotals of Product as an array", r#"pt.PivotFields("Product").Subtotals = Array(False, True, False, True, False, False, False, False, False, False, False, False)"#),
    ("LayoutForm tabular of Product", r#"pt.PivotFields("Product").LayoutForm = 0"#),
    ("LayoutCompactRow of Product back on", r#"pt.PivotFields("Product").LayoutCompactRow = True"#),
    ("LayoutBlankLine of Product", r#"pt.PivotFields("Product").LayoutBlankLine = True"#),
    ("RepeatLabels of Product", r#"pt.PivotFields("Product").RepeatLabels = True"#),
    ("RowAxisLayout outline", "pt.RowAxisLayout 2"),
    ("RepeatAllLabels on", "pt.RepeatAllLabels 2"),
    ("SubtotalLocation bottom", "pt.SubtotalLocation 2"),
    ("RowAxisLayout compact", "pt.RowAxisLayout 0"),
    ("ShowDetail of an item off", r#"pt.PivotFields("Product").PivotItems("Nuts").ShowDetail = False"#),
    ("ShowDetail of the field on", r#"pt.PivotFields("Product").ShowDetail = True"#),
    ("Calculation percent of total", "pt.DataFields(1).Calculation = 8"),
    ("Calculation difference from", r#"Set d = pt.DataFields(1): If Err.Number = 0 Then d.Calculation = 2: d.BaseField = "Product": d.BaseItem = "Nuts""#),
    ("Calculation none", "pt.DataFields(1).Calculation = -4143"),
    ("GrandTotalName", r#"pt.GrandTotalName = "All of it""#),
    ("CompactLayoutRowHeader", r#"pt.CompactLayoutRowHeader = "What""#),
    ("TableStyle2 of a name that is not there", r#"pt.TableStyle2 = "Nothing""#),
    ("TableStyle2", r#"pt.TableStyle2 = "PivotStyleDark3""#),
    ("TableStyle2 empty", r#"pt.TableStyle2 = """#),
    ("Name in use", r#"pt.Name = "PFrame""#),
    ("Name", r#"pt.Name = "Renamed""#),
    ("a field that is not there", r#"r = pt.PivotFields("Nothing").Name"#),
    ("a field by a number too high", "r = pt.PivotFields(99).Name"),
    ("an item that is not there", r#"r = pt.PivotFields("Zone").PivotItems("Nothing").Name"#),
    ("GetPivotData", r#"r = pt.GetPivotData("Pieces", "Product", "Nuts").Value"#),
    ("ClearAllFilters of the table", "pt.ClearAllFilters"),
    ("ClearTable", "pt.ClearTable"),
    ("AddFields rows and pages", r#"r = pt.AddFields("Region", "Year", "Product")"#),
    ("AddFields with arrays", r#"r = pt.AddFields(Array("Product", "Region"))"#),
    ("AddFields adds to the table", r#"r = pt.AddFields("Note", , , True)"#),
    ("TableRange2.Clear", r#"pt.TableRange2.Clear: r = book.Worksheets("Steps").PivotTables().Count"#),
];

/// Native-only: the macros run in the native backend.
#[test]
fn dc_2y7n7_1__pivot_members_answer_as_in_excel() {
    let excel: Vec<&str> = include_str!("fixtures/pivot-answers/answers.tsv").lines().skip(1).collect();
    let members = |what: &str, of: &str| -> String {
        let begin = format!("{what}\t{of}\t");
        excel.iter().filter_map(|line| line.strip_prefix(&begin)?.split('\t').next())
            .filter(|member| !["Count", "cells"].contains(member) && !member.starts_with("Subtotals(")).collect::<Vec<_>>().join(" ")
    };
    let ways: String = WAYS.iter().map(|(label, records, place)| format!(" Way \"{label}\", \"{records}\", \"{place}\"\n")).collect();
    let steps: String = STEPS.iter().map(|(label, code)| format!(" Err.Clear: r = Empty\n {code}\n Step \"{label}\", r\n")).collect();
    let cases = CASES.replace("CACHE", &members("caches", "with a table")).replace("TABLE", &members("full", "table"))
        .replace("FIELD", &members("full", "field Region")).replace("ITEM", &members("full", "item Region East"))
        .replace("WAYS", &ways).replace("STEPS", &steps);
    compare(&excel, &run_with(PARTS, &cases, calc_vba::Backend::Jit));
}

fn compare(excel: &[&str], said: &str) {
    let ours: Vec<&str> = said.lines().collect();
    let wrong: Vec<String> = (0..excel.len().max(ours.len()))
        .map(|line| (excel.get(line).copied().unwrap_or_default().trim_end(), ours.get(line).copied().unwrap_or_default().trim_end()))
        .filter(|(excel, ours)| excel != ours)
        .map(|(excel, ours)| format!("Excel: {excel}\nours:  {ours}"))
        .collect();
    assert!(wrong.is_empty(), "{} of {} answers differ:\n{}", wrong.len(), excel.len(), wrong.join("\n"));
}

/// The questions that the first answers left open.
const MORE_PARTS: &str = r#"
Private Sub Tell(ByVal what As String, ByVal member As String, ByVal answer As String)
 If Err.Number <> 0 Then answer = Told()
 Say what, member, answer
End Sub
Private Sub Texts(ByVal label As String, ByVal source As String, ByVal place As String)
 Dim made, t
 On Error Resume Next
 Set made = book.PivotCaches().Create(1, source): Tell label, "Create", "made, SourceData " & made.SourceData
 Set t = made.CreatePivotTable(place)
 If Err.Number <> 0 Then Say label, "CreatePivotTable", Told(): Exit Sub
 Tell label, "CreatePivotTable", t.Name & " " & t.TableRange1.Address(False, False) & " " & t.SourceData
End Sub
Private Function Places(ByVal f As Object) As String
 Dim i
 For i = 1 To f.PivotItems().Count
  Places = Places & " " & f.PivotItems(i).Name & "/" & f.PivotItems(i).Position
 Next
 Places = Mid(Places, 2)
End Function
Private Function Sorted(ByVal f As Object) As String
 Sorted = f.AutoSortOrder & " " & f.AutoSortField & " " & Places(f)
End Function
Private Function Style() As String
 If TypeName(pt.TableStyle2) = "String" Then Style = pt.TableStyle2 Else Style = pt.TableStyle2.Name
End Function
Private Sub Ranges(ByVal label As String, ByVal name As String, ByVal layout As Long, ByVal two As Boolean, ByVal down As Boolean)
 Dim g, n, i
 On Error Resume Next
 NewTable name
 pt.PivotFields("Product").Orientation = 1: pt.PivotFields("Region").Orientation = 1: pt.PivotFields("Year").Orientation = 2: pt.RowAxisLayout layout
 pt.AddDataField pt.PivotFields("Amount"): If two Then pt.AddDataField pt.PivotFields("Qty")
 If down Then pt.DataPivotField.Orientation = 1
 Say label, "cells", Shown(pt)
 For Each g In Split("TableRange1 RowRange ColumnRange DataBodyRange DataLabelRange")
  Say label, g, Got(pt, g)
 Next
 For Each n In Split("Product,Region,Year,Values,Sum of Amount", ",")
  For Each g In Split("LabelRange DataRange")
   Say label, n & " " & g, Got(pt.PivotFields(n), g)
   If Err.Number <> 0 Then Say label, n & " " & g, "-": Err.Clear
  Next
 Next
 For Each n In Split("Product Bolts,Region East,Year 2025", ",")
  i = Split(n)
  For Each g In Split("LabelRange DataRange")
   Say label, n & " " & g, Got(pt.PivotFields(i(0)).PivotItems(i(1)), g)
  Next
 Next
End Sub
Private Sub Selects(ByVal layout As Long)
 Dim what, mode
 On Error Resume Next
 NewTable "Select" & layout
 pt.PivotFields("Product").Orientation = 1: pt.PivotFields("Region").Orientation = 1: pt.PivotFields("Year").Orientation = 2: pt.RowAxisLayout layout
 pt.AddDataField pt.PivotFields("Amount"): pt.Parent.Activate
 Say "layout " & layout, "cells", Shown(pt)
 For Each what In Split("Product[All]|Region[All]|Product|Bolts|Region[East]|Bolts East|Year[2025]|'2025'|Product[All;Total]|Product[All;Data,Total]|'Row Grand Total'|'Column Grand Total'||'Sum of Amount'|Nowhere[All]", "|")
  For mode = 0 To 2
   pt.Parent.Range("Z1").Select: Err.Clear
   pt.PivotSelect what, mode, True
   If Err.Number <> 0 Then
    Say "layout " & layout & " " & what, "mode " & mode, "refused": Err.Clear
   Else
    Say "layout " & layout & " " & what, "mode " & mode, Selection.Address(False, False)
   End If
  Next
 Next
End Sub
"#;

const MORE_CASES: &str = r#" On Error Resume Next
 Dim r0, c0, rows, f, o, w, sum, several
 Set book = Application.Workbooks.Add(): Set data = book.Worksheets(1): data.Name = "Data"
 rows = Array(Array("Region", "Product", "Year", "Amount", "Qty", "Note"), Array("East", "Nuts", 2024, 10, 1, "a"), Array("West", "Bolts", 2024, 20, 2, ""), Array("East", "Bolts", 2025, 30, 3, "b"), Array("North", "Nuts", 2025, 40, 4, "c"), Array("West", "Nuts", 2025, 50, 5, ""), Array("East", "Bolts", 2024, 60, 6, "d"))
 For r0 = 0 To 6: For c0 = 0 To 5
  If rows(r0)(c0) <> "" Then data.Cells(r0 + 1, c0 + 1).Value2 = rows(r0)(c0)
 Next: Next
 For r0 = 1 To 4: NewSheet "Place" & r0: Next
 state = "text"
 Texts "source A1, place R1C1", "Data!A1:F7", "Place1!R5C1"
 Texts "source R1C1, place A1", "Data!R1C1:R7C6", "Place2!A5"
 Texts "both R1C1", "Data!R1C1:R7C6", "Place3!R5C1"
 Texts "both A1", "Data!A1:F7", "Place4!A5"
 state = "pages": NewTable "Pages": Err.Clear
 For Each f In Array("Region", "Product", "Year"): pt.PivotFields(f).Orientation = 3: Next
 Tell "as made", "", "order " & pt.PageFieldOrder & " wrap " & pt.PageFieldWrapCount & " " & Shown(pt)
 For o = 1 To 2: For w = 0 To 2
  pt.PageFieldOrder = o: pt.PageFieldWrapCount = w
  Tell "order " & o & " wrap " & w, "set", "order " & pt.PageFieldOrder & " wrap " & pt.PageFieldWrapCount
  Tell "order " & o & " wrap " & w, "cells", pt.TableRange2.Address(False, False) & " " & Shown(pt)
 Next: Next
 pt.PivotFields("Year").CurrentPage = "1999": Tell "CurrentPage of an absent item while (All)", "", pt.PivotFields("Year").CurrentPage.Name
 state = "style": NewTable "Style": pt.PivotFields("Region").Orientation = 1: pt.AddDataField pt.PivotFields("Amount")
 pt.TableStyle2 = "PivotStyleDark3": Tell "dark", "", Style()
 pt.TableStyle2 = "No such style": Tell "unknown name", "", Style()
 pt.TableStyle2 = "PivotStyleDark3": pt.TableStyle2 = "": Tell "dark again, then empty", "", Style()
 state = "clear": pt.TableStyle2 = "PivotStyleDark3": pt.ColumnGrand = False: pt.PivotFields("Region").Caption = "Area": pt.ClearTable
 thing = "": For f = 1 To 6: thing = thing & "," & pt.PivotFields(f).Name: Next
 Tell "ClearTable", "", Style() & " " & pt.TableRange1.Address(False, False) & " grand " & pt.ColumnGrand & " fields " & Mid(thing, 2)
 state = "sort": NewTable "Sorted": pt.PivotFields("Region").Orientation = 1: pt.AddDataField pt.PivotFields("Amount")
 Set f = pt.PivotFields("Region"): Err.Clear
 f.AutoSort 2, "Sum of Amount": Tell "descending by Sum of Amount", "", Sorted(f) & " " & Shown(pt)
 f.PivotItems("East").Position = 3: Tell "position of East while sorted", "", Sorted(f) & " " & Shown(pt)
 f.AutoSort 1, "Region": Tell "ascending by its own name", "", Sorted(f)
 f.AutoSort 2, "Nowhere": Tell "descending by a name that is not there", "", Sorted(f) & " " & Shown(pt)
 state = "two filters": Set sum = pt.DataFields(1): Err.Clear
 For Each several In Array(False, True)
  pt.AllowMultipleFilters = several: f.ClearAllFilters: f.PivotFilters.Add2 21, , "st"
  Tell "allowed " & several, "set", f.PivotFilters.Count
  Set o = f.PivotFilters.Add2(9, sum, 80): Tell "allowed " & several, "second", "type " & o.FilterType & " order " & o.Order
  Tell "allowed " & several, "after", f.PivotFilters.Count & ": " & f.PivotFilters(1).FilterType & "," & f.PivotFilters(2).FilterType & " " & Shown(pt)
 Next
 state = "ranges"
 Ranges "tabular, one value", "Shape5", 1, False, False
 Ranges "outline, one value", "Shape6", 2, False, False
 Ranges "compact, one value", "Shape7", 0, False, False
 Ranges "tabular, two values", "Shape8", 1, True, False
 Ranges "outline, two values in rows", "Shape9", 2, True, True
 Ranges "compact, two values in rows", "Shape10", 0, True, True
 Ranges "tabular, two values in rows", "Shape11", 1, True, True
 state = "select": Selects 0: Selects 1
 r = said"#;

/// Native-only: the macros run in the native backend.
#[test]
fn dc_2y7n7_1__the_open_questions_about_pivot_members() {
    let excel: Vec<&str> = include_str!("fixtures/pivot-answers/more.tsv").lines().skip(1).collect();
    compare(&excel, &run_with(&format!("{PARTS}{MORE_PARTS}"), MORE_CASES, calc_vba::Backend::Jit));
}
