//! Excel's answers of 1 January 2027 (Excel for Windows 16.0.20729.20116, region en-ZA), asked by macro, where DNA Calc
//! differed.
use super::ordinary_macros::run_at;

fn is(body: &str, answer: &str) {
    assert_eq!(run_at(None, "", body, calc_vba::Backend::Jit), answer, "{body}");
}

/// Native-only: it runs whole macro projects for seconds.
#[test]
fn remove_subtotals_keeps_a_row_that_only_uses_one() {
    for formula in ["=SUBTOTAL(9,B3)*2", "=(SUBTOTAL(9,B3))*2", "=B3*2"] {
        is(&format!(r#"
 With Worksheets("Data")
  .Range("A1:C1").Value = Array("Area", "Sold", "Double")
  .Range("A2:B2").Value = Array("East", 7)
  .Range("A3:B3").Value = Array("East", 11)
  .Range("A4:B4").Value = Array("West", 23)
  .Range("A1:C4").Subtotal 1, xlSum, Array(2), True, False, True
  .Range("C3").Formula = "{formula}"
  .Range("G3").Value = "note"
  .Range("G1").Formula = "=B3"
  r = .Range("B7").Value & " "
  .Range("A1:C7").RemoveSubtotal
  r = r & .Range("B3").Value & .Range("C3").Formula & .Range("C3").Value & " " & .Range("G1").Value & .Range("G3").Value & " " & Join(Application.Transpose(.Range("A1:A7").Value), ",")
 End With
"#), &format!("41 11{formula}22 11note Area,East,East,West,,,"));
    }
}

/// Native-only: it runs whole macro projects for seconds.
#[test]
fn a_hidden_total_follows_its_input() {
    for way in [r#".Range("D1").Cut .Range("E1")"#, r#".Range("D1").Insert xlShiftToRight"#, r#".Columns("D").Insert"#] {
        is(&format!(r#"
 Dim t As Object
 With Worksheets("Data")
  .Range("A1").Value = "Count": .Range("A2").Value = 7: .Range("D1").Value = 100
  Set t = .ListObjects.Add(xlSrcRange, .Range("A1:A2"), , xlYes)
  t.Name = "Birds"
  .Range("A6").Formula = "=SUM(Birds[Count])+$D$1"
  t.ShowTotals = True
  .Range("A3").Formula = "=SUM(Birds[Count])+$D$1"
  r = .Range("A3").Formula & .Range("A3").Value
  t.ShowTotals = False
  {way}
  .Range("D1").Value = 3
  t.ShowTotals = True
  r = r & " " & .Range("A3").Formula & .Range("A3").Value
 End With
"#), "=SUM([Count])+$D$1107 =SUM([Count])+$E$1107");
    }
}

/// Native-only: it runs whole macro projects for seconds.
#[test]
fn a_time_just_before_midnight_belongs_to_the_day_it_rounds_to() {
    for (last, answer) in [
        ("46022.999997", "2/1 3/2 none/0 4/7 2,3/3 4/7 none/0 2/1 0:0:0 day 1"),
        ("46022.999994", "2/1 3/2 4/7 none/0 2,3,4/10 none/0 4/7 2/1 23:59:59 day 31"),
    ] {
        is(&format!(r#"
 Dim g As Variant, k As Long, shown As String
 With Worksheets("Data")
  .Range("A1").Value = "Seen": .Range("B1").Value = "Count"
  .Range("A2").Value2 = 46022: .Range("A3").Value2 = 46022.5: .Range("A4").Value2 = {last}
  .Range("B2").Value = 1: .Range("B3").Value = 2: .Range("B4").Value = 7
  .Range("A2:A4").NumberFormat = "yyyy-mm-dd hh:mm:ss.000"
  .Range("D1").Formula = "=SUBTOTAL(109,B2:B4)"
  For Each g In Array("3|12/31/2025 0:0:0", "3|12/31/2025 12:0:0", "3|12/31/2025 23:0:0", "3|1/1/2026 0:0:0", "2|12/31/2025", "2|1/1/2026", "4|12/31/2025 23:59:0", "4|12/31/2025 0:0:0")
   .Range("A1:B4").AutoFilter 1, , xlFilterValues, Array(CLng(Split(g, "|")(0)), Split(g, "|")(1))
   shown = ""
   For k = 2 To 4
    If Not .Rows(k).Hidden Then shown = shown & IIf(shown = "", "", ",") & k
   Next
   If shown = "" Then shown = "none"
   r = r & shown & "/" & .Range("D1").Value & " "
  Next
  .Range("F1").Formula = "=HOUR(A4)&"":""&MINUTE(A4)&"":""&SECOND(A4)&"" day ""&DAY(A4)"
  r = r & .Range("F1").Value
 End With
"#), answer);
    }
}

/// Native-only: it runs whole macro projects for seconds.
#[test]
fn a_list_with_an_empty_cell_takes_no_zero() {
    // For B1 blank, 0, =0, =7-7, ="", 77 and 11; in the second half Ignore Blank is on.
    for (cell, answer) in [
        ("", "FFFFFFT TFFFFFT"),
        ("0", "TTTTFFT TTTTFFT"),
        ("=1-1", "TTTTFFT TTTTFFT"),
        ("=\"\"\"\"", "FFFFTFT TFFFTFT"),
    ] {
        is(&format!(r#"
 Dim ignore As Variant, entry As Variant
 With Worksheets("Data")
  .Range("A1").Value = 11: .Range("A3").Value = 23
  .Range("A2").Formula = "{cell}"
  .Range("B1").Validation.Add xlValidateList, xlValidAlertStop, xlBetween, "=$A$1:$A$3"
  For Each ignore In Array(False, True)
   .Range("B1").Validation.IgnoreBlank = ignore
   For Each entry In Array("", "0", "=0", "=7-7", "=""""", "77", "11")
    If entry = "" Then .Range("B1").ClearContents Else .Range("B1").Formula = entry
    r = r & Left(CStr(.Range("B1").Validation.Value), 1)
   Next
   If Not ignore Then r = r & " "
  Next
 End With
"#), answer);
    }
}

/// Native-only: it runs whole macro projects for seconds.
#[test]
fn autofill_fills_the_rows_that_a_filter_hides() {
    // Rows 3, 5 and 8 are hidden.
    let list = r#"
 Dim k As Long
 With Worksheets("Data")
  .Range("A1:B1").Value = Array("Keep", "Value")
  For k = 2 To 10
   .Cells(k, 1).Value = IIf(k = 3 Or k = 5 Or k = 8, "no", "yes")
  Next
"#;
    for (set, edit, answer) in [
        (r#".Range("B2").Value = 17"#, r#".Range("B2").AutoFill .Range("B2:B10"), 0"#, "17,17,17,17,17,17,17,17,17"),
        (r#".Range("B2").Value = 17"#, r#".Range("B2").AutoFill .Range("B2:B10"), 2"#, "17,18,19,20,21,22,23,24,25"),
        (r#".Range("B2").Value = 17: .Range("B4").Value = 19"#, r#".Range("B2:B4").AutoFill .Range("B2:B10"), 0"#, "17,,19,21,,23,25,,27"),
        (r#".Range("B2").Value = 17: .Range("B4").Value = 19"#, r#".Range("B2:B4").AutoFill .Range("B2:B10"), 1"#, "17,,19,17,,19,17,,19"),
        (r#".Range("B6").Value = 17: .Range("B7").Value = 19"#, r#".Range("B6:B7").AutoFill .Range("B6:B10"), 0"#, ",,,,17,19,21,23,25"),
        (r#".Range("B2").Value = 17"#, r#".Range("B2:B10").FillDown"#, "17,,17,,17,17,,17,17"),
    ] {
        is(&format!("{list}\n  {set}\n  .Range(\"A1:B10\").AutoFilter 1, \"yes\"\n  {edit}\n  r = Join(Application.Transpose(.Range(\"B2:B10\").Value), \",\")\n End With\n"), answer);
    }
}

/// Native-only: it runs whole macro projects for seconds.
#[test]
fn commands_on_lists_go_by_values_and_by_what_shows() {
    // Remove Duplicates goes by the value, not by the text shown.
    is(r#"
 With Worksheets("Data")
  .Range("A1").Value = "N"
  .Range("A2:A6").Value = Application.Transpose(Array(1.01, 1.02, 3, 1.01, 1.03))
  .Range("A2:A6").NumberFormat = "0"
  .Range("A1:A6").RemoveDuplicates 1, xlYes
  r = Join(Application.Transpose(.Range("A1:A6").Value), ",")
 End With
"#, "N,1.01,1.02,3,1.03,");
    // Subtotal's label has the text of the cell's own format, and the row hidden by hand stays hidden until they go.
    is(r#"
 With Worksheets("Data")
  .Range("A1:B1").Value = Array("Till", "Sold")
  .Range("A2:B2").Value = Array(1, 5): .Range("A3:B3").Value = Array(1, 7): .Range("A4:B4").Value = Array(2, 3)
  .Range("A2:A4").NumberFormat = """Till ""0"
  .Rows(3).Hidden = True
  .Range("A1:B4").Subtotal 1, xlSum, Array(2), True, False, True
  r = .Range("A4").Value & " " & .Rows(3).Hidden
  .Range("A1:B7").RemoveSubtotal
  r = r & " " & .Rows(3).Hidden
 End With
"#, "Till 1 Total True False");
    // Advanced Filter empties everything under the headings of its output first, its own list too.
    is(r#"
 With Worksheets("Data")
  .Range("A1:B1").Value = Array("Order", "Sold")
  .Range("A5:B5").Value = Array("Order", "Sold")
  .Range("A6:B6").Value = Array("a", 1): .Range("A7:B7").Value = Array("b", 2)
  .Range("A12").Value = "note"
  .Range("A5:B7").AdvancedFilter xlFilterCopy, , .Range("A1:B1")
  r = .Range("A1").Value & .Range("B1").Value & Application.CountA(.Range("A2:B20"))
 End With
"#, "OrderSold0");
    // Its copies look like the list.
    is(r#"
 With Worksheets("Data")
  .Range("A1").Value = "Sold": .Range("A1").Font.Italic = True
  .Range("A2").Value = 20
  With .Range("A2")
   .NumberFormat = "0.00": .Font.Bold = True: .Font.Color = 200: .Interior.Color = 65535: .Borders(xlEdgeBottom).LineStyle = xlContinuous: .HorizontalAlignment = xlCenter
  End With
  .Range("A1:A2").AdvancedFilter xlFilterCopy, , .Range("F1")
  With .Range("F2")
   r = .Text & .NumberFormat & .Font.Bold & .Font.Color & " " & .Interior.Color & " " & .Borders(xlEdgeBottom).LineStyle & .HorizontalAlignment
  End With
  r = r & .Range("F1").Font.Italic
 End With
"#, "20.000.00True200 65535 1-4108True");
    // A sort from one cell takes the list to its end, and only its rows that show.
    is(r#"
 With Worksheets("Data")
  .Range("A1").Value = "N"
  .Range("A2:A6").Value = Application.Transpose(Array(9, 4, 8, 1, 3))
  .Range("B1").Value = "K"
  .Range("B2:B6").Value = Application.Transpose(Array("y", "n", "y", "y", "n"))
  .Range("A1:B6").AutoFilter 2, "y"
  .Range("A2").Sort .Range("A2"), xlAscending, , , , , , xlYes
  r = Join(Application.Transpose(.Range("A1:A6").Value), ",")
 End With
"#, "N,1,4,8,9,3");
}

/// Native-only: it runs whole macro projects for seconds.
#[test]
fn a_subtotal_of_another_open_workbook_leaves_out_what_its_own_would() {
    is(r#"
 Dim other As Object, s As Object, f As Variant
 Set other = Workbooks.Add
 Set s = other.Worksheets(1)
 s.Range("A1").Value = "N": s.Range("A2").Value = 5: s.Range("A3").Value = 2: s.Range("A4").Value = 8
 s.Range("A5").Formula = "=SUBTOTAL(9,A2:A4)"
 f = "'[" & other.Name & "]" & s.Name & "'!$A$2:$A$5)"
 With ThisWorkbook.Worksheets("Data")
  .Range("D1").Formula = "=SUBTOTAL(9," & f
  .Range("D2").Formula = "=SUBTOTAL(109," & f
  .Range("D3").Formula = "=AGGREGATE(9,3," & f
  Application.Calculate
  r = .Range("D1").Value & " " & .Range("D2").Value & " " & .Range("D3").Value
  s.Rows(4).Hidden = True
  Application.CalculateFull
  r = r & ", " & .Range("D1").Value & " " & .Range("D2").Value & " " & .Range("D3").Value
  s.Rows(4).Hidden = False
  s.Range("A1:A4").AutoFilter 1, "5"
  Application.CalculateFull
  r = r & ", " & .Range("D1").Value & " " & .Range("D2").Value & " " & .Range("D3").Value
 End With
 other.Close False
"#, "15 15 15, 15 7 7, 5 5 5");
}

/// Native-only: it runs whole macro projects for seconds.
#[test]
fn a_filter_by_font_colour_goes_by_the_font() {
    is(r#"
 With Worksheets("Data")
  .Range("A1").Value = "N": .Range("A2").Value = -5: .Range("A3").Value = 4
  .Range("A2:A3").NumberFormat = "0;[Red]-0"
  .Range("A1:A3").AutoFilter 1, 255, xlFilterFontColor
  r = .Rows(2).Hidden & .Rows(3).Hidden
  .AutoFilterMode = False
  .Range("A3").Font.Color = 255
  .Range("A1:A3").AutoFilter 1, 255, xlFilterFontColor
  r = r & .Rows(2).Hidden & .Rows(3).Hidden
 End With
"#, "TrueTrueTrueFalse");
}

/// Native-only: it runs whole macro projects for seconds.
#[test]
fn what_macros_write_to_cells() {
    // A value for a cell under a merged one is dropped.
    is(r#"
 With Worksheets("Data")
  .Range("B2").Value = 1200
  .Range("B2:C2").Merge
  .Range("C2").Value = 1380
  r = IsEmpty(.Range("C2").Value) & Application.Sum(.Range("B2:C2"))
  .Range("B2:C2").UnMerge
  r = r & IsEmpty(.Range("C2").Value)
 End With
"#, "True1200True");
    // A number as formula text has 15 digits.
    is(r#"
 With Worksheets("Data")
  .Range("A1").Value2 = 2 / 3
  r = .Range("A1").Formula & " " & .Range("A1").Formula2
  .Range("A1").Formula = .Range("A1").Formula
  r = r & " " & (.Range("A1").Value2 = 2 / 3)
 End With
"#, "0.666666666666667 0.666666666666667 False");
    // Only the older error names are errors when written as a formula.
    is(r##"
 With Worksheets("Data")
  .Range("A1").Formula = "#CALC!": .Range("A2").Formula = "#SPILL!": .Range("A3").Formula = "#N/A"
  r = TypeName(.Range("A1").Value) & TypeName(.Range("A2").Value) & TypeName(.Range("A3").Value)
 End With
"##, "StringStringError");
    // A data table's input follows an inserted row, an inserted cell and a cut.
    is(r#"
 With Worksheets("Data")
  .Range("B3").Value = 2
  .Range("E1").Formula = "=B3*10"
  .Range("D2").Value = 5: .Range("D3").Value = 6
  .Range("D1:E3").Table , .Range("B3")
  .Rows(1).Insert
  .Range("B4").Cut .Range("B7")
  Application.Calculate
  r = .Range("E3").Formula & .Range("E3").Value & " " & .Range("E4").Value
 End With
"#, "=TABLE(,B7)50 60");
}

/// Native-only: it runs whole macro projects for seconds.
#[test]
fn a_rule_judges_by_fifteen_digits_and_its_blanks() {
    is(r#"
 With Worksheets("Data")
  .Range("C2").Value2 = 114.99999999999999
  .Range("A1:A2").Value = 115
  .Range("A1").Validation.Add 1, 1, 8, "=$C$2"
  .Range("A2").Validation.Add 2, 1, 8, "=$C$2"
  r = .Range("A1").Validation.Value & .Range("A2").Validation.Value & Evaluate("115<=Data!C2")
  .Range("C2").Value2 = 115
  .Range("A1:A2").Value2 = 115.00000000000001
  r = r & " " & .Range("A1").Validation.Value & .Range("A2").Validation.Value
 End With
"#, "TrueTrueTrue FalseTrue");
    is(r#"
 Dim blank As Variant, k As Long
 With Worksheets("Data")
  .Range("A2").Value = 0: .Range("A3").Value = 1: .Range("A4").NumberFormat = "@": .Range("A4").Value = "0": .Range("A5").Formula = "="""""
  For Each blank In Array(False, True)
   With .Range("A1:A5").Validation
    .Delete
    .Add 3, 1, 1, "0,1"
    .IgnoreBlank = blank
   End With
   For k = 1 To 5
    r = r & IIf(.Cells(k, 1).Validation.Value, "T", "F")
   Next
   r = r & " "
  Next
 End With
 r = Trim(r)
"#, "FTTTF TTTTF");
}

/// Native-only: it runs whole macro projects for seconds.
#[test]
fn paste_link_names_the_cells_as_they_stood_at_the_copy() {
    // Excel's Insert puts the copied cells in, so the column is inserted after the copy by its own command.
    is(r#"
 With Worksheets("Data")
  .Range("B1").Value = 5: .Range("B2").Value = 7
  .Range("B1:B2").Copy
  .Columns("A").Insert
  .Range("F1").Select
  .Paste , True
  r = .Range("F1").Formula & .Range("F2").Formula
 End With
"#, "=B1=B2");
}

/// What stands under a table within its columns gives way to a total row that shows, and moves up again when it goes;
/// what stands beside them stays. Native-only: it runs whole macro projects for seconds.
#[test]
fn a_total_row_pushes_down_what_stands_below_it() {
    is(r#"
 Dim t As Object
 With Worksheets("Data")
  .Range("A1").Value = "Count": .Range("A2").Value = 7: .Range("D1").Value = 100
  Set t = .ListObjects.Add(xlSrcRange, .Range("A1:A2"), , xlYes)
  t.Name = "Birds"
  .Range("A6").Formula = "=SUM(Birds[Count])+$D$1": .Range("B6").Value = "beside"
  t.ShowTotals = True
  r = "[" & .Range("A6").Formula & "]" & .Range("A7").Formula & .Range("A7").Value & .Range("B6").Value & .Range("B7").Value
  t.ShowTotals = False
  r = r & " [" & .Range("A7").Formula & "]" & .Range("A6").Formula & .Range("A6").Value & .Range("A3").Formula
 End With
"#, "[]=SUM(Birds[Count])+$D$1107beside []=SUM(Birds[Count])+$D$1107");
    // Also right under the table, with a formula elsewhere that reads the cells, and with another table below.
    is(r#"
 Dim t As Object, k As Long
 With Worksheets("Data")
  .Range("A1:B1").Value = Array("Name", "Count"): .Range("A2:B2").Value = Array("Tern", 7)
  .Range("A3").Value = "under": .Range("F1").Formula = "=A3&B7"
  Set t = .ListObjects.Add(xlSrcRange, .Range("A1:B2"), , xlYes)
  .Range("A6:B6").Value = Array("Other", "Sum"): .Range("A7:B7").Value = Array("x", 5)
  .ListObjects.Add(xlSrcRange, .Range("A6:B7"), , xlYes).Name = "Below"
  For k = 1 To 2
   t.ShowTotals = (k = 1)
   r = r & t.Range.Address & .ListObjects("Below").Range.Address & .Range("F1").Formula & .Range("F1").Value & .Range("A3").Value & .Range("A4").Value & " "
  Next
 End With
 r = Trim(r)
"#, "$A$1:$B$3$A$7:$B$8=A4&B8under5Totalunder $A$1:$B$2$A$6:$B$7=A3&B7under5under");
}

/// The cells of a total row that shows have the number format of their column, and nothing else of the looks or rules of
/// the data above; a rule on the data stays one.
/// Our own record, not Excel's. Native-only: it runs whole macro projects for seconds.
#[test]
fn a_total_row_has_no_rule_of_the_data() {
    is(r#"
 Dim t As Object
 With Worksheets("Data")
  .Range("A1").Value = "Count": .Range("A2").Value = 7: .Range("A3").Value = 8
  .Range("A3").Font.Bold = True: .Range("A2:A3").NumberFormat = "0.00"
  .Range("A2:A3").Validation.Add xlValidateWholeNumber, xlValidAlertStop, xlLess, "9"
  .Range("A2:A3").FormatConditions.Add xlCellValue, xlGreater, "7"
  .Range("A6").Value = "x": .Range("A6").Font.Italic = True
  Set t = .ListObjects.Add(xlSrcRange, .Range("A1:A3"), , xlYes)
  t.ShowTotals = True
  r = .Cells.SpecialCells(xlCellTypeAllValidation).Address & .Range("A2").FormatConditions(1).AppliesTo.Address & .Range("A4").Font.Bold & .Range("A4").Text & .Range("A6").Font.Italic & .Range("A7").Font.Italic & .Range("A7").Value
 End With
"#, "$A$2:$A$3$A$2:$A$3False15.00FalseTruex");
}

/// A `Comment` in a variable is the note, wherever a sort takes it, while its Parent still names the cell where it was.
/// Native-only: it runs whole macro projects for seconds.
#[test]
fn a_held_comment_follows_its_note_in_a_sort() {
    is(r#"
 Dim held As Comment, other As Comment
 With Worksheets("Data")
  .Range("A1").Value = "b": .Range("A2").Value = "c": .Range("A3").Value = "a": .Range("A4").Value = "d"
  Set held = .Range("A2").AddComment("first")
  Set other = .Range("A3").AddComment("second")
  .Range("A1:A4").Sort .Range("A1"), xlAscending, , , , , , xlNo
  held.Text "changed"
  r = .Range("A3").Comment.Text & "," & .Range("A1").Comment.Text & "," & (.Range("A2").Comment Is Nothing) & "," & held.Parent.Address & "," & held.Text
  other.Delete
  r = r & "," & .Comments.Count & .Comments(1).Parent.Address
 End With
"#, "changed,second,True,$A$2,changed,1$A$3");
}
