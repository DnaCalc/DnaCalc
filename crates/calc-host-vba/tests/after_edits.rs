//! What a macro still holds, and what goes with the cells, after other cells, columns, rules or names were deleted,
//! inserted or renamed.
use super::ordinary_macros::run_at;

fn is(body: &str, answer: &str) {
    assert_eq!(run_at(None, "", body, calc_vba::Backend::Jit), answer, "{body}");
}

/// Native-only: it runs whole macro projects for seconds.
#[test]
fn a_held_table_column_and_row_stay_the_same_after_an_earlier_one_goes() {
    let table = r#"
 Dim t As Object, c As Object, w As Object
 With Worksheets("Data")
  .Range("A1:D1").Value = Array("Bill", "Estimate", "Offer", "Approved")
  .Range("A2:D2").Value = Array("a", 1, 10, 350)
  .Range("A3:D3").Value = Array("b", 2, 20, 500)
  .Range("A4:D4").Value = Array("c", 3, 30, 400)
  Set t = .ListObjects.Add(1, .Range("A1:D4"), , 1)
 End With
"#;
    is(&format!(r#"{table}
 Set c = t.ListColumns("Offer")
 t.ListColumns("Estimate").Delete
 r = c.Name & c.Index & c.DataBodyRange.Address
 c.Name = "New offer"
 c.DataBodyRange.ClearContents
 r = r & " " & t.ListColumns(2).Name & c.Index & " " & Application.Sum(t.ListColumns("Approved").DataBodyRange)
 t.ListColumns.Add 1
 r = r & " " & c.Name & c.Index
"#), "Offer2$B$2:$B$4 New offer2 1250 New offer3");
    is(&format!(r#"{table}
 Set w = t.ListRows(3)
 t.ListRows(1).Delete
 r = w.Index & w.Range.Address & w.Range.Cells(1, 1).Value
 w.Delete
 r = r & " " & t.ListRows.Count & t.DataBodyRange.Cells(1, 1).Value
"#), "2$A$3:$D$3c 1b");
    // What was deleted is not the next one.
    is(&format!(r#"{table}
 Set c = t.ListColumns("Offer")
 Set w = t.ListRows(2)
 c.Delete
 w.Delete
 On Error Resume Next
 r = "none"
 r = c.Name
 r = r & " "
 w.Delete
 r = r & t.ListRows.Count & t.ListColumns.Count
"#), "none 23");
}

/// Native-only: it runs whole macro projects for seconds.
#[test]
fn a_held_scenario_rule_and_name_stay_the_same_after_another_goes() {
    is(r#"
 Dim s As Object, old As Object, draft As Object
 Set s = Worksheets("Data")
 s.Range("B1").Value = 1
 Set draft = s.Scenarios.Add("Draft", s.Range("B1"), Array(9.25))
 Set old = s.Scenarios.Add("Approved", s.Range("B1"), Array(11.5))
 old.Name = "Previous"
 draft.Name = "Approved"
 old.Delete
 draft.Show
 r = s.Scenarios.Count & s.Scenarios(1).Name & " " & draft.Index & " " & s.Range("B1").Value
"#, "1Approved 1 9.25");
    is(r#"
 Dim s As Object, a As Object, b As Object, c As Object
 Set s = Worksheets("Data")
 Set a = s.Range("B2:B4").FormatConditions.Add(2, , "=$B2>=5")
 Set b = s.Range("C2:C4").FormatConditions.Add(2, , "=$C2<7")
 Set c = s.Range("D2:D4").FormatConditions.Add(2, , "=$D2>$C2")
 b.Interior.Color = 255
 a.Delete
 r = b.AppliesTo.Address & b.Interior.Color
 b.Delete
 r = r & " " & s.Cells.FormatConditions.Count & s.Range("D2").FormatConditions(1).AppliesTo.Address & c.Formula1
"#, "$C$2:$C$4255 1$D$2:$D$4=$D2>$C2");
    is(r#"
 Dim s As Object, n As Object
 Set s = Worksheets("Data")
 ActiveWorkbook.Names.Add "LastWeek", "=Data!$A$2:$A$4"
 ActiveWorkbook.Names.Add "HoursWorked", "=Data!$B$2:$B$4"
 ActiveWorkbook.Names.Add "PayRate", "=Data!$C$2:$C$4"
 Set n = ActiveWorkbook.Names("HoursWorked")
 ActiveWorkbook.Names("LastWeek").Delete
 s.Rows(1).Insert
 r = n.Name & n.RefersToRange.Address
 s.Columns(1).Delete
 r = r & " " & n.Name & n.RefersToRange.Address
"#, "HoursWorked$B$3:$B$5 HoursWorked$A$3:$A$5");
}

/// Native-only: it runs whole macro projects for seconds.
#[test]
fn the_looks_of_parts_of_a_text_go_with_its_shifted_cell() {
    let mark = r#"
 Dim s As Object
 Set s = Worksheets("Data")
 s.Range("B4").Value = "Pay Ann"
 s.Range("B4").Characters(5, 3).Font.Bold = True
"#;
    for (edit, at) in [
        ("s.Range(\"B2:B3\").Insert -4121", "B6"),
        ("s.Range(\"B2:B2\").Delete -4162", "B3"),
        ("s.Range(\"A4\").Insert -4161", "C4"),
        ("s.Range(\"A4\").Delete -4159", "A4"),
    ] {
        is(&format!(r#"{mark}
 {edit}
 r = s.Range("{at}").Value & s.Range("{at}").Characters(1, 3).Font.Bold & s.Range("{at}").Characters(5, 3).Font.Bold
"#), "Pay AnnFalseTrue");
    }
}

/// Native-only: it runs whole macro projects for seconds.
#[test]
fn a_data_table_follows_its_input_cell() {
    let table = r#"
 Dim s As Object
 Set s = Worksheets("Data")
 s.Range("B3").Value = 1
 s.Range("E2").Formula = "=B3*300"
 s.Range("D3").Value = 2
 s.Range("D4").Value = 3
 s.Range("D2:E4").Table , s.Range("B3")
"#;
    for edit in ["s.Range(\"B3\").Cut s.Range(\"B7\")", "s.Range(\"B2\").Insert -4121", "s.Range(\"A2:B3\").Cut s.Range(\"A9\")"] {
        is(&format!("{table}\n {edit}\n s.Calculate\n r = s.Range(\"E2\").Value & \" \" & s.Range(\"E3\").Value & \" \" & s.Range(\"E4\").Value\n"), "300 600 900");
    }
}

/// Native-only: it runs whole macro projects for seconds.
#[test]
fn a_fill_down_and_one_copied_row_leave_the_rows_that_a_filter_hides() {
    let list = r#"
 Dim s As Object
 Set s = Worksheets("Data")
 s.Range("A1:B1").Value = Array("Review", "Action")
 s.Range("A2").Value = "OK": s.Range("B2").Value = "Pay"
 s.Range("A3").Value = "Hold": s.Range("B3").Value = "Block"
 s.Range("A4").Value = "OK": s.Range("B4").Value = "Wait"
 s.Range("A1:B4").AutoFilter 1, "OK"
"#;
    // Paste Special writes the hidden rows too (Excel 16.0.20729, set 36 of 2 January 2027).
    for (edit, expected) in [
        ("s.Range(\"B2:B4\").FillDown", "PayBlockPay"),
        ("s.Range(\"B2\").Copy s.Range(\"B2:B4\")", "PayBlockPay"),
        ("s.Range(\"B2\").Copy: s.Range(\"B2:B4\").PasteSpecial -4163", "PayPayPay"),
    ] {
        is(&format!("{list}\n {edit}\n r = s.Range(\"B2\").Value & s.Range(\"B3\").Value & s.Range(\"B4\").Value\n"), expected);
    }
    // Without a filter every row takes it.
    is(&format!("{list}\n s.AutoFilterMode = False\n s.Range(\"B2\").Copy s.Range(\"B2:B4\")\n r = s.Range(\"B3\").Value\n"), "Pay");
}

/// Native-only: it runs whole macro projects for seconds.
#[test]
fn a_transposed_rule_and_warning_still_read_the_cell_beside_them() {
    // Excel turns the formulas of cells, but only moves those of rules (16.0.20729, 1 January 2027).
    is(r#"
 Dim s As Object
 Set s = Worksheets("Data")
 s.Range("A1:C1").Value = Array("Item", "Order", "There")
 s.Range("A2:C2").Value = Array("Red", 4, 6)
 s.Range("A3:C3").Value = Array("Blue", 12, 20)
 s.Range("B2:B3").Validation.Add 1, 1, 8, "=C2"
 s.Range("B2:B3").FormatConditions.Add 2, , "=B2>C2"
 s.Range("B2:B3").FormatConditions.Add 2, , "=$E$1=1"
 s.Range("A1:C3").Copy
 s.Range("A7").PasteSpecial -4104, , , True
 s.Range("B8").Select
 r = s.Range("B8").Validation.Formula1 & " " & s.Range("B8").FormatConditions(1).Formula1 & " " & s.Range("B8").FormatConditions(2).Formula1
 s.Range("B8").Value = 10
 s.Range("C8").Value = 16
 r = r & " " & s.Range("B8").Validation.Value & s.Range("C8").Validation.Value & s.Range("B3").Validation.Value
"#, "=C8 =B8>C8 =$E$1=1 TrueFalseTrue");
}

/// Native-only: it runs whole macro projects for seconds.
#[test]
fn a_rule_may_use_a_function_newer_than_excel_2007() {
    is(r#"
 Dim s As Object
 Set s = Worksheets("Data")
 s.Range("A2:B2").Value = Array("Milk", 10)
 s.Range("A3:B3").Value = Array("Tea", 6)
 s.Range("E1").Value = "Tea"
 s.Range("E2").Value = 3
 s.Range("E2").Validation.Add 1, 1, 8, "=IFERROR(XLOOKUP(E1,A2:A3,B2:B3),20)"
 r = s.Range("E2").Validation.Formula1 & " " & s.Range("E2").Validation.Value
 s.Range("E2").Value = 10
 r = r & s.Range("E2").Validation.Value
 s.Range("E1").Value = "Milk"
 r = r & s.Range("E2").Validation.Value
"#, "=IFERROR(XLOOKUP(E1,A2:A3,B2:B3),20) TrueFalseTrue");
}

/// Native-only: it runs whole macro projects for seconds.
#[test]
fn rows_copied_by_advanced_filter_look_like_their_source() {
    is(r#"
 Dim s As Object
 Set s = Worksheets("Data")
 s.Range("A1:B1").Value = Array("Paid", "Sum")
 s.Range("A2").Value = 46023: s.Range("A2").NumberFormat = "yyyy-mm-dd": s.Range("B2").Value = 5
 s.Range("A3").Value = 46024: s.Range("A3").NumberFormat = "yyyy-mm-dd": s.Range("B3").Value = 0.5
 s.Range("B3").NumberFormat = "0%"
 s.Range("E1:F3").NumberFormat = "0.00"
 s.Range("H1").Value = "Sum": s.Range("H2").Value = "<1"
 s.Range("A1:B3").AdvancedFilter 2, s.Range("H1:H2"), s.Range("E1")
 r = s.Range("E2").NumberFormat & " " & s.Range("F2").NumberFormat & " " & s.Range("F2").Value
"#, "yyyy-mm-dd 0% 0.5");
}

/// Native-only: it runs whole macro projects for seconds.
#[test]
fn a_column_formula_of_a_table_follows_a_cut_input_into_new_rows() {
    for way in ["s.Range(\"E1\").Cut s.Range(\"F1\")", "s.Range(\"E1\").Insert -4161"] {
        is(&format!(r#"
 Dim s As Object, t As Object
 Set s = Worksheets("Data")
 s.Range("A1:B1").Value = Array("Hours", "Pay")
 s.Range("A2").Value = 2
 s.Range("E1").Value = 100
 Set t = s.ListObjects.Add(1, s.Range("A1:B2"), , 1)
 s.Range("B2").Formula = "=[@Hours]*$E$1"
 {way}
 s.Range("E1").Value = 7
 t.ListRows.Add
 s.Range("A3").Value = 3
 r = s.Range("B2").Value & " " & s.Range("B3").Value
"#), "200 300");
    }
}

/// Find and Replace pass a filtered-out row by; a row or column hidden by hand is passed by only when Find looks in values
/// (Excel 16.0.20729, 1 January 2027).
/// Native-only: it runs whole macro projects for seconds.
#[test]
fn find_passes_hidden_cells_by() {
    is(r#"
 Dim s As Object, i As Long
 Set s = Worksheets("Data")
 s.Cells.Clear
 s.Range("A1:B1").Value = Array("Branch", "Order")
 For i = 2 To 4
  s.Cells(i, 1).Value = IIf(i = 3, "South", "North")
  s.Cells(i, 2).Value = 410
 Next
 s.Range("A1:B4").AutoFilter 1, "North"
 r = s.Range("B2:B4").Find("410", s.Range("B2"), -4123).Address & s.Range("B2:B4").Find("410", s.Range("B2"), -4163).Address
 r = r & (s.Cells.Find("South", , -4123) Is Nothing)
 s.Range("B2:B4").Replace "410", "175"
 s.AutoFilterMode = False
 r = r & " " & s.Range("B3").Value & s.Range("B4").Value
 s.Rows(3).Hidden = True
 r = r & " " & s.Cells.Find("South", , -4123).Address & (s.Cells.Find("South", , -4163) Is Nothing)
 s.Rows(3).Hidden = False
 s.Columns(1).Hidden = True
 r = r & " " & s.Cells.Find("South", , -4123).Address & (s.Cells.Find("South", , -4163) Is Nothing)
"#, "$B$4$B$4True 410175 $A$3True $A$3True");
}
