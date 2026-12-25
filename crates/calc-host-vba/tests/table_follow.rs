//! Which formulas follow a table that grows, when a formula fills a whole column, and which formulas under a table
//! make a total row, against Excel's own answers (dc-p1ef1): `fixtures/table-follow/answers.tsv` holds what Excel
//! 16.0.20625 says. Every case starts from a new workbook with the table T in A1:C5.
use super::ordinary_macros::run_with;

const PARTS: &str = r#"
Private book As Object, s As Object, t As Object, said As String
Private Sub Say(ByVal label As String, ByVal question As String, ByVal answer As Variant)
 said = said & label & vbTab & question & vbTab & answer & vbLf
End Sub
Private Sub Done(ByVal label As String)
 Say label, "done", IIf(Err.Number = 0, "done", "refused " & Err.Description)
 Err.Clear
End Sub
Private Sub Typing(ByVal onOff As Boolean)
 Application.AutoCorrect.AutoExpandListRange = onOff: Application.AutoCorrect.AutoFillFormulasInLists = onOff
End Sub
Private Sub NewSheet()
 Dim i, f, c, o
 Typing False
 Set book = Application.Workbooks.Add(): Set s = book.Worksheets(1): s.Name = "S"
 s.Range("A1").Value2 = "Item": s.Range("B1").Value2 = "Qty": s.Range("C1").Value2 = "Rate"
 For i = 1 To 4
  s.Cells(i + 1, 1).Value2 = "i" & i: s.Cells(i + 1, 2).Value2 = i: s.Cells(i + 1, 3).Value2 = 10 * i
 Next
 Set t = s.ListObjects.Add(1, s.Range("A1:C5"), , 1): t.Name = "T"
 f = Array("SUM(B2:B5)", "SUM(B3:B5)", "SUM(B1:B5)", "SUM(A2:C5)", "SUM(B2:E5)", "SUM(B2:B4)", "SUM($B$2:$B$5)", "SUM(B2:B5,C2:C5)", "B5")
 For i = 0 To 8
  s.Cells(i + 1, 7).Formula = "=" & f(i)
 Next
 book.Names.Add "Whole", "=S!$B$2:$B$5"
 s.Range("J2:J3").FormatConditions.Add 2, 0, "=SUM($B$2:$B$5)>3"
 s.Range("L2").Validation.Add 3, 1, 1, "=$A$2:$A$5"
 Set o = s.ChartObjects().Add(400, 200, 200, 120): o.Chart.ChartType = 51
 Do While o.Chart.SeriesCollection().Count > 0
  o.Chart.SeriesCollection(1).Delete
 Loop
 o.Chart.SeriesCollection().NewSeries
 o.Chart.SeriesCollection(1).Values = s.Range("B2:B5")
 Typing True
End Sub
Private Sub State(ByVal label As String)
 Dim i
 Done label
 Say label, "table", t.Range.Address(False, False)
 For i = 1 To 9
  Say label, "G" & i, s.Cells(i, 7).Formula
 Next
 Say label, "name", book.Names("Whole").RefersTo
 Say label, "condition", s.Range("J2").FormatConditions(1).Formula1
 Say label, "list", s.Range("L2").Validation.Formula1
 Say label, "chart", s.ChartObjects(1).Chart.SeriesCollection(1).Formula
 book.Close False
End Sub
Private Sub Fill(ByVal cell As String, ByVal f As String, ByVal had As String)
 Dim label, i, text
 NewSheet
 label = f & " in " & cell & " of a column that is: " & had
 t.Resize s.Range("A1:D5")
 If had <> "empty" Then s.Range("D2:D5").Formula = "=[@Rate]+1"
 If had = "formula and one of its own" Then
  Application.AutoCorrect.AutoFillFormulasInLists = False
  s.Range("D3").Value2 = 99
  Application.AutoCorrect.AutoFillFormulasInLists = True
 End If
 s.Range(cell).Formula = f
 Done label
 For i = 2 To 5
  text = text & " | " & s.Cells(i, 4).Formula
 Next
 Say label, "D2:D5", Mid(text, 4)
 book.Close False
End Sub
Private Sub Under(ByVal f As String)
 Dim label
 NewSheet
 label = "under Qty " & f
 s.Range("B6").Formula = f
 Done label
 Say label, "table", t.Range.Address(False, False) & " totals " & t.ShowTotals & " rows " & t.ListRows.Count
 Say label, "A6:C6", s.Range("A6").Formula & " | " & s.Range("B6").Formula & " | " & s.Range("C6").Formula
 book.Close False
End Sub
"#;

const CASES: &str = r#" On Error Resume Next
 Dim cell, f, had
 Call NewSheet: s.Range("B6").Value2 = 5: State "typed under"
 Call NewSheet: t.Resize s.Range("A1:C7"): State "resize"
 Call NewSheet: t.ListRows.Add: State "ListRows.Add"
 Call NewSheet: s.Range("B2:B3").Copy s.Range("B6"): State "pasted under"
 Call NewSheet: t.ShowTotals = True: t.ListRows.Add: State "total row on, then a row at the end"
 For Each cell In Array("D2", "D4")
  For Each f In Array("=B5", "=B2", "=SUM(B2:B5)", "=SUM($B$2:$B$5)", "=[@Qty]*2", "=ROWS(T)", "=1+1", "=NOW()")
   For Each had In Array("empty", "formula", "formula and one of its own")
    Fill cell, f, had
   Next
  Next
 Next
 For Each f In Array("=SUM(B2:B5)", "=SUM(T[Qty])", "=SUBTOTAL(109,T[Qty])", "=SUBTOTAL(109,B2:B5)", "=COUNTA(T[Item])", "=B5", "=ROWS(T)", "=SUM(T[Rate])", "=AVERAGE(B2:B5)", "=SUM(B2:B4)")
  Under f
 Next
 r = said"#;

/// Native-only: the macros run in the native backend.
#[test]
fn dc_p1ef1__formulas_follow_a_growing_table_as_in_excel() {
    let excel: Vec<&str> = include_str!("fixtures/table-follow/answers.tsv").lines().skip(1).collect();
    let said = run_with(PARTS, CASES, calc_vba::Backend::Jit);
    let ours: Vec<&str> = said.lines().collect();
    let wrong: Vec<String> = (0..excel.len().max(ours.len()))
        .map(|line| (excel.get(line).copied().unwrap_or_default().trim_end(), ours.get(line).copied().unwrap_or_default().trim_end()))
        .filter(|(excel, ours)| excel != ours)
        .map(|(excel, ours)| format!("Excel: {excel}\nours:  {ours}"))
        .collect();
    assert!(wrong.is_empty(), "{} of {} answers differ:\n{}", wrong.len(), excel.len(), wrong.join("\n"));
}
