//! Copies and cuts from one open workbook to another, against what Excel 16.0.20729 answered on 26 December 2026
//! (dc-mlgfi). `fixtures/between-books/questions.bas` holds the questions, `excel.tsv` the answers with the workbooks
//! named Source and Goal, and `known.txt` the parts of an answer that DNA Calc still gives otherwise.
use std::collections::BTreeSet;
use std::fmt::Write as _;

use super::ordinary_macros::run_at;

/// The parts of every line: one for each cell, with the names of its line in front.
fn parts(text: &str) -> BTreeSet<String> {
    let line = |line: &str| {
        let (name, answer) = line.rsplit_once('\t').unwrap_or((line, ""));
        answer.split(" ; ").map(|part| format!("{name}\t{}", part.trim_end())).collect::<Vec<_>>()
    };
    text.lines().filter(|text| !text.is_empty()).flat_map(line).collect()
}

/// Excel's answers for these cases, and ours for the same questions.
fn compare(ask: &str, cases: impl Fn(&str) -> bool, backend: calc_vba::Backend) {
    let ours = run_at(None, include_str!("fixtures/between-books/questions.bas"), &format!("r = {ask}"), backend);
    let excel: String = include_str!("fixtures/between-books/excel.tsv").lines()
        .filter(|line| cases(line.split('\t').next().unwrap_or(""))).flat_map(|line| [line, "\n"]).collect();
    let (found, asked) = (parts(&ours), parts(&excel));
    assert!(found.len() > 5 && asked.len() > 5, "{ours}");
    let known: BTreeSet<String> = include_str!("fixtures/between-books/known.txt").lines()
        .filter(|line| cases(line.trim_start_matches(['+', '-']).split('\t').next().unwrap_or(""))).map(str::to_owned).collect();
    let differences: BTreeSet<String> = asked.difference(&found).map(|part| format!("-{part}"))
        .chain(found.difference(&asked).map(|part| format!("+{part}"))).collect();
    let mut wrong = String::new();
    for part in differences.symmetric_difference(&known) {
        let _ = writeln!(wrong, "{}{part}", if known.contains(part) { "no longer differs: " } else { "" });
    }
    assert!(wrong.is_empty(), "in Excel (-) and here (+):\n{wrong}");
}

/// Native-only: it runs whole macro projects for seconds.
#[test]
fn copies_as_excel_does() {
    compare("AskCopies()", |case| case.starts_with("copy"), calc_vba::Backend::Jit);
}

/// Native-only: it runs whole macro projects for seconds.
#[test]
fn pastes_special_as_excel_does() {
    compare("AskSpecials()", |case| case.starts_with("special") || case.starts_with("link"), calc_vba::Backend::Interpreter);
}

/// Native-only: it runs whole macro projects for seconds.
#[test]
fn cuts_as_excel_does() {
    compare("AskCuts()", |case| case.starts_with("cut") && case != "cut a table", calc_vba::Backend::Jit);
}

/// Native-only: it runs whole macro projects for seconds.
#[test]
fn tables_and_columns_as_excel_does() {
    compare("AskTables()", |case| case == "cut a table" || case == "whole column", calc_vba::Backend::Interpreter);
}

/// Native-only: it runs whole macro projects for seconds.
#[test]
fn copies_hyperlinks_as_excel_does() {
    compare("AskLinks()", |case| case == "hyperlinks", calc_vba::Backend::Jit);
}

/// Native-only: it runs whole macro projects for seconds.
#[test]
fn copies_tables_as_excel_does() {
    compare("AskTableCopies()", |case| case == "tables", calc_vba::Backend::Jit);
}

/// dc-c2k3y: links follow what moves in the other open workbook, as references inside one workbook do.
///
/// Native-only: it runs whole macro projects for seconds.
#[test]
fn links_follow_changes_of_the_other_workbook() {
    let told = run_at(None, include_str!("fixtures/between-books/questions.bas"), "r = AskFollowing()", calc_vba::Backend::Jit);
    assert_eq!(told, include_str!("fixtures/between-books/following.txt"));
}

/// Sheets that are copied together read each other in the workbook they come to, also where that has a sheet of the same
/// name: not only formulas but drop-downs, lists, sparklines, rules, colors and text boxes (group-payment and group-limit of
/// the reviewer's findings).
///
/// Native-only: it runs whole macro projects for seconds.
#[test]
fn everything_on_sheets_copied_together_reads_the_copies() {
    let body = r#"
Dim s, t, a, b, d, f, box, trend, there, round
Set s = ThisWorkbook.Worksheets("Data"): Set there = ThisWorkbook.Worksheets("Results")
there.Range("B2").Value2 = 7: there.Range("B3").Value2 = 15: there.Range("C5").Value2 = 1: there.Range("D5").Value2 = 50
there.Range("E1").Value2 = "New": there.Range("E2").Value2 = "Paid"
s.Range("A1").Value2 = 40: s.Range("B1").Formula = "=Results!C5*10"
Set d = s.DropDowns.Add(10, 40, 70, 20): d.LinkedCell = "Results!$C$5": d.ListFillRange = "Results!$E$1:$E$2"
s.Range("A1").Validation.Add xlValidateWholeNumber, xlValidAlertStop, xlBetween, "1", "=Results!$D$5"
s.Range("A1").FormatConditions.Add(xlExpression, , "=A1<=Results!$D$5").Interior.Color = 65280
Set box = s.TextBoxes.Add(180, 90, 80, 20): box.Formula = "=Results!$D$5"
Set trend = s.Range("C1").SparklineGroups.Add(1, "Results!B2:B3")
Set b = Workbooks.Add(xlWBATWorksheet): Set a = b.Worksheets(1): a.Name = "HERE"
a.Range("C5").Formula = "=6*7": a.Range("D5").Value2 = 90: a.Range("E1").Value2 = "Old": a.Range("E2").Value2 = "Sent"
ThisWorkbook.Worksheets(Array("Data", "Results")).Copy PLACE:=a
Set s = b.Worksheets("Data"): Set t = b.Worksheets(s.Index + 1)
there.Range("D5").Value2 = 92: t.Range("D5").Value2 = 15
Application.CalculateFullRebuild
s.DropDowns(1).Value = 2
For round = 1 To 2
Application.CalculateFullRebuild
Set d = s.DropDowns(1)
r = r & t.Range("C5").Value2 & " " & a.Range("C5").Formula & " " & s.Range("B1").Value2 & " " & d.List(2) & " " & s.Range("A1").Validation.Value
r = r & " " & (s.Range("A1").DisplayFormat.Interior.Color = 65280) & " " & s.TextBoxes(1).Text & " " & (s.Range("C1").SparklineGroups(1).SourceData = trend_of(t.Name)) & ";"
If round = 1 Then
f = ThisWorkbook.Path & "\together.xlsx": b.SaveCopyAs f
Set b = Workbooks.Open(f): Set s = b.Worksheets("Data"): Set t = b.Worksheets(s.Index + 1): Set a = b.Worksheets("HERE")
End If
Next
"#;
    let once = "2 =6*7 20 Paid False False 15 True;";
    for here in ["Archive", "Results"] {
        for place in ["Before", "After"] {
            for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
                let name = if here == "Results" { "'Results (2)'!B2:B3" } else { "Results!B2:B3" };
                let body = body.replace("HERE", here).replace("PLACE", place).replace("trend_of(t.Name)", &format!("\"{name}\""));
                let told = super::ordinary_macros::run_with("", &body, backend);
                assert_eq!(told, once.repeat(2), "{place} {here}, {backend:?}");
            }
        }
    }
}
