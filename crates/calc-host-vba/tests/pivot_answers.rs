//! What the PivotTable members of the object model answer and change, against Excel's own answers (dc-2y7n7.1):
//! `fixtures/pivot-answers/answers.tsv` holds what Excel 16.0.20625 says. The macros below ask in the same order as the
//! script that asked Excel, because the numbers of the caches and worksheets depend on what was made before.
use super::ordinary_macros::{run_at, run_with};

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

/// Group and Ungroup (dc-2y7n7): each case has a workbook of its own.
const GROUP_PARTS: &str = r#"
Private book As Object, data As Object, pt As Object, two As Object, said As String, state As String, source As Variant
Private Sub Say(ByVal step As String, ByVal key As String, ByVal text As String)
 said = said & state & vbTab & step & vbTab & key & vbTab & text & vbLf
End Sub
Private Function Shown(ByVal t As Object) As String
 Dim c
 For Each c In t.TableRange2.Cells
  If c.Formula <> "" Then Shown = Shown & ";" & c.Address(False, False) & "=" & c.Text
 Next
 Shown = Mid(Shown, 2)
End Function
Private Function Fields(ByVal t As Object) As String
 Dim f, i, line As String, place As String, items As String, subtotal As String, parent As String, child As String
 On Error Resume Next
 For Each f In t.PivotFields()
  parent = "": child = "": place = "": items = "": subtotal = ""
  parent = f.ParentField.Name: child = f.ChildField.Name
  If f.Orientation <> 0 Then place = f.Position
  If f.Orientation >= 1 And f.Orientation <= 3 Then
   For i = 1 To f.PivotItems().Count
    items = items & "," & f.PivotItems(i).Name & IIf(f.PivotItems(i).Visible, "", "(hidden)")
   Next
   items = Mid(items, 2)
  End If
  If f.Orientation = 1 Or f.Orientation = 2 Then subtotal = CStr(f.Subtotals(1))
  line = "axis " & f.Orientation & " " & place & "|parent " & parent & "|child " & child & "|" & subtotal & "|sort " & f.AutoSortOrder & "|items " & items
  If line <> "axis 0 |parent |child ||sort -4135|items " Then Fields = Fields & " {" & f.Name & "|" & f.SourceName & "|" & line & "}"
 Next
 Fields = Mid(Fields, 2)
End Function
' After a step: what it said, and what the PivotTable shows.
Private Sub Done(ByVal step As String)
 If Err.Number = 0 Then Say step, "result", "ok" Else Say step, "result", "ERROR " & "800A03EC" & " " & Err.Description
 Err.Clear
 Say step, "cells", Shown(pt): Say step, "fields", Fields(pt)
 Err.Clear
End Sub
Private Sub Start(ByVal name As String, ByVal row As String, Optional ByVal place As String = "", Optional ByVal value As Variant)
 Dim r, k, heads
 If Not book Is Nothing Then book.Close False
 state = name: Set book = Application.Workbooks.Add(): Set data = book.Worksheets(1): data.Name = "Data"
 heads = Array("Date", "Time", "Region", "Whole", "Decimal", "Signed", "Amount")
 For k = 0 To 6: data.Cells(1, k + 1).Value2 = heads(k): Next
 For r = 0 To 8: For k = 0 To 6: data.Cells(r + 2, k + 1).Value2 = source(r)(k): Next: Next
 data.Range("A2:A20").NumberFormat = "yyyy/mm/dd": data.Range("B2:B20").NumberFormat = "yyyy/mm/dd hh:mm:ss"
 If place <> "" Then data.Range(place).Value2 = value
 book.Worksheets.Add().Name = "P"
 Set pt = book.PivotCaches().Create(1, "Data!R1C1:R10C7", 8).CreatePivotTable("P!R5C1", "Pivot")
 pt.RowAxisLayout 1
 If row <> "" Then pt.PivotFields(row).Orientation = 1
 At("A:Z").ColumnWidth = 30: Err.Clear
 pt.AddDataField pt.PivotFields("Amount")
End Sub
Private Function At(ByVal address As String) As Object
 Set At = book.Worksheets("P").Range(address)
End Function
' The first cells of a column that show these texts.
Private Function Labels(ByVal address As String, ByVal texts As String) As Object
 Dim c, found, wanted
 wanted = Split(texts, ",")
 For Each c In At(address).Cells
  If c.Text = wanted(0) Or c.Text = wanted(UBound(wanted)) Then
   found = found + 1
   If found = 1 Then Set Labels = c Else If found = 2 Then Set Labels = Application.Union(Labels, c)
  End If
  If found > UBound(wanted) Then Exit Function
 Next
End Function
Private Function Periods(ByVal text As String) As Variant
 Dim all, i, chosen(0 To 6) As Variant
 all = Split("seconds minutes hours days months quarters years")
 For i = 0 To 6: chosen(i) = InStr(" " & text & " ", " " & all(i) & " ") > 0: Next
 Periods = chosen
End Function
"#;

