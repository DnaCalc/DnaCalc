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

/// The other workbook's name of the same spelling means something else when only the case of a text differs, which EXACT
/// tells apart. A name or a function in capitals means the same (price-code of the reviewer's findings).
///
/// Native-only: it runs whole macro projects for seconds.
#[test]
fn a_name_with_another_text_is_another_name() {
    let body = r#"
Dim source, s, b, d, f, round
Set source = Workbooks.Add(xlWBATWorksheet): Set s = source.Worksheets(1): s.Name = "Data": source.Worksheets.Add After:=s
source.Names.Add "Rate", "=2"
source.Names.Add "Code", "=OURS": source.Names.Add "Again", "=Code"
s.Range("A1").Value2 = 75: s.Range("B1").Formula2 = "=IF(EXACT(INDEX(Code,1),""Ab""),A1,0)": s.Range("C1").Formula2 = "=IF(EXACT(INDEX(Again,1),""Ab""),A1,0)"
s.Range("A1").Validation.Add xlValidateCustom, xlValidAlertStop, xlBetween, "=EXACT(INDEX(Again,1),""Ab"")"
Set b = Workbooks.Add(xlWBATWorksheet): Set d = b.Worksheets(1): d.Name = "Orders"
b.Names.Add "Rate", "=2"
b.Names.Add "Code", "=THEIRS": d.Range("B1").Formula2 = "=INDEX(Code,1)"
s.Copy After:=d: Set s = b.Worksheets("Data"): Application.CalculateFullRebuild: s.Range("A1").Value2 = 94
For round = 1 To 2
r = r & s.Range("B1").Text & " " & s.Range("C1").Text & " " & s.Range("A1").Validation.Value & " " & d.Range("B1").Text & " " & s.Names.Count & ";"
If round = 1 Then f = ThisWorkbook.Path & "\done.xlsx": b.SaveCopyAs f: Set b = Workbooks.Open(f): Set d = b.Worksheets("Orders"): Set s = b.Worksheets("Data"): Application.CalculateFullRebuild
Next
"#;
    for (ours, theirs, answer) in [
        (r#"""Ab"""#, r#"""AB"""#, "94 94 True AB 1;"),
        (r#"""Ab"""#, r#"""Xy"""#, "94 94 True Xy 1;"),
        (r#"""Ab"""#, r#"""Ab"""#, "94 94 True Ab 0;"),
        (r#"IF(Rate=2,""Ab"",""Straße"")"#, r#"IF(Rate=2,""Ab"",""Strasse"")"#, "94 94 True Ab 1;"),
        (r#"{""Ab"",""x""}"#, r#"{""aB"",""x""}"#, "94 94 True aB 1;"),
        (r#"IF(Rate=2,""Ab"",SUM(A1:B2 B1:B3))"#, r#"IF(Rate=2,""Ab"",SUM(A1:B2,B1:B3))"#, "94 94 True Ab 1;"),
        (r#"IF(Rate=2,""Ab"",TRUE)"#, r#"if(RATE=2,""Ab"",true)"#, "94 94 True Ab 0;"),
    ] {
        for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
            let told = super::ordinary_macros::run_with("", &body.replace("OURS", ours).replace("THEIRS", theirs), backend);
            assert_eq!(told, answer.repeat(2), "{ours}, {theirs}, {backend:?}");
        }
    }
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

/// Sheets copied together take a name of the workbook they come to for theirs, also where it reads the original (Excel
/// 16.0.20729, 1 January 2027).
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
            assert_eq!(told, "23 23 46 5 23;".repeat(2), "{place}, {backend:?}");
        }
    }
}

/// The rules, colors and text boxes of a sheet read the sheet that came with it also where no cell of theirs does.
///
/// Native-only: it runs whole macro projects for seconds.
#[test]
fn rules_read_a_sheet_that_came_with_theirs() {
    let body = r#"
Dim s, t, a, b, how, c
For how = 1 To 2
Set a = Workbooks.Add(xlWBATWorksheet): a.Worksheets(1).Name = "Rules": Set s = a.Worksheets(1): Set t = a.Worksheets.Add(After:=s): t.Name = "Limits": a.Worksheets.Add After:=t
t.Range("D5").Value2 = 50: s.Range("A1").Value2 = 40
s.Range("A1").Validation.Add xlValidateWholeNumber, xlValidAlertStop, xlBetween, "1", "=Limits!$D$5"
s.Range("A1").FormatConditions.Add(xlExpression, , "=A1<=Limits!$D$5").Interior.Color = 65280
Set c = s.Range("B1:B3").FormatConditions.AddColorScale(2)
c.ColorScaleCriteria(1).Type = xlConditionValueFormula: c.ColorScaleCriteria(1).Value = "=Limits!$D$5"
s.TextBoxes.Add(180, 90, 80, 20).Formula = "=Limits!$D$5"
Set b = Workbooks.Add(xlWBATWorksheet)
If how = 1 Then
a.Worksheets(Array("Rules", "Limits")).Copy Before:=b.Worksheets(1)
Else
a.Worksheets(Array("Rules", "Limits")).Move Before:=b.Worksheets(1)
End If
Set s = b.Worksheets("Rules"): b.Worksheets("Limits").Range("D5").Value2 = 15: Application.CalculateFull
r = r & s.Range("A1").Validation.Formula2 & " " & s.Range("A1").Validation.Value & " " & s.Range("A1").FormatConditions(1).Formula1 & " "
r = r & s.Range("B1").FormatConditions(1).ColorScaleCriteria(1).Value & " " & s.TextBoxes(1).Text & ";"
Next
"#;
    let once = "=Limits!$D$5 False =A1<=Limits!$D$5 =Limits!$D$5 15;";
    assert_eq!(super::ordinary_macros::run_with("", body, calc_vba::Backend::Jit), once.repeat(2));
}

/// The sheet of the limits goes to another workbook: cells and text boxes follow it there, validations and conditional
/// formats lose the cell (Excel 16.0.20729, 1 January 2027, `limit-moved-away`).
///
/// Native-only: it runs whole macro projects for seconds.
#[test]
fn a_rule_loses_a_limit_that_moves_to_another_workbook() {
    let body = r#"
Dim m, l, b, moved, box, k
Set b = Workbooks.Add(xlWBATWorksheet): Set m = b.Worksheets(1): m.Name = "Main"
Set l = b.Worksheets.Add(After:=m): l.Name = "Limits": l.Range("D5").Value = 100
m.Range("A1").Formula = "=Limits!$D$5": m.Range("B1").Value = 50
m.Range("B1").Validation.Add xlValidateWholeNumber, xlValidAlertStop, xlLessEqual, "=Limits!$D$5"
m.Range("C1").Value = 500: m.Range("C1").FormatConditions.Add xlCellValue, xlGreater, "=Limits!$D$5"
m.Range("D1").Value = 50: m.Range("D1").Validation.Add xlValidateWholeNumber, xlValidAlertStop, xlLessEqual, "=Main!$C$1"
m.Range("E1").Value = 100: m.Range("E1").Validation.Add xlValidateList, xlValidAlertStop, , "=Limits!$D$5:$D$6"
Set box = m.TextBoxes.Add(20, 60, 100, 20): box.Formula = "=Limits!$D$5"
m.Activate: l.Move: Set moved = ActiveWorkbook
k = "[" & moved.Name & "]"
r = Replace(m.Range("A1").Formula, k, "[B]") & " " & m.Range("A1").Text & ";" & Replace(m.Range("B1").Validation.Formula1, k, "[B]") & " " & m.Range("B1").Validation.Value
m.Range("B1").Value = 500
r = r & " " & m.Range("B1").Validation.Value & ";" & Replace(m.Range("C1").FormatConditions(1).Formula1, k, "[B]") & ";" & Replace(box.Formula, k, "[B]") & " " & box.Text
r = r & ";" & m.Range("D1").Validation.Formula1 & " " & m.Range("D1").Validation.Value & " " & m.Range("E1").Validation.Value
"#;
    // Excel was not asked about D1 and the list in E1.
    let excel = "=[B]Limits!$D$5 100;=[B]Limits!#REF! False False;=[B]Limits!#REF!;[B]Limits!$D$5  100;=Main!$C$1 True False";
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        assert_eq!(super::ordinary_macros::run_with("", body, backend), excel, "{backend:?}");
    }
}

/// Sheets with rules, and the sheet that these read, go to another workbook one by one and together, as in Excel 16.0.20729 on
/// 1 January 2027. A rule stays behind where the sheet that it reads doesn't come with it.
///
/// Native-only: it runs whole macro projects for seconds.
#[test]
fn rules_go_with_their_sheets_as_in_excel() {
    let code = include_str!("fixtures/rules-moved/RulesMoved.bas").split_once("Option Explicit").expect("the code follows its header").1;
    let read = "Open ThisWorkbook.Path & Application.PathSeparator & \"rules-moved-answers.txt\" For Input As #7: r = Input(LOF(7), #7): Close #7";
    // The first line names the program and the country.
    let lines = |text: &str| text.lines().skip(1).map(str::trim_end).filter(|line| !line.is_empty()).map(str::to_owned).collect::<Vec<_>>();
    let excel = lines(include_str!("fixtures/rules-moved/excel.tsv"));
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let ours = lines(&super::ordinary_macros::run_plain(code, &format!("Call RunRulesMoved: {read}"), backend));
        assert_eq!(ours, excel, "{backend:?}");
    }
}
