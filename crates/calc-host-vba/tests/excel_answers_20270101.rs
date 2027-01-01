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
