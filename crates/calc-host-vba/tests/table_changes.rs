//! What happens to a table when its rows, columns, header and neighbors change, against Excel's own answers
//! (dc-p1ef1): `fixtures/table-changes/cases.txt` holds the macros, `answers.tsv` what Excel 16.0.20625 says after
//! each of them. Every case starts from the same sheet: the table T with four rows, cells under and beside it, and
//! formulas that read it.
use super::ordinary_macros::run_with;

const PARTS: &str = r#"
Private s As Object, t As Object, said As String, made As String
Private Sub Say(ByVal label As String, ByVal question As String, ByVal answer As Variant)
 said = said & label & vbTab & question & vbTab & answer & vbLf
End Sub
Private Sub Done(ByVal label As String, ByVal question As String)
 Say label, question, IIf(Err.Number = 0, "done", "refused")
 Err.Clear
End Sub
Private Sub NewSheet()
 Dim i
 Set s = ActiveWorkbook.Worksheets("Data"): s.Name = "S": s.Activate
 s.Range("A1:D1").Value2 = Array("Item", "Qty", "Rate", "Total")
 For i = 0 To 3
  s.Cells(i + 2, 1).Value2 = Chr(97 + i): s.Cells(i + 2, 2).Value2 = 2 * i + 1: s.Cells(i + 2, 3).Value2 = 2 * i + 2
 Next
 s.Range("B2:B5").NumberFormat = "0.00": s.Range("A2:A5").Interior.Color = 65535: s.Range("A5").Font.Bold = True
 Application.AutoCorrect.AutoExpandListRange = False: Application.AutoCorrect.AutoFillFormulasInLists = False
 Set t = s.ListObjects.Add(1, s.Range("A1:D5"), , 1): t.Name = "T"
 Application.AutoCorrect.AutoFillFormulasInLists = True
 s.Range("D2:D5").Formula = "=[@Qty]*[@Rate]"
 ' Excel made this of what the script typed beside the table. A total row that was typed moves nothing and has no formats.
 t.Resize s.Range("A1:F5"): t.ShowTotals = True
 s.Range("A6:F6").Clear: s.Range("A7").Value2 = "under"
 s.Range("F1").Value2 = "0": s.Range("E3").Value2 = "beside"
 s.Range("F2:F5").Formula = "=B4"
 Application.AutoCorrect.AutoFillFormulasInLists = False
 s.Range("F4").Formula = "=SUM(B2:B5)": s.Range("F5").Formula = "=ROWS(T)": s.Range("F6").Formula = "=COUNTA([Total])"
 s.Range("F2:F6").NumberFormat = "0.00": s.Range("B6").NumberFormat = "0.00": s.Range("A6").Interior.Color = 65535
 Application.AutoCorrect.AutoExpandListRange = True: Application.AutoCorrect.AutoFillFormulasInLists = True
End Sub
Private Sub Ready()
 s.Range("A7").ClearContents
 Application.AutoCorrect.AutoExpandListRange = False
 s.Range("A6").Value2 = "mine"
 Application.AutoCorrect.AutoExpandListRange = True
 s.Range("K1").Value2 = 100: s.Range("K2").Value2 = 200: s.Range("K3").Value2 = 300: s.Range("K1:K3").Font.Italic = True
End Sub
Private Sub Paste(ByVal target As String, ByVal what As Long)
 s.Range("K1:K3").Copy
 s.Range(target).PasteSpecial what
 Application.CutCopyMode = 0
