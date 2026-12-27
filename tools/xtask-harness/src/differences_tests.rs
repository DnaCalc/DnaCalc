use super::*;

fn cause(id: &str, functions: &[&str], pattern: Match) -> Cause {
    Cause {
        id: id.to_owned(),
        decision: Decision::Repair,
        functions: functions.iter().map(|f| (*f).to_owned()).collect(),
        bead: "dc-x".to_owned(),
        cases: 1,
        decided: "2026-12-27".to_owned(),
        reader: "Text.".to_owned(),
        why: String::new(),
        r#match: vec![pattern],
    }
}

fn row(function: &str, formula: &str) -> Row {
    Row { function: function.to_owned(), formula: formula.to_owned(), case: "set 0001".to_owned(), ..Row::default() }
}

#[test]
fn the_corpus_count_is_renewed_in_place() {
    let text = "a\n   1 of 2 formula cells (commit abc).\nb\n";
    let counts = json!({"pass": 78_382, "formula_cells": 1_078_392});
    let text = with_corpus_count(text, &counts, "0123456789abcdef").unwrap();
    assert_eq!(text, "a\n   78,382 of 1,078,392 formula cells (commit 012345678).\nb\n");
}

#[test]
fn a_pattern_fits_the_whole_text_with_any_text_for_a_star() {
    for (pattern, text, wanted) in [
        ("a", "a", true),
        ("a", "ab", false),
        ("*", "", true),
        ("*WEEKNUM(*,99)", "=0*WEEKNUM(1,1)+WEEKNUM(41000,99)", true),
        ("*WEEKNUM(*,99)", "=WEEKNUM(41000,99)+1", false),
        ("a*a", "a", false),
        ("a*b*c", "axbxc", true),
    ] {
        assert_eq!(fits(pattern, text), wanted, "{pattern} on {text}");
    }
}

/// December 2026: ten differences of WEEKNUM stood under SUM, because their formulas also call SUM.
#[test]
fn a_difference_stands_under_the_function_at_fault() {
    let weeknum = Match { formula: Some("*WEEKNUM(*,99)".into()), ..Match::default() };
    let causes = [cause("weeknum-99", &["WEEKNUM"], weeknum)];
    let mut rows = [row("SUM", "=0*SUM(EDATE({0;0},1))+WEEKNUM(41000,99)"), row("SUM", "=SUM(G1,G2)")];
    explain(&mut rows, &causes);
    assert_eq!((rows[0].cause.as_str(), rows[0].function.as_str()), ("weeknum-99", "WEEKNUM"));
    assert_eq!((rows[1].cause.as_str(), rows[1].function.as_str()), (NEW, "SUM"));
}

#[test]
fn the_list_reads_back_as_written() {
    let rows = vec![row("SUM", "=SUM(1)"), row("ABS", "=ABS(1)"), row("SUM", "=SUM(1)")];
    let read = read_list(&write_list(rows)).unwrap();
    assert_eq!(read.iter().map(|r| r.function.as_str()).collect::<Vec<_>>(), ["ABS", "SUM"]);
    assert!(read_list("function\n").is_err());
}

#[test]
fn answers_have_a_kind_and_name_no_folder() {
    let one = 1f64.to_bits();
    let hex = |bits: u64| format!("0x{bits:016x}");
    assert_eq!(kind(&hex(one), &hex(one + 1)), "last-bit");
    assert_eq!(kind(&hex(one), &hex(2f64.to_bits())), "number");
    assert_eq!(kind(&hex(1), &hex(1 | 1 << 63)), "last-bit");
    assert_eq!(kind(&hex(one), "error:Num"), "other");
    assert_eq!(kind(&hex(one), "fault:NotModeled"), "refused");
    let secret = json!({"value": "text:D:\\Work\\Somebody\\", "spill": null});
    assert_eq!(answer(&secret), "names a folder, not shown");
    assert_eq!(outermost("=1+_xlfn.TAKE(A1:B2,1)"), "TAKE");
}

