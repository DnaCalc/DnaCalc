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

/// A name of the workbook that comes along with a copied or moved sheet reads the sheet's own table, as its formulas do,
/// where the other workbook has a table of that name (copied-revenue of the reviewer's findings).
///
/// Native-only: it runs whole macro projects for seconds.
#[test]
fn a_name_that_comes_along_reads_the_table_that_came_with_it() {
    let body = r#"
Dim source, s, b, d, f, round
Set source = Workbooks.Add(xlWBATWorksheet): Set s = source.Worksheets(1): s.Name = "Data": source.Worksheets.Add After:=s
s.Range("A1").Value2 = "Amount": s.Range("A2").Value2 = 17: s.Range("A3").Value2 = 19
s.ListObjects.Add(xlSrcRange, s.Range("A1:A3"), , xlYes).Name = "Sales"
s.Range("E1").Value2 = "Amount": s.Range("E2").Value2 = 500: s.Range("E3").Value2 = 300
s.ListObjects.Add(xlSrcRange, s.Range("E1:E3"), , xlYes).Name = "SECOND"
source.Names.Add "Revenue", "=SUM(Sales[Amount])": source.Names.Add "Twice", "=Revenue*2": source.Names.Add "Costs", "=SUM(SECOND)"
source.Names.Add "Marked", "=Sales[Amount]"
s.Names.Add "LocalRevenue", "=SUM(Sales[Amount])"
s.Range("C1").Formula2 = "=SUM(Sales[Amount])": s.Range("C2").Formula2 = "=LocalRevenue": s.Range("C3").Formula2 = "=Revenue"
s.Range("C4").Formula2 = "=Twice": s.Range("C5").Formula2 = "=Costs"
s.Range("A2:A3").FormatConditions.Add xlExpression, , "=$A2=MAX(Marked)"
Set b = Workbooks.Add(xlWBATWorksheet): Set d = b.Worksheets(1): d.Name = "Archive"
d.Range("A1").Value2 = "Amount": d.Range("A2").Value2 = 80: d.Range("A3").Value2 = 11
d.ListObjects.Add(xlSrcRange, d.Range("A1:A3"), , xlYes).Name = "Sales"
THERE
s.WAY After:=d: Set s = b.Worksheets("Data")
Application.CalculateFullRebuild
s.Range("A3").Value2 = 31: d.Range("A2").Value2 = 60
For round = 1 To 2
r = r & s.Range("C1").Text & " " & s.Range("C2").Text & " " & s.Range("C3").Text & " " & s.Range("C4").Text & " " & s.Range("C5").Text & " " & d.Range("C1").Text
r = r & " " & (b.Names("Marked").RefersTo = "=" & s.Range("A2").ListObject.Name & "[Amount]") & ";"
If round = 1 Then f = ThisWorkbook.Path & "\done.xlsx": b.SaveCopyAs f: Set b = Workbooks.Open(f): Set d = b.Worksheets("Archive"): Set s = b.Worksheets("Data"): Application.CalculateFullRebuild
Next
"#;
    // The other workbook's own name of the same spelling goes on reading the archive.
    let held = r#"b.Names.Add "Revenue", "=SUM(Sales[Amount])": d.Range("C1").Formula2 = "=Revenue""#;
    for way in ["Copy", "Move"] {
        for second in ["Costly", "Sales3"] {
            for (there, archive) in [("", ""), (held, "71")] {
                for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
                    let body = body.replace("WAY", way).replace("SECOND", second).replace("THERE", there);
                    let told = super::ordinary_macros::run_with("", &body, backend);
                    assert_eq!(told, format!("48 48 48 96 800 {archive} True;").repeat(2), "{way}, {second}, {there:?}, {backend:?}");
                }
            }
        }
    }
}
