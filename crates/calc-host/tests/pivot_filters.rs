//! Label, value and Top 10 filters of a PivotTable against Excel 16.0.20625 (tests/fixtures/pivot/filters, dc-2y7n7).

// Case names are fixed identities of the form `<bead>__<case>`.
#![allow(non_snake_case)]

#[allow(dead_code)]
#[path = "../../calc-doc/tests/cdoc_m1_1_support/mod.rs"]
mod existing_wire_support;

use calc_host::value::{CellKey, CoreRef, GridArea};
use calc_host::{
    HostOptions, HostSession, MemorySource, OpenPolicy, PackageRead, PivotCondition, PivotRule, PivotTest,
    PivotTop, ProjectedValue, ProjectionRequest, project,
};
use existing_wire_support::d1::{part_text, replace_part};
use std::sync::Arc;
use super::pivot_m5::{commit, refresh, saved};

const PLAIN: &[u8] = include_bytes!("fixtures/pivot/filters/plain.xlsx");
const EXCEL: &str = include_str!("fixtures/pivot/filters/excel.tsv");
const PART: &str = "xl/pivotTables/pivotTable1.xml";

struct Case {
    name: &'static str,
    cells: &'static str,
    filters: &'static str,
    row_items: &'static str,
    fields: &'static str,
}

fn cases() -> Vec<Case> {
    EXCEL.lines().skip(1).map(|line| {
        let mut columns = line.split('\t');
        let mut next = || columns.next().unwrap();
        Case { name: next(), cells: next(), filters: next(), row_items: next(), fields: next() }
    }).collect()
}

fn open(bytes: &[u8]) -> HostSession {
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(bytes.to_vec()));
    HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap()
}

fn area(book: &HostSession) -> GridArea {
    book.host().model().definitions().pivots().tables().next().unwrap().area
}

fn cell(book: &HostSession, at: CellKey) -> String {
    let page = project(book.host(), &ProjectionRequest { cells: vec![at] }).unwrap();
    let value = match page.cells()[0].value() {
        ProjectedValue::Literal(value) => value.clone(),
        ProjectedValue::Calculated { value, .. } => value.clone(),
        _ => return String::new(),
    };
    match value.core_ref() {
        CoreRef::Number(number) => number.to_string(),
        CoreRef::Text(text) => String::from_utf16_lossy(text.utf16_code_units()),
        _ => String::new(),
    }
}

/// The shown cells in the form of the captures: the range, then each row's cells.
fn shown(book: &HostSession) -> String {
    let area = area(book);
    let (first, last) = (area.first(), area.last());
    let name = |at: CellKey| format!("{}{}", char::from(b'A' + (at.column() - 1) as u8), at.row());
    let rows: Vec<String> = (first.row()..=last.row()).map(|row| {
        (first.column()..=last.column())
            .map(|column| cell(book, CellKey::new(first.sheet(), row, column).unwrap()))
            .collect::<Vec<_>>()
            .join("|")
    }).collect();
    format!("{}:{}: {}", name(first), name(last), rows.join(" / "))
}

/// The tags of an element `name` in `xml`, each with its attributes in one order and without the namespace and the
/// filter's number, which counts on through a session of Excel. Excel leaves out an index of 0.
fn tags(xml: &str, name: &str) -> Vec<String> {
    let Some(from) = xml.find(&format!("<{name}")) else { return Vec::new() };
    let to = xml[from..].find(&format!("</{name}>")).unwrap() + from;
    xml[from..to].split('<').filter(|tag| !tag.is_empty() && !tag.starts_with('/')).map(|tag| {
        let mut words: Vec<_> = tag.trim_end_matches(['>', '/']).split(' ')
            .filter(|word| !word.starts_with("xmlns") && !word.starts_with("id=") && *word != "v=\"0\"")
            .collect();
        words[1..].sort_unstable();
        words.join(" ")
    }).collect()
}

fn arrow(book: &HostSession) -> CellKey {
    CellKey::new(area(book).first().sheet(), 5, 1).unwrap()
}

fn set(book: &mut HostSession, field: usize, rule: Option<PivotRule>) {
    let edits = calc_host::prepare_pivot_rule(book.host(), arrow(book), field, rule).unwrap().unwrap();
    commit(book, edits);
}

fn label(test: PivotTest, operand: &str, upper: Option<&str>) -> PivotRule {
    PivotRule::Label(PivotCondition { test, operand: operand.into(), upper: upper.map(str::to_owned) })
}

fn value(measure: u32, test: PivotTest, operand: &str, upper: Option<&str>) -> PivotRule {
    PivotRule::Value { measure, condition: PivotCondition { test, operand: operand.into(), upper: upper.map(str::to_owned) } }
}