const GROUP_CASES: &str = r#" Dim c, n, k
 source = Array( _
  Array(45250#, 45250.25, "East", 5#, 0.5, -7#, 10#), Array(45258#, 45250.75, "West", 12#, 1.25, -3#, 20#), Array(45292#, 45251.5, "North", 19#, 2#, 0#, 30#), _
  Array(45350#, 45251.520833333336, "South", 20#, 2.75, 4#, 40#), Array(45351#, 45251.52094907407, "East", 33#, 3.1, 11#, 50#), Array(45400#, 45252#, "West", 47#, 4.6, 15#, 60#), _
  Array(45500#, 45280.999988425926, "North", 50#, 5#, 20#, 70#), Array(45657#, 45300#, "East", 58#, 6.4, 26#, 80#), Array(45658#, 45660.375, "Center", 100#, 7.9, 40#, 90#))
 On Error Resume Next
 For Each c In Array(Array("Whole", True, True, 10#), Array("Whole", 0#, 100#, 10#), Array("Whole", 0#, 95#, 10#), Array("Whole", 10#, 50#, 10#), Array("Whole", 10#, 49#, 20#), Array("Whole", True, 60#, 25#), _
   Array("Whole", 0#, True, 25#), Array("Whole", True, True, 7.5), Array("Whole", 200#, 300#, 10#), Array("Whole", 50#, 10#, 10#), Array("Whole", True, True, 0#), Array("Whole", True, True, -5#), Array("Whole", 0#, 1000#, 1000#), _
   Array("Decimal", True, True, 1#), Array("Decimal", 0#, 8#, 0.5), Array("Decimal", 0#, 8#, 2#), Array("Decimal", 0.5, 7.9, 1#), Array("Signed", True, True, 10#), Array("Signed", -10#, 40#, 10#))
  n = n + 1: Start "number-" & Format(n, "00"), c(0)
  At("A7").Group c(1), c(2), c(3): Done "grouped"
  If n = 1 Or n = 4 Then At("A7").Ungroup: Done "ungrouped"
 Next
 Start "number-default", "Whole": At("A7").Group True, True: Done "grouped"
 Start "number-nothing", "Whole": At("A7").Group: Done "grouped"
 Start "number-two-cells", "Whole": At("A7:A8").Group: Done "grouped"
 For Each c In Array(Array("Date", "days", 1#), Array("Date", "days", 7#), Array("Date", "days", 30#), Array("Date", "months", 1#), Array("Date", "quarters", 1#), Array("Date", "years", 1#), Array("Date", "months years", 1#), Array("Date", "quarters years", 1#), _
   Array("Date", "months quarters years", 1#), Array("Date", "days months", 1#), Array("Date", "days months quarters years", 1#), Array("Date", "hours", 1#), Array("Date", "", 1#), Array("Date", "months", 3#), _
   Array("Time", "seconds", 1#), Array("Time", "minutes", 1#), Array("Time", "hours", 1#), Array("Time", "hours days", 1#), Array("Time", "seconds minutes hours days months quarters years", 1#), Array("Time", "days", 7#), Array("Time", "months years", 1#))
  Start LCase(c(0)) & "-" & Replace(c(1), " ", "-") & "-" & CInt(c(2)), c(0)
  At("A7").Group True, True, c(2), Periods(c(1)): Done "grouped"
  If c(1) = "months" Or c(1) = "months quarters years" Then At("A7").Ungroup: Done "ungrouped"
  If c(1) = "months years" Then At("B7").Group True, True, 1#, Periods("quarters"): Done "grouped-again"
 Next
 n = 0
 For Each c In Array(Array("months years", 45292#, 45657#, 1#), Array("months", 45300#, 45500#, 1#), Array("years", 45292#, 45500#, 1#), Array("quarters", 45300#, True, 1#), Array("days", 45300#, 45500#, 1#), Array("days", 45245#, 45660#, 7#), Array("days", 45300#, 45500#, 10#), Array("days", True, 45500#, 7#), Array("months", 45500#, 45300#, 1#))
  n = n + 1: Start "bounds-" & n, "Date": At("A7").Group c(1), c(2), c(3), Periods(c(0)): Done "grouped"
 Next
 Start "date-nothing", "Date": At("A7").Group: Done "grouped"
 Start "date-autogroup", "Date": pt.PivotFields("Date").AutoGroup: Done "grouped"
 Start "time-autogroup", "Time": pt.PivotFields("Time").AutoGroup: Done "grouped"
 Start "number-autogroup", "Whole": pt.PivotFields("Whole").AutoGroup: Done "grouped"
 For Each c In Array(Array("empty", Empty), Array("text", "soon"), Array("logical", True))
  Start "date-with-" & c(0), "Date", "A4", c(1): At("A7").Group True, True, 1#, Periods("months"): Done "grouped"
  Start "number-with-" & c(0), "Whole", "D4", c(1): At("A7").Group True, True, 10#: Done "grouped"
 Next
 Start "items", "Region"
 At("A6").Group: Done "one"
 At("A7:A8").Group: Done "two"
 Labels("B6:B20", "South,West").Group: Done "second-group"
 Labels("A6:A20", "Group1,Group2").Group: Done "group-of-groups"
 pt.PivotFields("Region2").PivotItems("Group1").Caption = "Both": Done "caption"
 Labels("A6:A20", "Group3").Ungroup: Done "ungroup-outer"
 Labels("A6:A20", "Both").Ungroup: Done "ungroup-one"
 Labels("A6:A20", "Group2").Ungroup: Done "ungroup-last"
 Start "items-apart", "Region": At("A6,A8,A10").Group: Done "grouped"
 Start "items-numbers", "Whole": At("A6:A8").Group: Done "grouped"
 Start "items-total", "Region": At("A10:A11").Group: Done "grouped"
 Start "items-values", "Region": At("B6:B7").Group: Done "grouped"
 Start "items-column", "": pt.PivotFields("Region").Orientation = 2: At("A6:B6").Group: Done "grouped"
 Start "items-compact", "Region": pt.RowAxisLayout 0: At("A6:A7").Group: Done "grouped": pt.PivotFields("Date").Orientation = 2: Done "date-too"
 Start "items-two-fields", "Region": pt.PivotFields("Date").Orientation = 1: At("B6").Group True, True, 1#, Periods("years"): Done "dates"
 Labels("A6:A40", "East,West").Group: Done "regions"
 Start "items-inner", "Date": pt.PivotFields("Region").Orientation = 1: At("B6:B7").Group: Done "grouped"
 Start "after-sort", "Region": pt.PivotFields("Region").AutoSort 2, "Sum of Amount": At("A6:A7").Group: Done "grouped"
 Start "after-hidden", "Region": pt.PivotFields("Region").PivotItems("North").Visible = False: At("A6:A7").Group: Done "grouped"
 Start "after-hidden-date", "Date": pt.PivotFields("Date").PivotItems(2).Visible = False: At("A7").Group True, True, 1#, Periods("months years"): Done "grouped"
 Start "shared", "Date": Set two = pt.PivotCache().CreatePivotTable("P!R5C10", "Second"): two.PivotFields("Date").Orientation = 1: two.PivotFields("Region").Orientation = 2: two.AddDataField two.PivotFields("Amount")
 At("A7").Group True, True, 1#, Periods("months years"): Done "grouped"
 Say "grouped", "second cells", Shown(two): Say "grouped", "second fields", Fields(two): Say "grouped", "caches", book.PivotCaches().Count
 For n = 1 To 6
  Start "refresh-" & Split("auto-months-years fixed-months-years auto-days-7 auto-number fixed-number items")(n - 1), Split("Date Date Date Whole Whole Region")(n - 1)
  Select Case n
  Case 1: At("A7").Group True, True, 1#, Periods("months years")
  Case 2: At("A7").Group 45200#, 45700#, 1#, Periods("months years")
  Case 3: At("A7").Group True, True, 7#, Periods("days")
  Case 4: At("A7").Group True, True, 10#
  Case 5: At("A7").Group 0#, 100#, 10#
  Case 6: At("A7:A8").Group
  End Select
  Done "grouped"
  data.Range("A10").Value2 = 46500#: data.Range("B10").Value2 = 46500.5: data.Range("C10").Value2 = "Island": data.Range("D10").Value2 = 230#: data.Range("A2").Value2 = 44000#: data.Range("D2").Value2 = -20#
  pt.PivotCache().Refresh: Done "refreshed"
 Next
 Start "apart", "Date": At("A7").Group True, True, 1#, Periods("months years"): Done "grouped": Say "grouped", "the field of years", "Years (Date)"
 pt.PivotFields("Years (Date)").Orientation = 2: Done "years-to-columns"
 pt.PivotFields("Date").PivotItems("Feb").Visible = False: Done "hide-a-month"
 pt.PivotFields("Date").AutoSort 2, "Date": Done "descending"
 pt.PivotFields("Years (Date)").Orientation = 0: Done "years-away"
 At("A7").Ungroup: Done "ungrouped"
 Start "items-column-right-cells", "": pt.PivotFields("Region").Orientation = 2: At("B6:C6").Group: Done "grouped"
 Start "items-inner-two-items", "Date": pt.PivotFields("Region").Orientation = 1: Labels("B6:B40", "East,West").Group: Done "grouped"
 Start "apart-months", "Date": At("A7").Group True, True, 1#, Periods("months years"): Done "grouped"
 pt.PivotFields("Months (Date)").PivotItems("Feb").Visible = False: Done "hide-a-month"
 pt.PivotFields("Months (Date)").AutoSort 2, "Months (Date)": Done "descending"
 pt.PivotFields("Months (Date)").AutoSort 1, "Sum of Amount": Done "by-value"
 pt.PivotFields("Years (Date)").Orientation = 2: Done "years-to-columns"
 pt.PivotFields("Years (Date)").Orientation = 0: Done "years-away"
 At("A7").Ungroup: Done "ungrouped"
 r = said"#;

/// Native-only: the macros run in the native backend.
#[test]
fn dc_2y7n7__pivot_groups_are_the_same_as_in_excel() {
    let excel: Vec<&str> = include_str!("fixtures/pivot-answers/groups.tsv").lines().skip(1).collect();
    let locale = calc_func::locale::format_profile(calc_func::locale::LocaleId::EnZa).with_separators(".", ",");
    compare(&excel, &run_at(locale, GROUP_PARTS, GROUP_CASES, calc_vba::Backend::Jit));
}

/// Show Values As together with a sort by the same value: the plain totals decide the order, except where a value is
/// compared with the item before.
const SORTED_SHOWS: &str = r#" Dim book, data, pt, f, v, c, shape, way, base, order, n, r2, k, rows, line, out
 Set book = Application.Workbooks.Add(): Set data = book.Worksheets(1): data.Name = "Data"
 rows = Array("Region,Product,Year,Amount", "East,Nuts,2024,10", "East,Bolts,2024,35", "East,Pins,2024,20", "East,Nuts,2025,60", "East,Pins,2025,5", "West,Nuts,2024,50", "West,Bolts,2024,15", "West,Bolts,2025,90", "West,Rings,2025,40", "North,Pins,2024,25", "North,Bolts,2025,8", "North,Nuts,2025,70")
 data.Range("C1:C13").NumberFormat = "@"
 For r2 = 0 To 12: For k = 0 To 3
  If r2 > 0 And k = 3 Then data.Cells(r2 + 1, 4).Value2 = CDbl(Split(rows(r2), ",")(3)) Else data.Cells(r2 + 1, k + 1).Value2 = Split(rows(r2), ",")(k)
 Next: Next
 For Each shape In Array("one", "two"): For Each way In Array(0, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15): For Each base In Array("Product", "Region"): For Each order In Array(1, 2)
  If Not (base = "Region" And (shape = "one" Or way = 0 Or (way >= 6 And way <= 11))) Then
   n = n + 1: book.Worksheets.Add().Name = "Case" & n
   Set pt = book.PivotCaches().Create(1, "Data!R1C1:R13C4", 8).CreatePivotTable("Case" & n & "!R3C1", "P" & n): pt.RowAxisLayout 1
   If shape = "two" Then pt.PivotFields("Region").Orientation = 1
   pt.PivotFields("Product").Orientation = 1: pt.PivotFields("Year").Orientation = 2
   Set v = pt.AddDataField(pt.PivotFields("Amount"), "Total")
   If way <> 0 Then v.Calculation = way
   If (way >= 2 And way <= 5) Or way >= 12 Then v.BaseField = base
   If way >= 2 And way <= 4 Then v.BaseItem = "(previous)"
   pt.PivotFields("Product").AutoSort order, "Total"
   ' Excel makes the columns as wide as their numbers.
   book.Worksheets("Case" & n).Range("A:E").ColumnWidth = 30: line = ""
   For Each c In pt.TableRange2.Cells
    If Not IsEmpty(c.Value2) Then
     If IsError(c.Value2) Then line = line & ";" & c.Address(False, False) & "=" & c.Text & "|" & (CLng(c.Value2) - 2146828288#) Else line = line & ";" & c.Address(False, False) & "=" & c.Text & "|" & c.Value2
    End If
   Next
   out = out & shape & vbTab & "calculation " & way & vbTab & "base " & base & vbTab & "order " & order & vbTab & Mid(line, 2) & vbLf
  End If
 Next: Next: Next: Next
 r = out"#;

/// Native-only: the macros run in the native backend.
#[test]
fn dc_2y7n7__shown_calculations_follow_a_sort_by_their_values_as_in_excel() {
    let excel: Vec<&str> = include_str!("fixtures/pivot-answers/show-sort.tsv").lines().skip(1).collect();
    // The answers were written by PowerShell, which writes 0.05 where a macro writes 5E-02.
    let plain = |line: &str| line.split(';').map(|cell| match cell.rsplit_once('|').map(|(text, value)| (text, value.parse::<f64>())) {
        Some((text, Ok(value))) => format!("{text}|{value}"),
        _ => cell.to_owned(),
    }).collect::<Vec<_>>().join(";");
    let excel: Vec<String> = excel.into_iter().map(plain).collect();
    let ours: Vec<String> = run_at(None, "", SORTED_SHOWS, calc_vba::Backend::Jit).lines().map(plain).collect();
    compare(&excel.iter().map(String::as_str).collect::<Vec<_>>(), &ours.join("\n"));
}

/// One of several value fields by its name: Region down, Year and the values across, the grand totals in F and G.
const VALUE_NAMES: &str = r#" Dim data, pt, rows, i, k, name, how, line
 Set data = Application.Workbooks.Add().Worksheets(1): data.Name = "Data"
 rows = Array("Region,Year,Amount,Quantity", "East,2024,1,2", "North,2024,3,4", "South,2024,5,6", "East,2025,7,8", "North,2025,9,10", "South,2025,11,12")
 data.Range("B1:B7").NumberFormat = "@"
 For i = 0 To 6: For k = 0 To 3
  If i > 0 And k > 1 Then data.Cells(i + 1, k + 1).Value2 = CDbl(Split(rows(i), ",")(k)) Else data.Cells(i + 1, k + 1).Value2 = Split(rows(i), ",")(k)
 Next: Next
 data.Parent.Worksheets.Add().Name = "P"
 Set pt = data.Parent.PivotCaches().Create(1, "Data!R1C1:R7C4", 8).CreatePivotTable("P!R3C1", "Pivot")
 pt.PivotFields("Region").Orientation = 1: pt.PivotFields("Year").Orientation = 2
 pt.AddDataField pt.PivotFields("Quantity"), "Sum of Quantity": pt.AddDataField pt.PivotFields("Amount"), "Sum of Amount"
 On Error Resume Next
 r = pt.TableRange1.Address(False, False)
 For Each name In Array("Sum of Amount", "'Sum of Amount'", "Values['Sum of Amount']", "Year[All]", "Year", "Year['2024']", "'Sum of Quantity' Year['2024']", "Data['Sum of Amount']")
  line = name
  For Each how In Array(0, 1, 2)
   data.Parent.Worksheets("P").Range("J1").Select: Err.Clear
   pt.PivotSelect name, how, True
   If Err.Number = 0 Then line = line & " / " & Selection.Address(False, False) Else line = line & " / " & Left(Err.Description, 30)
  Next
  r = r & vbLf & line
 Next"#;

/// Native-only: the macros run in the native backend.
#[test]
fn dc_2y7n7_1__a_name_selects_one_of_several_value_fields() {
    // Excel 16.0.20729, 25 December 2026.
    let excel = "A3:G9
Sum of Amount / C5:C9,E5:E9,G6:G9 / C5,E5 / C6:C9,E6:E9,G6:G9
'Sum of Amount' / C5:C9,E5:E9,G6:G9 / C5,E5 / C6:C9,E6:E9,G6:G9
Values['Sum of Amount'] / C5:C9,E5:E9,G6:G9 / C5,E5 / C6:C9,E6:E9,G6:G9
Year[All] / B4:E4,B6:E9 / B4:E4 / B6:E9
Year / B4:E4,B6:E9 / B4:E4 / B6:E9
Year['2024'] / B4:C4,B6:C9 / B4:C4 / B6:C9
'Sum of Quantity' Year['2024'] / B5:B9 / B5 / B6:B9
Data['Sum of Amount'] / An item name cannot be found.  / An item name cannot be found.  / An item name cannot be found. ";
    compare(&excel.lines().collect::<Vec<_>>(), &run_at(None, "", VALUE_NAMES, calc_vba::Backend::Jit));
}

/// VisibleItems and HiddenItems (dc-2y7n7.1): the lists, an item by its name, and a list that a macro goes through.
const ITEM_LISTS: &str = r#" Dim f, i, text
 Set book = Application.Workbooks.Add(): Set data = book.Worksheets(1): data.Name = "Data"
 data.Range("A1:B1").Value = Array("Region", "Amount")
 For i = 1 To 4
  data.Cells(i + 1, 1).Value = Array("East", "North", "South", "West")(i - 1): data.Cells(i + 1, 2).Value = i
 Next
 Call NewSheet("Out")
 Set pt = book.PivotCaches().Create(1, "Data!R1C1:R5C2", 8).CreatePivotTable("Out!R5C1", "P", , 8)
 Set f = pt.PivotFields("Region"): f.Orientation = 1
 said = f.VisibleItems.Count & " " & f.HiddenItems.Count
 f.PivotItems("North").Visible = False: f.PivotItems("West").Visible = False
 For Each i In f.VisibleItems: text = text & " " & i.Name: Next
 text = text & " /"
 For Each i In f.HiddenItems: text = text & " " & i.Name: Next
 said = said & text & " / " & f.HiddenItems(2).Name & " " & f.HiddenItems("north").Name & " " & f.VisibleItems(2).Position & " " & f.HiddenItems.Parent.Name
 On Error Resume Next
 text = f.HiddenItems("East").Name
 r = said & " / " & Err.Description"#;

/// Native-only: the macros run in the native backend.
#[test]
fn dc_2y7n7_1__a_field_lists_the_items_that_show_and_those_that_do_not() {
    let expected = "4 0 East South / North West / West North 2 Region / Unable to get the HiddenItems property of the PivotField class";
    assert_eq!(run_at(None, PARTS, ITEM_LISTS, calc_vba::Backend::Jit), expected);
}

/// Excel's answers about lists of items and calculated fields, asked as its own script did.
const CALCULATED_PARTS: &str = r#"
Private Type Real
 v As Double
End Type
Private Type Halves
 low As Long
 high As Long
End Type
Private Function Failed() As String
 If Err.Number = 9 Then Failed = "refused index" Else Failed = Told()
 Err.Clear
End Function
Private Function Bits(ByVal v As Double) As String
 Dim r As Real, h As Halves
 r.v = v
 LSet h = r
 Bits = Right("0000000" & Hex(h.high), 8) & Right("0000000" & Hex(h.low), 8)
End Function
Private Function Listed(ByVal l As Object) As String
 Dim i
 For i = 1 To l.Count
  Listed = Listed & "," & l.Item(i).Name
 Next
 Listed = l.Count & ": " & Mid(Listed, 2)
End Function
Private Sub Done(ByVal step As String, Optional ByVal answer As String = "")
 If Err.Number <> 0 Then Say step, "result", Failed() Else Say step, "result", Trim("ok " & answer)
 pt.TableRange2.EntireColumn.ColumnWidth = 30
 Say step, "cells", Shown(pt)
 Say step, "calculated", Listed(pt.CalculatedFields())
End Sub
Private Function One(ByVal owner As Object, ByVal member As String) As String
 Dim v
 On Error Resume Next
 v = CallByName(owner, member, vbGet)
 If Err.Number <> 0 Then One = "null" Else One = CStr(v)
 Err.Clear
End Function
Private Sub Facts(ByVal step As String, ByVal field As String)
 Dim f, m
 On Error Resume Next
 Set f = pt.PivotFields(field)
 If Err.Number <> 0 Then Say step, "field " & field, Failed(): Exit Sub
 For Each m In Split("Name SourceName Caption Formula StandardFormula IsCalculated DataType Orientation NumberFormat Function")
  Say step, "field " & field & " " & m, One(f, m)
 Next
End Sub
Private Sub Items(ByVal step As String, ByVal field As String)
 Say step, field & " PivotItems", Listed(pt.PivotFields(field).PivotItems())
 Say step, field & " VisibleItems", Listed(pt.PivotFields(field).VisibleItems)
 Say step, field & " HiddenItems", Listed(pt.PivotFields(field).HiddenItems)
End Sub
Private Sub Start(ByVal name As String, ByVal rows As String)
 Dim i, k, cells
 Set book = Application.Workbooks.Add(): Set data = book.Worksheets(1): data.Name = "Data": state = name
 rows = "Region,Product,Quarter,Amount,Qty,Net Cost;" & rows
 For i = 0 To UBound(Split(rows, ";"))
  cells = Split(Split(rows, ";")(i), ",")
  For k = 0 To 5
   If cells(k) Like "[0-9]*" Then data.Cells(i + 1, k + 1).Value2 = CDbl(cells(k)) Else If cells(k) = "True" Then data.Cells(i + 1, k + 1).Value2 = True Else If cells(k) <> "" Then data.Cells(i + 1, k + 1).Value2 = cells(k)
  Next
 Next
 NewSheet "Out"
 Set pt = book.PivotCaches().Create(1, "Data!R1C1:R" & i & "C6", 8).CreatePivotTable("Out!R5C1", "PTest", , 8)
End Sub
Private Sub AddValue(ByVal field As String)
 pt.AddDataField pt.PivotFields(field)
End Sub
Private Sub AddField(ByVal name As String, ByVal formula As String)
 pt.CalculatedFields().Add name, formula, True
End Sub
Private Sub AddBoth(ByVal name As String, ByVal formula As String)
 AddField name, formula
 AddValue name
End Sub
"#;

const CALCULATED_START: &str = r#" Dim plain, q, m, a, i, f, n, way, c, line, second, formulas
 plain = "East,Nuts,Q1,10,1,4;West,Bolts,Q1,20,2,5;East,Bolts,Q2,30,3,6;North,Nuts,Q2,40,4,7;West,Nuts,Q2,55,0,8;East,Nuts,Q2,7,5,2;South,Bolts,Q1,9,0,3"
 On Error Resume Next
"#;

/// Each case has a workbook of its own.
const CALCULATED_CASES: &str = r#" Start "items", plain: pt.PivotFields("Region").Orientation = 1: pt.PivotFields("Quarter").Orientation = 2: AddValue "Amount"
 Items "as made", "Region": Items "not placed", "Product": Items "values", "Amount"
 Say "data field", "VisibleItems", Listed(pt.DataFields(1).VisibleItems)
 pt.PivotFields("Region").PivotItems("West").Visible = False: Done "hide West": Items "hide West", "Region"
 For Each q In Array("West", "East"): For Each m In Array("VisibleItems", "HiddenItems")
  If m = "VisibleItems" Then Set a = pt.PivotFields("Region").VisibleItems(q) Else Set a = pt.PivotFields("Region").HiddenItems(q)
  If Err.Number <> 0 Then Say "by name", m & " " & q, Failed() Else Say "by name", m & " " & q, a.Name
  If m = "VisibleItems" Then Set a = pt.PivotFields("Region").VisibleItems.Item(q) Else Set a = pt.PivotFields("Region").HiddenItems.Item(q)
  If Err.Number <> 0 Then Say "by name", m & ".Item " & q, Failed() Else Say "by name", m & ".Item " & q, a.Name
 Next: Next
 Say "parent", "HiddenItems.Parent", pt.PivotFields("Region").HiddenItems.Parent.Name
 pt.PivotFields("Region").AutoSort 2, "Region": Done "descending": Items "descending", "Region"
 pt.PivotFields("Region").ClearAllFilters: Done "show all": Items "show all", "Region"
 pt.PivotFields("Region").PivotFilters.Add2 21, , "st": Done "label filter": Items "label filter", "Region"
 For i = 1 To 4: Say "label filter", "Visible " & pt.PivotFields("Region").PivotItems(i).Name, pt.PivotFields("Region").PivotItems(i).Visible: Next
 pt.PivotFields("Region").ClearAllFilters: pt.PivotFields("Region").PivotFilters.Add2 9, pt.DataFields(1), 45#: Done "value filter": Items "value filter", "Region"
 pt.PivotFields("Region").ClearAllFilters: pt.PivotFields("Region").Orientation = 3: Done "to the filters": Items "to the filters", "Region"
 pt.PivotFields("Region").CurrentPage = "East": Done "one page": Items "one page", "Region"
 pt.PivotFields("Region").ClearAllFilters: pt.PivotFields("Region").EnableMultiplePageItems = True: pt.PivotFields("Region").PivotItems("North").Visible = False
 Done "several pages": Items "several pages", "Region"
 data.Range("A8").Value2 = "East": pt.PivotCache().Refresh: Done "a region leaves the data": Items "a region leaves the data", "Region"

 Start "add", plain: pt.PivotFields("Region").Orientation = 1: AddValue "Amount"
 Say "before", "calculated", Listed(pt.CalculatedFields()): Say "before", "fields", Listed(pt.PivotFields())
 AddField "Price", "=Amount/Qty": Done "added"
 Say "added", "fields", Listed(pt.PivotFields()): Facts "added", "Price": Facts "added", "Amount"
 AddValue "Price": Done "as a value": Facts "as a value", "Sum of Price": Facts "as a value", "Price"
 pt.PivotFields("Quarter").Orientation = 2: Done "Quarter to the columns"
 pt.PivotFields("Product").Orientation = 1: Done "Product inside Region"
 pt.RowAxisLayout 1: Done "tabular"
 pt.DataPivotField.Orientation = 1: Done "values on the rows"
 data.Range("E6").Value2 = 11: pt.PivotCache().Refresh: Done "refresh with other numbers"
 pt.CalculatedFields().Item("Price").Formula = "=Amount*2+1": Done "change the formula": Facts "change the formula", "Price"
 pt.CalculatedFields().Item(1).Name = "Double": Done "change the name": Facts "change the name", "Double"
 pt.CalculatedFields().Item(1).Delete: Done "delete": Say "delete", "fields", Listed(pt.PivotFields())

 formulas = Split("=Amount~Amount*2~=amount * 2~='Net Cost'/Amount~=Net Cost*2~= 'Amount' + 1~=Amount-Qty*3~=-Amount~=Amount%~=Amount^2~=IF(Amount>40,1,0)~=IF(Qty=0,0,Amount/Qty)~=IF(Amount>40,""big"",""small"")~=IFERROR(Amount/Qty,0)~=SUM(Amount,Qty)~=MAX(Amount,30)~=MIN(Amount,Qty)~=ROUND(Amount/7,2)~=INT(Amount/7)~=ABS(-Amount)~=SQRT(Amount)~=AND(Amount>10,Qty>1)~=Amount>40~=Amount&""x""~=5~=""text""~=TRUE~=PI()*Amount~=COUNT(Amount)~=AVERAGE(Amount,Qty)~=NOW()~=RAND()~=A1~=Data!D2~=Nowhere*2~=Region~=Quarter+1~=Amount/0~=1/Qty+Nowhere~=Amount*~~=~=MOD(Amount,7)~=(Amount+Qty)/2~=Amount=20~=LN(Amount)~=Amount*1.5e3~=Amount*.5~=Calc2+1", "~")
 For n = 1 To UBound(formulas) + 1
  If n Mod 12 = 1 Then Start "formulas", plain: pt.PivotFields("Region").Orientation = 1
  AddBoth "F" & n, formulas(n - 1): Done formulas(n - 1)
  way = "": way = pt.CalculatedFields().Item("F" & n).Formula
  If Err.Number <> 0 Then Say formulas(n - 1), "kept", Failed() Else Say formulas(n - 1), "kept", way
  pt.CalculatedFields().Item("F" & n).Delete
  If Err.Number <> 0 Then Say formulas(n - 1), "deleted", Failed()
 Next

 Start "names", plain: pt.PivotFields("Region").Orientation = 1: AddValue "Amount"
 For Each way In Array("Amount", "amount", "Region", "Unit price", "A1", "It's", "Total%", " ", "Sum of Amount", "12", "x")
  AddField way, "=Amount*2": Done "name <" & way & ">"
  a = "": a = pt.CalculatedFields().Item(way).Name
  If Err.Number <> 0 Then Say "name <" & way & ">", "kept", Failed() Else Say "name <" & way & ">", "kept", a
 Next
 AddBoth "Second", "='Unit price'+x": Done "by another": Say "by another", "kept", One(pt.PivotFields("Second"), "Formula")
 pt.CalculatedFields().Item("x").Name = "y": Done "rename what it uses": Say "rename what it uses", "kept", One(pt.PivotFields("Second"), "Formula")
 pt.CalculatedFields().Item("Unit price").Delete: Done "delete what it uses": Say "delete what it uses", "kept", One(pt.PivotFields("Second"), "Formula")
 pt.CalculatedFields().Item("y").Formula = "=Second+1": Done "circular"
 pt.CalculatedFields().Item("y").Formula = "=y+1": Done "by itself"
 a = pt.CalculatedFields().Item("Nowhere").Name: Done "item nowhere"
 a = pt.CalculatedFields().Item("Amount").Name: Done "source field"
 pt.PivotFields("Amount").Delete: Done "delete a source field"
 pt.PivotFields("Amount").Formula = "=Qty": Done "formula of a source field"

 Start "settings", plain: pt.PivotFields("Region").Orientation = 1: pt.PivotFields("Product").Orientation = 1: pt.PivotFields("Quarter").Orientation = 2
 AddField "Price", "=Amount/Qty": AddField "Tax", "=Amount*0.15+1": AddValue "Tax": Done "as made"
 For Each f In Array(-4112, -4106, -4136, 6, -4149)
  pt.DataFields(1).Function = f: Done "function " & f
  Say "function " & f, "name", One(pt.DataFields(1), "Name"): Say "function " & f, "Function", One(pt.DataFields(1), "Function")
 Next
 pt.DataFields(1).Function = -4157: Done "sum again"
 For Each f In Array(6, 7, 8, 11, 12)
  pt.DataFields(1).Calculation = f: Done "calculation " & f
 Next
 pt.DataFields(1).Calculation = 5: pt.DataFields(1).BaseField = "Region": Done "running total"
 pt.DataFields(1).Calculation = -4143: Done "plain again"
 pt.PivotFields("Region").AutoSort 2, pt.DataFields(1).Name: Done "sorted by it"
 pt.PivotFields("Region").PivotFilters.Add2 9, pt.DataFields(1), 30#: Done "value filter by it"
 pt.PivotFields("Region").ClearAllFilters: pt.PivotFields("Region").PivotFilters.Add2 1, pt.DataFields(1), 1#: Done "top one by it"
 pt.PivotFields("Region").ClearAllFilters: pt.PivotFields("Region").PivotItems("East").Visible = False: Done "hidden item"
 pt.PivotFields("Quarter").Orientation = 3: pt.PivotFields("Quarter").CurrentPage = "Q2": Done "page of one quarter"
 AddValue "Price": Done "errors beside"
 line = ""
 For Each c In pt.TableRange1.Cells: If c.Formula <> "" Then line = line & ";" & c.Address(False, False) & "=" & c.Formula
 Next
 Say "errors beside", "formulas", Mid(line, 2)
 pt.PivotFields("Region").AutoSort 1, "Sum of Price": Done "sorted by the errors"
 pt.PivotFields("Region").Subtotals(2) = True: pt.PivotFields("Region").Subtotals(3) = True: Done "subtotals chosen"
 pt.PivotFields("Tax").Orientation = 1: Done "on the rows"
 pt.PivotFields("Tax").Orientation = 3: Done "on the filters"
 a = pt.PivotFields("Tax").PivotItems().Count: Done "items of it"
 AddValue "Tax": Done "twice as a value"
 pt.DataBodyRange.Cells.Item(1, 1).ShowDetail = True: line = ""
 For Each c In book.ActiveSheet.UsedRange.Rows.Item(1).Cells: line = line & "," & c.Text: Next
 Done "double click", book.ActiveSheet.UsedRange.Address(False, False) & " " & Mid(line, 2)

 Start "decimals", "East,Nuts,Q1,0.1,1.1,0.7;East,Bolts,Q1,0.2,2.3,0.1;East,Nuts,Q2,0.3,3.7,1.9;West,Bolts,Q1,1.1,0.1,2.2;West,Nuts,Q2,2.2,0.2,3.3;West,Nuts,Q2,3.3,0.7,4.4;North,Nuts,Q2,1e15,0.3,1.99;North,Nuts,Q2,0.7,0.4,2.99"
 pt.PivotFields("Region").Orientation = 1: pt.PivotFields("Product").Orientation = 1: pt.PivotFields("Quarter").Orientation = 2
 AddField "Price", "=Amount/Qty": AddField "Net", "=Amount*1.1-'Net Cost'": AddValue "Amount": AddValue "Price": AddValue "Net": line = ""
 For Each c In pt.DataBodyRange.Cells
  If IsError(c.Value2) Then line = line & ";" & c.Address(False, False) & "=" & c.Text Else If Not IsEmpty(c.Value2) Then line = line & ";" & c.Address(False, False) & "=" & Bits(c.Value2)
 Next
 Say "decimals", "exact", Mid(line, 2): Done "saved"

 Start "mixed", "East,Nuts,Q1,10,1,4;East,Nuts,Q1,word,2,5;West,Bolts,Q1,,3,6;North,Bolts,Q2,word,,7"
 pt.PivotFields("Region").Orientation = 1: AddBoth "Price", "=Amount/Qty": AddBoth "More", "=Amount+Qty+1": AddBoth "Words", "=Region+1": Done "text and empty"
 data.Range("D2").Formula = "=NA()": pt.PivotCache().Refresh: Done "an error in the source"

 Start "shared", plain: pt.PivotFields("Region").Orientation = 1: AddValue "Amount"
 Set f = pt: Set second = pt.PivotCache().CreatePivotTable("Out!R5C9", "PSecond", , 8): second.PivotFields("Quarter").Orientation = 1
 AddBoth "Price", "=Amount*3": Done "added in the first": Say "added in the first", "second calculated", Listed(second.CalculatedFields())
 Set pt = second: AddValue "Price": Done "value in the second"
 second.CalculatedFields().Item(1).Delete: Done "deleted from the second": Say "deleted from the second", "first cells", Shown(f)
"#;

/// Native-only: the macros run in the native backend.
#[test]
fn dc_2y7n7_1__calculated_fields_and_lists_of_items_are_the_same_as_in_excel() {
    let excel: Vec<&str> = include_str!("fixtures/pivot-answers/calculated.tsv").lines().skip(1).collect();
    let parts = format!("{PARTS}{CALCULATED_PARTS}");
    let said: String = CALCULATED_CASES.split("\n\n")
        .map(|case| run_at(None, &parts, &format!("{CALCULATED_START}{case}\n r = said"), calc_vba::Backend::Jit) + "\n").collect();
    compare(&excel, &said.replace("\n\n", "\n"));
}

/// Calculated fields (dc-2y7n7.1): the list, a field added, shown, changed and deleted, and what the cells show.
const CALCULATED: &str = r#" Dim f, i, k, rows, two
 Set book = Application.Workbooks.Add(): Set data = book.Worksheets(1): data.Name = "Data"
 rows = Array("Region,Product,Quarter,Amount,Qty,Net Cost", "East,Nuts,Q1,10,1,4", "West,Bolts,Q1,20,2,5", "East,Bolts,Q2,30,3,6", "West,Nuts,Q2,55,0,8")
 For i = 0 To 4: For k = 0 To 5
  If i > 0 And k > 2 Then data.Cells(i + 1, k + 1).Value2 = CDbl(Split(rows(i), ",")(k)) Else data.Cells(i + 1, k + 1).Value2 = Split(rows(i), ",")(k)
 Next: Next
 Call NewSheet("Out")
 Set pt = book.PivotCaches().Create(1, "Data!R1C1:R5C6", 8).CreatePivotTable("Out!R5C1", "P", , 8)
 Set two = pt.PivotCache().CreatePivotTable("Out!R5C9", "P2", , 8): two.PivotFields("Quarter").Orientation = 1
 pt.PivotFields("Region").Orientation = 1
 said = pt.CalculatedFields().Count
 Set f = pt.CalculatedFields().Add("Price", "=Amount/Qty", True)
 said = said & " " & pt.CalculatedFields().Count & " " & f.Name & " " & f.Formula & " " & f.IsCalculated & " " & f.Orientation & " " & pt.PivotFields().Count & " " & two.CalculatedFields()("Price").Formula & vbLf
 pt.AddDataField pt.PivotFields("Price")
 said = said & Shown(pt) & vbLf
 pt.PivotFields("Quarter").Orientation = 2: pt.PivotFields("Product").Orientation = 1
 said = said & Shown(pt) & vbLf
 pt.CalculatedFields().Add "Cost", "= 'Net Cost' * 2 + if(price > 11, 1, 0)"
 pt.CalculatedFields().Item("Price").Formula = "=Amount"
 pt.PivotFields("Quarter").Orientation = 0: pt.PivotFields("Product").Orientation = 0
 pt.AddDataField pt.PivotFields("Cost"), "Costs"
 said = said & pt.PivotFields("Cost").Formula & " " & Shown(pt) & vbLf
 pt.PivotFields("Region").AutoSort 2, "Costs"
 said = said & Shown(pt) & vbLf
 pt.PivotFields("Cost").Delete
 For Each f In pt.CalculatedFields(): said = said & f.Name & " ": Next
 said = said & pt.PivotFields("Region").AutoSortOrder & " " & Shown(pt) & " " & two.PivotFields().Count & vbLf
 On Error Resume Next
 For Each i In Array("Amount", "price")
  pt.CalculatedFields().Add i, "=Nowhere + 1"
  said = said & Err.Number & " " & Err.Description & " / ": Err.Clear
 Next
 r = said"#;

/// Native-only: the macros run in the native backend.
#[test]
fn dc_2y7n7_1__a_calculated_field_reads_the_sums_of_its_fields_in_every_cell() {
    let expected = "\
0 1 Price =Amount/Qty True 0 7 =Amount/Qty
A5=Row Labels;B5=Sum of Price;A6=East;B6=10;A7=West;B7=37.5;A8=Grand Total;B8=19.16667
A5=Sum of Price;B5=Column Labels;A6=Row Labels;B6=Q1;C6=Q2;D6=Grand Total;A7=East;B7=10;C7=10;D7=10;A8=Bolts;B8=#DIV/0!;C8=10;D8=10;\
A9=Nuts;B9=10;C9=#DIV/0!;D9=10;A10=West;B10=10;C10=#DIV/0!;D10=#DIV/0!;A11=Bolts;B11=10;C11=#DIV/0!;D11=10;A12=Nuts;B12=#DIV/0!;C12=#DIV/0!;\
D12=#DIV/0!;A13=Grand Total;B13=10;C13=28.33333;D13=#DIV/0!
='Net Cost' * 2 + IF(Price> 11, 1, 0) A5=Row Labels;B5=Sum of Price;C5=Costs;A6=East;B6=40;C6=21;A7=West;B7=75;C7=27;A8=Grand Total;B8=115;C8=47
A5=Row Labels;B5=Sum of Price;C5=Costs;A6=West;B6=75;C6=27;A7=East;B7=40;C7=21;A8=Grand Total;B8=115;C8=47
Price -4135 A5=Row Labels;B5=Sum of Price;A6=East;B6=40;A7=West;B7=75;A8=Grand Total;B8=115 7
1004 Application-defined or object-defined error / 1004 Application-defined or object-defined error / ";
    assert_eq!(run_at(None, PARTS, CALCULATED, calc_vba::Backend::Jit), expected);
}

/// Excel's answers about calculated items, asked as its own script did.
const ITEM_PARTS: &str = r##"
Private Function Written(ByVal sheet As Object) As String
 Dim cell
 For Each cell In sheet.UsedRange.Cells
  If cell.Formula <> "" Then Written = Written & ";" & cell.Address(False, False) & "=" & cell.Formula
 Next
 Written = sheet.Name & " " & sheet.Index & ": " & Mid(Written, 2)
End Function
Private Function Sheets(ByVal tables As Boolean) As String
 Dim i, k, t
 For i = 1 To book.Worksheets.Count
  If tables Then
   Sheets = Sheets & " | " & book.Worksheets(i).Name & ": "
   For k = 1 To book.Worksheets(i).PivotTables().Count
    Set t = book.Worksheets(i).PivotTables(k)
    t.TableRange2.EntireColumn.ColumnWidth = 30
    Sheets = Sheets & t.Name & " " & Shown(t)
   Next
  Else
   Sheets = Sheets & "," & book.Worksheets(i).Name
  End If
 Next
 Sheets = Mid(Sheets, IIf(tables, 4, 2))
End Function
Private Sub AddItem(ByVal field As String, ByVal name As String, ByVal formula As String)
 pt.PivotFields(field).CalculatedItems().Add name, formula, True
End Sub
Private Function Place(ByVal item As Object) As String
 On Error Resume Next
 Place = "#N/A"
 Place = CStr(item.Position)
 If Place Like "Error*" Then Place = "#N/A"
End Function
Private Sub Made(ByVal step As String, Optional ByVal answer As String = "")
 Dim field, i, item, text
 If Err.Number <> 0 Then Say step, "result", Failed() Else Say step, "result", Trim("ok " & answer)
 pt.TableRange2.EntireColumn.ColumnWidth = 30
 Say step, "cells", Shown(pt)
 Say step, "calculated", Listed(pt.CalculatedFields())
 For Each field In Array("Region", "Product", "Quarter")
  text = ""
  For i = 1 To pt.PivotFields(field).PivotItems().Count
   Set item = pt.PivotFields(field).PivotItems(i)
   text = text & " " & item.Name & "@" & Place(item)
   If item.IsCalculated Then text = text & "{" & item.Formula & "}"
  Next
  Say step, "items " & field, Mid(text, 2)
  Say step, "calculated items " & field, Listed(pt.PivotFields(field).CalculatedItems())
 Next
End Sub
"##;

/// Each case has a workbook of its own.
const ITEM_CASES: &str = r##" Start "add", plain: pt.PivotFields("Region").Orientation = 1: pt.PivotFields("Quarter").Orientation = 2: AddValue "Amount"
 AddItem "Region", "EastWest", "=East+West": Made "added"
 Set f = pt.PivotFields("Region").CalculatedItems().Item(1)
 For Each m In Split("Name Caption SourceName Formula StandardFormula IsCalculated Visible ShowDetail RecordCount Position")
  Say "added", "Region item 1 " & m, One(f, m)
 Next
 Say "added", "Region item 1 ParentShowDetail", "#N/A"
 AddItem "Region", "East", "=West": Made "name in use"
 AddItem "Region", "Amount", "=West": Made "name of a field"
 AddItem "Region", "Bad", "=Nowhere*2": Made "unknown item"
 AddItem "Region", "Other", "=East*Q1": Made "item of another field"
 AddItem "Region", "Named", "=Region[East]*2": Made "item by its field"
 AddItem "Region", "First", "=Region[1]": Made "item by place"
 AddItem "Region", "Before", "=Region[-1]": Made "item by distance"
 AddItem "Region", "Cell", "=A1": Made "a cell"
 AddItem "Region", "Hundred", "=100": Made "a number"
 AddItem "Region", "Most", "=MAX(East,West,North)": Made "functions"
 pt.PivotFields("Region").CalculatedItems("EastWest").Formula = "=East-West": Made "other formula"
 pt.PivotFields("Region").CalculatedItems("EastWest").Formula = "=East+": Made "wrong formula"
 pt.PivotFields("Region").CalculatedItems("EastWest").Name = "Gap": Made "other name"
 pt.PivotFields("Region").PivotItems("Gap").Visible = False: Made "hidden"
 pt.PivotFields("Region").PivotItems("Gap").Visible = True: Made "shown"
 pt.PivotFields("Region").PivotItems("West").Visible = False: Made "item it uses hidden"
 pt.PivotFields("Region").ClearAllFilters: Made "all shown"
 pt.PivotFields("Region").CalculatedItems("Hundred").Delete: Made "deleted"
 pt.PivotFields("Region").PivotItems("East").Delete: Made "a source item deleted"

 Start "inner", plain: pt.PivotFields("Region").Orientation = 1: pt.PivotFields("Product").Orientation = 1: AddValue "Amount"
 AddItem "Product", "Both", "=Nuts+Bolts": Made "in the inner field"
 AddItem "Region", "EastWest", "=East+West": Made "also in the outer field"
 pt.RowAxisLayout 1: Made "tabular"
 pt.DataFields(1).Function = -4112: Made "count"
 pt.DataFields(1).Function = -4136: Made "max"
 pt.DataFields(1).Function = -4157: pt.DataFields(1).Calculation = 8: Made "percent of total"

 Start "cross", plain: pt.PivotFields("Region").Orientation = 1: pt.PivotFields("Quarter").Orientation = 2: AddValue "Amount"
 AddItem "Region", "Share", "=East/West": AddItem "Quarter", "Half", "=Q1+Q2": Made "rows first"

 Start "cross2", plain: pt.PivotFields("Region").Orientation = 1: pt.PivotFields("Quarter").Orientation = 2: AddValue "Amount"
 AddItem "Quarter", "Half", "=Q1+Q2": AddItem "Region", "Share", "=East/West": Made "columns first"
 pt.DataFields(1).Function = -4106: Made "average refused"
 AddField "Price", "=Amount/Qty": AddValue "Price": Made "a calculated field too"

 Start "with", plain: pt.PivotFields("Region").Orientation = 1: pt.PivotFields("Quarter").Orientation = 2: AddValue "Amount": AddItem "Region", "EastWest", "=East+West"
 pt.PivotFields("Region").AutoSort 2, "Region": Made "sorted down"
 pt.PivotFields("Region").AutoSort 1, pt.DataFields(1).Name: Made "sorted by value"
 pt.PivotFields("Region").AutoSort -4135, "Region": pt.PivotFields("Region").PivotItems("EastWest").Position = 1: Made "by hand"
 pt.PivotFields("Region").PivotFilters.Add2 9, pt.DataFields(1), 45#: Made "value filter"
 pt.PivotFields("Region").ClearAllFilters: pt.PivotFields("Region").PivotFilters.Add2 21, , "st": Made "label filter"
 pt.PivotFields("Region").ClearAllFilters: pt.PivotFields("Region").Orientation = 2: Made "to the columns"
 pt.PivotFields("Region").Orientation = 3: Made "to the filters"
 pt.PivotFields("Region").Orientation = 0: Made "off the table"
 pt.PivotFields("Region").Orientation = 1: Made "back"
 data.Range("D2").Value2 = 11#: pt.PivotCache().Refresh: Made "refresh with other numbers"
 data.Range("A3").Value2 = "East": data.Range("A6").Value2 = "East": pt.PivotCache().Refresh: Made "an item leaves the data"
 pt.PivotFields("Region").DataRange.Cells(1, 1).Resize(2, 1).Group: Made "group by hand", "True"
 AddValue "Amount": Made "the same field twice as a value"
 pt.DataBodyRange.Cells(1, 1).ShowDetail = True: Made "details", book.ActiveSheet.UsedRange.Address()

 Start "page", plain: pt.PivotFields("Product").Orientation = 1: AddValue "Amount": pt.PivotFields("Region").Orientation = 3
 AddItem "Region", "EastWest", "=East+West": Made "item in a report filter"

 Start "averaged", plain: pt.PivotFields("Region").Orientation = 1: AddValue "Amount": pt.DataFields(1).Function = -4106
 AddItem "Region", "EastWest", "=East+West": Made "item over an average"

 Start "lists", plain: pt.PivotFields("Region").Orientation = 1: pt.PivotFields("Quarter").Orientation = 2: AddValue "Amount"
 AddField "Price", "=Amount/Qty": AddItem "Region", "EastWest", "=East+West": AddItem "Quarter", "Half", "=Q1+Q2"
 pt.ListFormulas: Made "ListFormulas", Written(book.ActiveSheet)

 Start "pages", plain: pt.PivotFields("Region").Orientation = 1: AddValue "Amount": pt.PivotFields("Product").Orientation = 3
 pt.ShowPages "Product": Made "ShowPages", Sheets(True)
 pt.ShowPages "Product": Made "ShowPages again", Sheets(False)
"##;

/// Native-only: the macros run in the native backend.
#[test]
fn dc_2y7n7__calculated_items_are_the_same_as_in_excel() {
    let excel: Vec<&str> = include_str!("fixtures/pivot-answers/calculated-items.tsv").lines().skip(1).collect();
    let parts = format!("{PARTS}{CALCULATED_PARTS}{ITEM_PARTS}");
    let said: String = ITEM_CASES.split("\n\n")
        .map(|case| run_at(None, &parts, &format!("{CALCULATED_START}{case}\n r = said"), calc_vba::Backend::Jit) + "\n").collect();
    compare(&excel, &said.replace("\n\n", "\n"));

    // An item may have an empty name, and is counted.
    let case = r#" Start "none", plain: pt.PivotFields("Region").Orientation = 1: AddValue "Amount"
 AddItem "Region", "", "=West": Made "no name"
 r = said"#;
    let said = run_at(None, &parts, &format!("{CALCULATED_START}{case}"), calc_vba::Backend::Jit);
    for line in ["result\tok", "items Region\tEast@1 North@2 South@3 West@4 @5{=West}", "calculated items Region\t1:"] {
        assert!(said.lines().any(|own| own.trim_end() == format!("none\tno name\t{line}")), "{line}\n{said}");
    }
}

/// What the first answers left open: outer items, the order of reading, places, names, pages, and slicers beside them.
const ITEM_QUESTIONS: &str = r##" Start "outer", plain: pt.PivotFields("Region").Orientation = 1: pt.PivotFields("Product").Orientation = 1: AddValue "Amount"
 AddItem "Region", "NorthSouth", "=North+South": Made "inner items some sources lack"
 AddItem "Region", "NorthTwice", "=North*2": Made "a source without that inner item"
 AddItem "Region", "Hundred", "=100": Made "a number"

 Start "order", plain: pt.PivotFields("Region").Orientation = 1: AddValue "Amount"
 AddItem "Region", "One", "=East": AddItem "Region", "Two", "=West": Made "two items"
 pt.PivotFields("Region").CalculatedItems("One").Formula = "=Two*2": Made "reads a later item"
 pt.PivotFields("Region").CalculatedItems("Two").Formula = "=One+1": Made "a circle"
 pt.PivotFields("Region").CalculatedItems("Two").Formula = "=Two+1": Made "reads itself"

 Start "place", plain: pt.PivotFields("Region").Orientation = 1: AddValue "Amount"
 AddItem "Region", "First", "=Region[1]*1": AddItem "Region", "Last", "=Region[4]*1": Made "by place"
 pt.PivotFields("Region").PivotItems("East").Visible = False: Made "the first hidden"
 pt.PivotFields("Region").ClearAllFilters: Made "all shown"
 pt.PivotFields("Region").AutoSort 2, pt.DataFields(1).Name: Made "sorted by value"
 pt.PivotFields("Region").AutoSort 2, "Region": Made "sorted down by label"

 Start "gone", plain: pt.PivotFields("Region").Orientation = 1: AddValue "Amount"
 AddItem "Region", "One", "=East+West": AddItem "Region", "Two", "=One*2": Made "items"
 pt.PivotFields("Region").CalculatedItems("One").Delete: Made "the item it reads deleted"

 Start "quotes", "Far East,O'Neil,Q1,10,1,4;2024,Bolts,Q1,20,2,5;'A1,Bolts,Q2,30,3,6;'a-b,Nuts,Q2,40,4,7;True,Nuts,Q2,50,4,7"
 pt.PivotFields("Region").Orientation = 1: AddValue "Amount"
 AddItem "Region", "New one", "='Far East'+'2024'+'A1'+'a-b'": Made "quoted"
 AddItem "Region", "Bare", "=Far East*2": Made "spaces without quotes"
 AddItem "Region", "Year", "=2024*2": Made "a number as a name"
 AddItem "Region", "Cell", "=A1*2": Made "a cell as a name"
 AddItem "Product", "Twice", "='O''Neil'*2": Made "a name with an apostrophe"

 Start "clash", plain: pt.PivotFields("Region").Orientation = 1: AddValue "Amount": AddItem "Region", "EastWest", "=East+West"
 pt.DataBodyRange.Cells(5, 1).ShowDetail = True: Made "details of the calculated item", Mid(Written(book.ActiveSheet), 1, 6) & Mid(Written(book.ActiveSheet), 9)
 data.Range("A2").Value2 = "EastWest": pt.PivotCache().Refresh: Made "a record of the same name"
 pt.PivotFields("Product").Orientation = 1: pt.PivotFields("Region").Subtotals = Array(False, True, False, True, False, False, False, False, False, False, False, False): Made "custom subtotals"

 Start "none", plain: pt.PivotFields("Region").Orientation = 1: AddValue "Amount"
 pt.ListFormulas: Made "ListFormulas without formulas", Mid(Written(book.ActiveSheet), 1, 6) & Mid(Written(book.ActiveSheet), 9)

 Start "fields", plain: pt.PivotFields("Region").Orientation = 1: AddValue "Amount": AddField "Price", "=Amount/Qty"
 pt.ListFormulas: Made "ListFormulas with a field only", Mid(Written(book.ActiveSheet), 1, 6) & Mid(Written(book.ActiveSheet), 9)

 Start "items", plain: pt.PivotFields("Region").Orientation = 1: AddValue "Amount": AddItem "Region", "EastWest", "=East+West"
 pt.ListFormulas: Made "ListFormulas with an item only", Mid(Written(book.ActiveSheet), 1, 6) & Mid(Written(book.ActiveSheet), 9)

 Start "pagenames", "A/B,Nuts,Q1,10,1,4;History,Bolts,Q1,20,2,5;A name that is longer than thirty-one letters,Bolts,Q2,30,3,6;Data,Nuts,Q2,40,4,7;'q',Nuts,Q2,40,4,7"
 pt.PivotFields("Product").Orientation = 1: AddValue "Amount": pt.PivotFields("Region").Orientation = 3
 pt.ShowPages "Region": Made "ShowPages", Counted()

 Start "pagehidden", plain: pt.PivotFields("Product").Orientation = 1: AddValue "Amount"
 pt.PivotFields("Region").Orientation = 3: pt.PivotFields("Region").EnableMultiplePageItems = True: pt.PivotFields("Region").PivotItems("North").Visible = False
 pt.ShowPages "Region": Made "ShowPages", Counted()

 Start "pageslicer", plain: pt.PivotFields("Product").Orientation = 1: AddValue "Amount": pt.PivotFields("Region").Orientation = 3
 Slice "Quarter": slicers.SlicerItems("Q1").Selected = False
 pt.ShowPages "Region": Made "ShowPages", Counted() & " slicer tables " & slicers.PivotTables.Count

 Start "slicer", plain: pt.PivotFields("Region").Orientation = 1: AddValue "Amount"
 Slice "Quarter": slicers.SlicerItems("Q1").Selected = False: Made "a field off the table", Buttons()
 slicers.Delete: Made "its slicer deleted"
 pt.PivotFields("Quarter").Orientation = 1: Made "the field put on the rows then"

 Start "slicerdata", plain: pt.PivotFields("Region").Orientation = 1: pt.PivotFields("Product").Orientation = 1: AddValue "Amount"
 Slice "Product": pt.PivotFields("Region").PivotFilters.Add2 15, , "South": Made "beside a label filter", Buttons()
 pt.PivotFields("Region").ClearAllFilters: pt.PivotFields("Region").PivotFilters.Add2 10, pt.DataFields(1), 12: Made "beside a value filter", Buttons()

 Start "slicerblanks", "East,Nuts,Q1,10,1,4;,Bolts,Q1,20,2,5;West,Bolts,Q2,30,3,6"
 pt.PivotFields("Product").Orientation = 1: AddValue "Amount"
 Slice "Region": Made "up", Buttons()
 slicers.SortItems = 3: Made "down", Buttons()

 Start "slicerpage", plain: pt.PivotFields("Product").Orientation = 1: AddValue "Amount": pt.PivotFields("Region").Orientation = 3
 Slice "Region": slicers.SlicerItems("North").Selected = False: Made "two items chosen", "several " & pt.PivotFields("Region").EnableMultiplePageItems & " " & Buttons()
 slicers.SlicerItems("South").Selected = False: slicers.SlicerItems("West").Selected = False
 Made "one item chosen", "several " & pt.PivotFields("Region").EnableMultiplePageItems & " page " & pt.PivotFields("Region").CurrentPage.Name & " " & Buttons()
"##;

const ITEM_QUESTION_PARTS: &str = r##"
Private slicers As Object
Private Sub Slice(ByVal field As String)
 Set slicers = book.SlicerCaches.Add2(pt, field)
 slicers.Slicers.Add "Out"
End Sub
Private Function Buttons() As String
 Dim i
 For i = 1 To slicers.SlicerItems.Count
  Buttons = Buttons & ", " & slicers.SlicerItems(i).Caption & " selected " & slicers.SlicerItems(i).Selected & " data " & slicers.SlicerItems(i).HasData
 Next
 Buttons = Mid(Buttons, 3)
End Function
Private Function Counted() As String
 Dim i
 For i = 1 To book.Worksheets.Count
  Counted = Counted & " | " & book.Worksheets(i).Name & " tables " & book.Worksheets(i).PivotTables().Count & " shapes " & book.Worksheets(i).Shapes.Count
 Next
 Counted = Mid(Counted, 4)
End Function
"##;

/// Native-only: the macros run in the native backend.
#[test]
fn dc_2y7n7__what_was_open_about_calculated_items_is_the_same_as_in_excel() {
    let excel: Vec<&str> = include_str!("fixtures/pivot-answers/item-questions.tsv").lines().skip(1).collect();
    let parts = format!("{PARTS}{CALCULATED_PARTS}{ITEM_PARTS}{ITEM_QUESTION_PARTS}");
    let said: String = ITEM_QUESTIONS.split("\n\n")
        .map(|case| run_at(None, &parts, &format!("{CALCULATED_START}{case}\n r = said"), calc_vba::Backend::Jit) + "\n").collect();
    compare(&excel, &said.replace("\n\n", "\n"));
}

/// `every-layout.txt` holds steps that Excel's script and this test read alike: a new workbook for each case, fields,
/// calculations, filters, subtotals, groups and cuts, and after each `ask` every PivotTable's cells.
fn every_layout(chosen: &str) -> String {
    let steps = include_str!("fixtures/pivot-answers/every-layout.txt");
    let rows = |name: &str| steps.lines().find_map(|line| line.strip_prefix(&format!("data | {name} | "))).unwrap();
    let mut cases: Vec<String> = Vec::new();
    for line in steps.lines().filter(|line| !line.starts_with("data | ")) {
        if let Some((name, data)) = line.strip_prefix("case | ").and_then(|case| case.split_once(" | ")) {
            cases.push(format!(" Act \"case | {name} | {}\"\n", rows(data)));
        } else {
            cases.last_mut().unwrap().push_str(&format!(" Act \"{line}\"\n"));
        }
    }
    let cases: Vec<String> = cases.into_iter().filter(|case| case.contains(chosen)).collect();
    std::thread::scope(|scope| {
        let runs: Vec<_> = cases.chunks(cases.len().div_ceil(4).max(1)).map(|cases| scope.spawn(move || {
            cases.iter().map(|case| {
                run_at(None, include_str!("fixtures/pivot-answers/every-layout.bas"), &format!("{case} r = said"), calc_vba::Backend::Jit)
            }).collect::<String>()
        })).collect();
        runs.into_iter().map(|run| run.join().unwrap()).collect()
    })
}

/// Native-only: the macros run in the native backend.
#[test]
fn dc_2y7n7__every_layout_shows_what_excel_shows() {
    let said = every_layout("");
    // Both write numbers with 15 digits, but not in one form (0.05 and 5E-02), and Excel's zero may have a sign.
    let plain = |value: &str| value.parse::<f64>().map_or_else(|_| value.to_owned(), |number| (number + 0.0).to_string());
    let line = |line: &str| -> String {
        let line = line.trim_end().replace("\tERROR\t800A03EC ", "\tERROR\t");
        line.split(';').map(|part| match part.rsplit_once('=') {
            Some((cell, value)) => format!("{cell}={}", plain(value)),
            None => part.to_owned(),
        }).collect::<Vec<_>>().join(";")
    };
    let excel: Vec<String> = include_str!("fixtures/pivot-answers/every-layout.tsv").lines().skip(1).map(line).collect();
    let ours: Vec<String> = said.lines().map(line).collect();
    assert_eq!(excel.len(), 694);
    let missing: Vec<&String> = excel.iter().filter(|answer| !ours.contains(answer)).collect();
    assert!(missing.is_empty(), "{} of Excel's answers differ, the first: {:#?}", missing.len(), &missing[..missing.len().min(5)]);
}
