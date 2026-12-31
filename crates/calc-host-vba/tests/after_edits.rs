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
fn a_fill_and_one_copied_row_leave_the_rows_that_a_filter_hides() {
    let list = r#"
 Dim s As Object
 Set s = Worksheets("Data")
 s.Range("A1:B1").Value = Array("Review", "Action")
 s.Range("A2").Value = "OK": s.Range("B2").Value = "Pay"
 s.Range("A3").Value = "Hold": s.Range("B3").Value = "Block"
 s.Range("A4").Value = "OK": s.Range("B4").Value = "Wait"
 s.Range("A1:B4").AutoFilter 1, "OK"
"#;
    for edit in [
        "s.Range(\"B2\").AutoFill s.Range(\"B2:B4\")",
        "s.Range(\"B2:B4\").FillDown",
        "s.Range(\"B2\").Copy s.Range(\"B2:B4\")",
        "s.Range(\"B2\").Copy: s.Range(\"B2:B4\").PasteSpecial -4163",
    ] {
        is(&format!("{list}\n {edit}\n r = s.Range(\"B2\").Value & s.Range(\"B3\").Value & s.Range(\"B4\").Value\n"), "PayBlockPay");
    }
    // Without a filter every row takes it.
    is(&format!("{list}\n s.AutoFilterMode = False\n s.Range(\"B2\").Copy s.Range(\"B2:B4\")\n r = s.Range(\"B3\").Value\n"), "Pay");
}
