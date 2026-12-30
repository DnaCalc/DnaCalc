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

/// A copied sheet doesn't change what the names of the workbook it comes to mean: one that reads the original goes on
/// reading it (live-price of the reviewer's findings). A move takes the cell along, and the name follows.
///
/// Native-only: it runs whole macro projects for seconds.
#[test]
fn a_copied_sheet_leaves_the_names_of_the_other_workbook_alone() {
    let body = r#"
Dim source, prices, b, q, link, f, round
Set source = Workbooks.Add(xlWBATWorksheet): Set prices = source.Worksheets(1): prices.Name = "Data": prices.Range("A1").Value2 = 17
source.Worksheets.Add: source.SaveAs ThisWorkbook.Path & "\rates.xlsx", xlOpenXMLWorkbook
Set b = Workbooks.Add(xlWBATWorksheet): Set q = b.Worksheets(1): q.Name = "HERE"
link = "=[rates.xlsx]Data!$A$1"
q.Range("B1").Formula = link
q.Names.Add "OwnPrice", link: q.Range("C1").Formula = "=OwnPrice"
b.Names.Add "LivePrice", link: q.Range("D1").Formula = "=LivePrice"
b.Names.Add "Twice", "=LivePrice*2": q.Range("E1").Formula = "=Twice"
prices.WAY PLACE:=q
Application.CalculateFullRebuild
b.Worksheets(3 - q.Index).Range("A1").Value2 = 75
If "WAY" = "Copy" Then prices.Range("A1").Value2 = 23
For round = 1 To 2
Application.CalculateFullRebuild
r = r & q.Range("B1").Value2 & " " & q.Range("C1").Value2 & " " & q.Range("D1").Value2 & " " & q.Range("E1").Value2 & " " & (b.Names("LivePrice").RefersTo = link) & ";"
If round = 1 Then f = ThisWorkbook.Path & "\orders.xlsx": b.SaveCopyAs f: Set b = Workbooks.Open(f): Set q = b.Worksheets("HERE")
Next
"#;
    for (way, once) in [("Copy", "23 23 23 46 True;"), ("Move", "75 75 75 150 False;")] {
        for here in ["Orders", "Data"] {
            for place in ["Before", "After"] {
                for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
                    let body = body.replace("WAY", way).replace("HERE", here).replace("PLACE", place);
                    let told = super::ordinary_macros::run_with("", &body, backend);
                    assert_eq!(told, once.repeat(2), "{way} {place} {here}, {backend:?}");
                }
            }
        }
    }
}

/// Sheets copied together read each other through a name too, where the workbook they come to has a name spelled like it that
/// reads the original: that one stays, and the copies have their own.
///
/// Native-only: it runs whole macro projects for seconds.
#[test]
fn sheets_copied_together_and_the_name_that_is_there_already() {
    let body = r#"
Dim s, there, b, q, f, round
Set s = ThisWorkbook.Worksheets("Data"): Set there = ThisWorkbook.Worksheets("Results"): there.Range("A1").Value2 = 17
ThisWorkbook.Names.Add "Price", "=Results!$A$1": ThisWorkbook.Names.Add "Twice", "=Price*2": ThisWorkbook.Names.Add "Fixed", "=5"
s.Range("B1").Formula = "=Price": s.Range("C1").Formula = "=Twice": s.Range("D1").Formula = "=Fixed": there.Range("B1").Formula = "=Price"
Set b = Workbooks.Add(xlWBATWorksheet): Set q = b.Worksheets(1): q.Name = "Orders"
b.Names.Add "Price", "=[" & ThisWorkbook.Name & "]Results!$A$1": b.Names.Add "Fixed", "=5": q.Range("B1").Formula = "=Price": q.Range("C1").Formula = "=[" & ThisWorkbook.Name & "]Results!$A$1"
ThisWorkbook.Worksheets(Array("Data", "Results")).Copy PLACE:=q
Application.CalculateFullRebuild
b.Worksheets("Results").Range("A1").Value2 = 75: there.Range("A1").Value2 = 23
For round = 1 To 2
Application.CalculateFullRebuild
r = r & b.Worksheets("Orders").Range("B1").Value2 & " " & b.Worksheets("Data").Range("B1").Value2 & " " & b.Worksheets("Data").Range("C1").Value2
r = r & " " & b.Worksheets("Data").Range("D1").Value2 & " " & b.Worksheets("Results").Range("B1").Value2 & ";"
If round = 1 Then f = ThisWorkbook.Path & "\both.xlsx": b.SaveCopyAs f: Set b = Workbooks.Open(f)
Next
"#;
    for place in ["Before", "After"] {
        for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
            let told = super::ordinary_macros::run_with("", &body.replace("PLACE", place), backend);
            assert_eq!(told, "23 75 150 5 75;".repeat(2), "{place}, {backend:?}");
        }
    }
}