fn top(by: PivotTop, smallest: bool, amount: &str) -> PivotRule {
    PivotRule::Top { measure: 0, by, smallest, amount: amount.into() }
}

/// The filters of a capture, by field.
fn rules(name: &str) -> Vec<(usize, PivotRule)> {
    use PivotTest::*;
    if name == "both" {
        return vec![(0, value(1, Greater, "500", None)), (1, label(Begins, "B", None))];
    }
    let (rest, level) = name.rsplit_once('-').unwrap();
    let inner = level == "inner";
    let pick = |outer, within| if inner { within } else { outer };
    let rule = match rest {
        "label-equals" => label(Equal, pick("South", "Banana"), None),
        "label-not-equal" => label(NotEqual, pick("South", "Banana"), None),
        "label-begins" => label(Begins, pick("S", "B"), None),
        "label-contains" => label(Contains, pick("th", "an"), None),
        "label-greater" => label(Greater, pick("North", "Apple"), None),
        "label-between" => label(Between, pick("F", "B"), Some(pick("T", "Bz"))),
        "value-equals" => value(0, Equal, pick("21", "11"), None),
        "value-greater" => value(0, Greater, pick("50", "20"), None),
        "value-between" => value(0, Between, pick("50", "10"), Some(pick("100", "30"))),
        "value-top-items" => top(PivotTop::Items, false, "2"),
        "value-top-percent" => top(PivotTop::Percent, false, "50"),
        "value-top-sum" => top(PivotTop::Sum, false, pick("150", "30")),
        "value-bottom-items" => top(PivotTop::Items, true, "1"),
        other => panic!("{other}"),
    };
    vec![(usize::from(inner), rule)]
}

#[test]
/// Native-only: opens the Excel-saved workbook file of the fixture set.
fn dc_2y7n7__every_filter_shows_and_saves_what_excel_does() {
    let mut plain = open(PLAIN);
    let whole = shown(&plain);
    refresh(&mut plain).unwrap();
    assert_eq!(shown(&plain), whole);
    for case in cases() {
        let mut book = open(PLAIN);
        for (field, rule) in rules(case.name) {
            set(&mut book, field, Some(rule));
        }
        assert_eq!(shown(&book), case.cells, "{}", case.name);
        let file = saved(&mut book);
        let part = part_text(&file, PART);
        let mut ours = tags(&part, "filters");
        let mut excel = tags(case.filters, "filters");
        if case.name == "both" {
            ours.sort();
            excel.sort();
        }
        assert_eq!(ours, excel, "{}", case.name);
        assert_eq!(tags(&part, "rowItems"), tags(case.row_items, "rowItems"), "{}", case.name);
        assert_eq!(tags(&part, "pivotFields"), tags(case.fields, "pivotFields"), "{}", case.name);

        // The saved file keeps the filter, a refresh follows it, and without it the table is whole again.
        let mut again = open(&file);
        assert_eq!(shown(&again), case.cells, "{}", case.name);
        for (field, rule) in rules(case.name) {
            let choices = calc_host::pivot_field_choices(again.host(), arrow(&again), Some(field)).unwrap();
            assert_eq!(choices.rules, [rule], "{}", case.name);
            set(&mut again, field, None);
        }
        assert_eq!(shown(&again), shown(&open(PLAIN)), "{}", case.name);
        assert_eq!(tags(&part_text(&saved(&mut again), PART), "filters"), Vec::<String>::new());
    }
}

#[test]
/// Native-only: opens the Excel-saved workbook file of the fixture set.
fn dc_2y7n7__a_refresh_follows_the_filter_that_excel_saved() {
    let plain = part_text(PLAIN, PART);
    let element = |name: &str| {
        let from = plain.find(&format!("<{name}")).unwrap();
        let close = format!("</{name}>");
        plain[from..].split_once(&close).unwrap().0.to_owned() + &close
    };
    for case in cases() {
        let range = case.cells.split(": ").next().unwrap();
        let part = plain
            .replacen(&element("rowItems"), case.row_items, 1)
            .replacen(&element("pivotFields"), case.fields, 1)
            .replacen("ref=\"A3:G22\"", &format!("ref=\"{range}\""), 1)
            .replacen("<extLst>", &format!("{}<extLst>", case.filters), 1);
        let mut book = open(&replace_part(PLAIN, PART, part.as_bytes()));
        refresh(&mut book).unwrap();
        assert_eq!(shown(&book), case.cells, "{}", case.name);
    }
}

/// Region on the rows, one field on the columns, one value field; every field in its own column.
const CROSS: &[u8] = include_bytes!("fixtures/pivot/m5-structure/base-range.xlsx");