#[test]
fn a_bank_row_becomes_a_formula_only_when_it_differs() {
    let mut row = json!({"function": "MOD", "id": "7", "source": "s.json", "args": ["0x4014000000000000", "text:a\"b", "bool:TRUE"],
        "expected": "0x3ff0000000000000", "actual": "0x3ff0000000000000"});
    assert_eq!(from_bank(&row), None);
    row["actual"] = json!("error:Num");
    let found = from_bank(&row).unwrap();
    assert_eq!((found.formula.as_str(), found.kind.as_str()), ("=MOD(5,\"a\"\"b\",TRUE)", "other"));
}

/// 31 cells of the corpus are formulas Excel refuses to take, and DNA Calc refuses them too.
#[test]
fn a_formula_both_refuse_is_no_difference() {
    let triage = json!({"cells": [
        {"sheet": "S", "row": 1, "column": 1, "verdict": "agreed_rejection"},
        {"sheet": "S", "row": 2, "column": 1, "verdict": "matched"},
        {"sheet": "S", "row": 3, "column": 1, "verdict": "matched", "circular_rule": "held"},
        {"sheet": "S", "row": 4, "column": 1, "verdict": "mismatched"}]});
    let capture = json!({"formulas": [{"sheet": "S", "row": 4, "column": 1, "formula": "=SUM(A1)"}], "observations": []});
    let found = from_workbook("w.xlsx", &triage, &capture, &json!({}));
    assert_eq!(found.iter().map(|r| r.kind.as_str()).collect::<Vec<_>>(), ["other"]);
    assert_eq!(found[0].function, "SUM");
}

#[test]
fn what_needs_somebody_is_named_and_the_rest_is_not() {
    let sum = Match { function: Some("SUM".into()), ..Match::default() };
    let causes = [
        cause("held", &["SUM"], sum),
        Cause { bead: "dc-gone".into(), ..cause("closed", &["MOD"], Match { function: Some("MOD".into()), ..Match::default() }) },
        cause("grown", &["EXP"], Match { function: Some("EXP".into()), ..Match::default() }),
        cause("mended", &["LN"], Match { function: Some("LN".into()), ..Match::default() }),
    ];
    let mut rows = [row("SUM", "=SUM(1)"), row("MOD", "=MOD(1,2)"), row("ABS", "=ABS(1)"), row("EXP", "=EXP(1)"), row("EXP", "=EXP(2)")];
    explain(&mut rows, &causes);
    let beads = BTreeMap::from([("dc-x".to_owned(), "open".to_owned()), ("dc-gone".to_owned(), "closed".to_owned())]);
    let lines = needs(&rows, &causes, &beads);
    assert_eq!(lines.len(), 4, "{lines:?}");
    assert!(lines[0].starts_with("ABS: 1 new") && lines[1].starts_with("closed: 1 cases"));
    assert!(lines[2].starts_with("grown: 2 cases") && lines[3].starts_with("mended: no case"));
}

#[test]
fn the_causes_and_the_list_in_the_repository_are_in_order() {
    let causes = read_causes(include_str!("../../../crates/calc-func/difference-causes.json")).unwrap();
    let rows = read_list(include_str!("../../../crates/calc-func/differences.tsv")).unwrap();
    assert!(rows.iter().all(|row| !names_a_folder(&row.excel) && !names_a_folder(&row.case)));
    assert!(causes.iter().all(|cause| cause.decided.starts_with("20")));
}

#[test]
fn a_cause_without_what_its_decision_needs_is_refused() {
    let good = json!({"id": "a", "decision": "repair", "functions": ["SUM"], "bead": "dc-x", "cases": 1, "decided": "2026-12-27",
        "reader": "Text.", "match": [{"case": "x"}]});
    let read = |cause: &Value| read_causes(&json!({"causes": [cause]}).to_string());
    assert!(read(&good).is_ok());
    for (key, value) in [("bead", json!("")), ("reader", json!("")), ("functions", json!([])), ("match", json!([])),
        ("decision", json!("documented")), ("decision", json!("ignored")), ("id", json!("new"))] {
        let mut bad = good.clone();
        bad[key] = value;
        assert!(read(&bad).is_err(), "{key}");
    }
}
