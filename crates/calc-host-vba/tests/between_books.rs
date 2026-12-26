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