/// What Excel 16.0.20625 shows and saves for such a table (23 December 2026, dc-2y7n7).
#[test]
/// Native-only: opens the Excel-saved workbook file of the fixture set.
fn dc_2y7n7__a_filter_that_leaves_nothing_shows_what_excel_does() {
    let nothing = || label(PivotTest::Begins, "zz", None);
    let whole = shown(&open(CROSS));
    let lines: Vec<Vec<&str>> = whole.split_once(": ").unwrap().1.split(" / ").map(|line| line.split('|').collect()).collect();
    let (value, across, down) = (lines[0][0], lines[0][1], lines[1][0]);
    let empty = format!("{value}|{across} / {down}|Grand Total / Grand Total|");
    let arrows = |book: &HostSession| -> Vec<(CellKey, usize)> {
        calc_host::pivot_arrows(book.host(), area(book).first().sheet()).into_iter().map(|arrow| (arrow.at, arrow.fields[0])).collect()
    };
    let apply = |book: &mut HostSession, field: usize, rule: Option<PivotRule>| {
        let at = arrows(book).into_iter().find(|arrow| arrow.1 == field).unwrap().0;
        let edits = calc_host::prepare_pivot_rule(book.host(), at, field, rule).unwrap().unwrap();
        commit(book, edits);
    };
    let table = open(CROSS).host().model().definitions().pivots().tables().next().unwrap().clone();
    let (row, column) = (table.row_fields[0] as usize, table.column_fields[0] as usize);
    let rows: Vec<&str> = lines[2..].iter().map(|line| line[0]).collect();
    let kept_rows = format!("{value}|{across} / {down}|Grand Total / {}", rows.iter().map(|name| format!("{name}|")).collect::<Vec<_>>().join(" / "));
    let kept_columns = format!("{} / {} / Grand Total{}", lines[0].join("|"), lines[1].join("|"), "|".repeat(lines[0].len() - 1));
    let most = || self::value(0, PivotTest::Greater, "1e9", None);
    let grand = "<rowItems count=\"1\"><i t=\"grand\"><x/></i></rowItems>";
    for (rules, expected, row_items) in [
        (vec![(row, nothing())], &empty, Some(grand)),
        (vec![(column, nothing())], &empty, Some(grand)),
        (vec![(row, nothing()), (column, nothing())], &empty, Some(grand)),
        (vec![(column, most())], &kept_rows, None),
        (vec![(row, most())], &kept_columns, Some(grand)),
    ] {
        let mut book = open(CROSS);
        for (field, rule) in rules.clone() {
            apply(&mut book, field, Some(rule));
        }
        let now = shown(&book);
        assert_eq!(now.split_once(": ").unwrap().1, expected.as_str(), "{rules:?}");
        let file = saved(&mut book);
        let part = part_text(&file, PART);
        if let Some(items) = row_items {
            assert_eq!(tags(&part, "rowItems"), tags(items, "rowItems"), "{rules:?}");
        }
        if *expected != kept_columns {
            assert_eq!(tags(&part, "colItems"), tags("<colItems count=\"1\"><i t=\"grand\"><x/></i></colItems>", "colItems"), "{rules:?}");
        }
        // It opens again, stays the same after a refresh, and is whole again without the filters.
        let mut again = open(&file);
        assert_eq!(shown(&again), now);
        refresh(&mut again).unwrap();
        assert_eq!(shown(&again), now, "{rules:?}");
        for (field, _) in rules {
            apply(&mut again, field, None);
        }
        assert_eq!(shown(&again), whole);
    }
}

#[test]
/// Native-only: opens the Excel-saved workbook file of the fixture set.
fn dc_2y7n7__two_value_filters_run_in_the_order_they_were_set() {
    let outer = (0, value(0, PivotTest::Greater, "50", None));
    let inner = (1, value(0, PivotTest::Greater, "20", None));
    // North has 57 in all and 23 in its largest item.
    for (rules, north) in [([outer.clone(), inner.clone()], true), ([inner, outer], false)] {
        let mut book = open(PLAIN);
        for (field, rule) in rules.clone() {
            set(&mut book, field, Some(rule));
        }
        let now = shown(&book);
        assert_eq!(now.contains("North"), north, "{now}");
        assert!(now.contains("South") && !now.contains("East"), "{now}");
        let file = saved(&mut book);
        let filters: Vec<String> = part_text(&file, PART).split("<filter ").skip(1)
            .map(|filter| filter.split(" iMeasureFld").next().unwrap().to_owned()).collect();
        let expected: Vec<String> = rules.iter().zip(1..)
            .map(|((field, _), id)| format!("fld=\"{field}\" type=\"valueGreaterThan\" evalOrder=\"-1\" id=\"{id}\"")).collect();
        assert_eq!(filters, expected);
        let mut again = open(&file);
        refresh(&mut again).unwrap();
        assert_eq!(shown(&again), now);
    }
}