End Sub
Private Sub State(ByVal label As String, Optional ByVal first As Boolean = True)
 Dim c, text, i
 If first Then Done label, "done"
 Say label, "table", TableOf()
 Say label, "ListRows.Count", CountOf()
 Say label, "DataBodyRange", BodyOf()
 Say label, "InsertRowRange", InsertOf()
 Say label, "headers", HeadersOf()
 For Each c In s.Range("A1:H12").Cells
  If c.Formula <> "" Then text = text & " ; " & c.Address(False, False) & " " & c.Formula & " -> " & c.Text
 Next
 Say label, "cells", Mid(text, 4)
 text = ""
 For Each c In s.Range("A2:B5").Cells
  text = text & " ; " & c.Address(False, False) & " " & c.NumberFormat & " " & c.Interior.ColorIndex & " " & c.Font.Bold
 Next
 Say label, "formats", Mid(text, 4)
 text = ""
 For i = 1 To 9
  If s.Rows(i).Hidden Then text = text & " " & i
 Next
 Say label, "hidden", Mid(text, 2)
End Sub
Private Function TableOf() As String
 TableOf = "error"
 On Error Resume Next
 TableOf = t.Range.Address(False, False)
End Function
Private Function CountOf() As String
 CountOf = "null"
 On Error Resume Next
 CountOf = t.ListRows.Count
End Function
Private Function BodyOf() As String
 BodyOf = "null"
 On Error Resume Next
 If t.DataBodyRange.Count > 0 Then BodyOf = "cells"
End Function
Private Function InsertOf() As String
 InsertOf = "null"
 On Error Resume Next
 If t.InsertRowRange.Count > 0 Then InsertOf = "cells"
End Function
Private Function HeadersOf() As String
 Dim c
 On Error Resume Next
 For Each c In t.ListColumns
  HeadersOf = HeadersOf & IIf(HeadersOf = "", "", " | ") & c.Name
 Next
End Function
Private Function ValidationOf(ByVal area As String) As String
 Dim c, f
 For Each c In s.Range(area).Cells
  f = ""
  On Error Resume Next
  f = c.Validation.Formula1
  On Error GoTo 0
  ValidationOf = ValidationOf & IIf(ValidationOf = "", "", " ; ") & c.Address(False, False) & " " & f
 Next
End Function
Private Sub Rules(ByVal label As String)
 Dim c, text
 For Each c In s.Cells.FormatConditions
  text = text & " ; " & c.AppliesTo.Address(False, False) & " " & c.Formula1
 Next
 Say label, "formats", Mid(text, 4)
 Say label, "validation", ValidationOf("H2:I6")
 Say label, "validation in B", ValidationOf("B2:B6")
End Sub
"#;

/// Here Excel leaves the last pasted value out: the total row covers it. DNA Calc keeps it in a row of its own.
const OURS: &str = "paste over the end, filtered";

/// Native-only: many macros run in the native backend.
#[test]
fn dc_p1ef1__tables_change_as_in_excel() {
    let answers = include_str!("fixtures/table-changes/answers.tsv");
    let mut wrong = Vec::new();
    let mut compared = 0;
    for case in include_str!("fixtures/table-changes/cases.txt").split("# ").skip(1) {
        let (name, body) = case.split_once('\n').expect("a case has a body");
        let body = format!(" On Error Resume Next\n{body}\n r = said");
        let said = run_with(PARTS, &body, calc_vba::Backend::Jit);
        if !said.contains('\t') {
            wrong.push(format!("{name}: {said}"));
        }
        for line in said.lines() {
            let mut parts = line.splitn(3, '\t');
            let [label, question, ours] = [parts.next(), parts.next(), parts.next()].map(Option::unwrap_or_default);
            let start = format!("{label}\t{question}\t");
            let Some(excel) = answers.lines().find_map(|line| line.strip_prefix(&start)) else {
                wrong.push(format!("no answer: {line}"));
                continue;
            };
            compared += 1;
            if label == OURS && matches!(question, "table" | "ListRows.Count" | "cells") {
                assert_ne!(excel, ours, "{label} | {question}");
                continue;
            }
            if excel != ours {
                wrong.push(format!("{label} | {question}\n  Excel {excel}\n  ours  {ours}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{} of {compared} wrong:\n{}", wrong.len(), wrong.join("\n"));
    assert_eq!(compared, answers.lines().count() - 1);
}
