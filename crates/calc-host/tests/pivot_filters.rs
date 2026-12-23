//! Label, value and Top 10 filters of a PivotTable against Excel 16.0.20625 (tests/fixtures/pivot/filters, dc-2y7n7).

// Case names are fixed identities of the form `<bead>__<case>`.
#![allow(non_snake_case)]

#[allow(dead_code)]
#[path = "../../calc-doc/tests/cdoc_m1_1_support/mod.rs"]
mod existing_wire_support;

use calc_host::value::{CellKey, CoreRef, GridArea};
use calc_host::{
    CellEdit, HostOptions, HostSession, HostState, MemorySource, OpenPolicy, PackageRead, PivotCondition, PivotRule, PivotSort,
    PivotTest, PivotTop, ProjectedValue, ProjectionRequest, SkinIntent, project,
};
use existing_wire_support::d1::{part_text, replace_part};
use std::sync::Arc;
use super::pivot_m5::{commit, refresh, saved, set_layout, set_layout_full};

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

pub(super) fn open(bytes: &[u8]) -> HostSession {
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(bytes.to_vec()));
    HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap()
}

fn area(book: &HostSession) -> GridArea {
    book.host().model().definitions().pivots().tables().next().unwrap().area
}

pub(super) fn cell(book: &HostSession, at: CellKey) -> String {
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
    PivotRule::Label(PivotCondition { test, operand: operand.into(), upper: upper.map(str::to_owned), whole_days: false })
}

fn value(measure: u32, test: PivotTest, operand: &str, upper: Option<&str>) -> PivotRule {
    PivotRule::Value { measure, condition: PivotCondition { test, operand: operand.into(), upper: upper.map(str::to_owned), whole_days: false } }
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

/// A new PivotTable at T5 over `lines`, whose first line has the headings and whose last column is summed.
fn made(lines: &str, rows: &[u32], columns: &[u32]) -> HostSession {
    made_with(lines, rows, columns, &["sum"], |_, _| {})
}

/// The same with the last column summed up in each of these ways, after `prepare` has seen the source.
fn made_with(lines: &str, rows: &[u32], columns: &[u32], ways: &[&str], prepare: impl Fn(&mut HostSession, GridArea)) -> HostSession {
    let mut book = open(CROSS);
    // The workbook's own PivotTable stands in the way of helpers that take the first one.
    let host = book.host();
    let own = host.model().definitions().pivots().tables().next().unwrap().area;
    let out = own.first().sheet();
    assert!(book.dispatch(SkinIntent::Edit { edits: vec![CellEdit::Clear { area: own }] }).accepted());
    assert_eq!(book.host().model().definitions().pivots().tables().count(), 0);
    let mut last = CellKey::new(out, 60, 1).unwrap();
    for (row, line) in lines.split(' ').enumerate() {
        for (column, text) in line.split(',').enumerate() {
            last = CellKey::new(out, 60 + row as u32, 1 + column as u32).unwrap();
            assert!(book.dispatch(SkinIntent::EnterCell { at: last, text: text.into() }).accepted());
        }
    }
    prepare(&mut book, GridArea::new(CellKey::new(out, 60, 1).unwrap(), last).unwrap());
    let sheet = String::from_utf16_lossy(book.host().model().sheet_by_id(out).unwrap().name().text().utf16_code_units());
    let receipt = book.dispatch(SkinIntent::Command(calc_host::WorkbookCommand::PivotCreateLayout {
        revision: book.host().revision().get(),
        source: GridArea::new(CellKey::new(out, 60, 1).unwrap(), last).unwrap(),
        destination: format!("'{sheet}'!T5"),
        rows: rows.to_vec(),
        columns: columns.to_vec(),
        values: ways.iter().map(|way| (last.column() - 1, (*way).into())).collect(),
        pages: Vec::new(),
    }));
    assert!(receipt.accepted(), "{receipt:?}");
    book
}

/// The first column of the source as dates.
fn as_dates(book: &mut HostSession, source: GridArea) {
    let column = GridArea::new(source.first(), CellKey::new(source.first().sheet(), source.last().row(), source.first().column()).unwrap());
    let patch = calc_host::FormatPatch { number_format: Some("yyyy-mm-dd".into()), ..Default::default() };
    let receipt = book.dispatch(SkinIntent::Command(calc_host::WorkbookCommand::FormatCells { areas: vec![column.unwrap()], patch }));
    assert!(receipt.accepted(), "{receipt:?}");
}

/// The labels of the rows, without the headers and the grand total.
fn names(book: &HostSession) -> String {
    let text = shown(book);
    let lines: Vec<&str> = text.split_once(": ").unwrap().1.split(" / ").collect();
    let end = lines.iter().position(|line| line.starts_with("Grand Total")).unwrap();
    let start = lines.iter().position(|line| line.starts_with("Row Labels")).unwrap() + 1;
    lines[start..end].iter().map(|line| line.split('|').next().unwrap()).collect::<Vec<_>>().join(" ")
}

fn on_arrow(book: &mut HostSession, field: usize, edits: impl FnOnce(&HostState, CellKey) -> Result<Option<Vec<CellEdit>>, String>) {
    let sheet = area(book).first().sheet();
    let at = calc_host::pivot_arrows(book.host(), sheet).into_iter().find(|arrow| arrow.fields.contains(&field)).unwrap().at;
    let edits = edits(book.host(), at).unwrap().unwrap();
    commit(book, edits);
}

fn sort(book: &mut HostSession, field: usize, descending: bool) {
    on_arrow(book, field, |host, at| calc_host::prepare_pivot_sort(host, at, field, PivotSort::Sorted { descending, by: Some(0) }));
}

fn untick(book: &mut HostSession, field: usize, hidden: &str) {
    on_arrow(book, field, |host, at| {
        let choices = calc_host::pivot_field_choices(host, at, Some(field))?;
        let shown: Vec<usize> = choices.items.iter().filter(|item| !hidden.contains(&item.1)).map(|item| item.0).collect();
        calc_host::prepare_pivot_filter(host, at, field, &shown)
    });
}

/// Excel 16.0.20625, 23 December 2026 (dc-2y7n7): the outer field by its subtotals, the inner one inside each outer
/// item, equal totals by the same rule everywhere, and what is not shown left out before the sort.
#[test]
/// Native-only: opens the Excel-saved workbook file of the fixture set.
fn dc_2y7n7__a_sort_by_value_works_with_two_row_fields_and_unticked_items() {
    let outer = "R,S,N p,u,11 q,u,11 r,u,11";
    let inner = "R,S,N p,u,5 p,v,5 p,x,5 p,y,5 q,v,5 q,w,5 q,x,5 q,y,5 r,u,5 r,w,5 r,y,5";
    let four: String = std::iter::once("R,S,N".to_owned())
        .chain("pqrs".chars().flat_map(|a| "uvwxy".chars().map(move |b| format!(" {a},{b},5")))).collect();
    for (lines, sorts, expected) in [
        (outer, vec![(0, false)], "q u p u r u"),
        (outer, vec![(0, true)], "p u r u q u"),
        (inner, vec![(1, false)], "p v x u y q w x v y r w u y"),
        (inner, vec![(1, true)], "p y x u v q y x v w r u y w"),
        (&four, vec![(0, false), (1, false)], "q w u x v y r w u x v y p w u x v y s w u x v y"),
        (&four, vec![(0, true), (1, true)], "s x u y v w r x u y v w p x u y v w q x u y v w"),
    ] {
        let mut book = made(lines, &[0, 1], &[]);
        for (field, descending) in sorts.clone() {
            sort(&mut book, field, descending);
        }
        assert_eq!(names(&book), expected, "{lines} {sorts:?}");
        let file = saved(&mut book);
        let mut again = open(&file);
        assert_eq!(names(&again), expected);
        refresh(&mut again).unwrap();
        assert_eq!(names(&again), expected, "{sorts:?} refreshed");
    }
    let mut across = made("R,S,N a,u,2 a,v,3 b,u,1 b,v,4 c,u,5 d,v,5", &[0], &[1]);
    sort(&mut across, 0, true);
    assert_eq!(names(&across), "d c a b");
    let ties = "R,N a,3 b,5 c,5 d,5 e,9 f,5 g,5";
    for (descending, hidden, expected) in [
        (false, "", "a d b c g f e"), (false, "c", "a d b g f e"), (true, "", "e g f b c d a"), (true, "c", "e f g b d a"),
    ] {
        for unticked_first in [false, true] {
            let mut book = made(ties, &[0], &[]);
            if unticked_first && !hidden.is_empty() {
                untick(&mut book, 0, hidden);
            }
            sort(&mut book, 0, descending);
            if !unticked_first && !hidden.is_empty() {
                untick(&mut book, 0, hidden);
            }
            assert_eq!(names(&book), expected, "{descending} {hidden}");
            let file = saved(&mut book);
            let part = open(&file).host().model().definitions().pivots().tables().next().unwrap().part.clone();
            let items: Vec<_> = part_text(&file, &part).split("<item ").skip(1).map(|item| item.split("/>").next().unwrap().to_owned()).collect();
            let hand: Vec<_> = (0..7).map(|x| if hidden == "c" && x == 2 { "x=\"2\" h=\"1\"".to_owned() } else { format!("x=\"{x}\"") })
                .chain(["t=\"default\"".to_owned()]).collect();
            assert_eq!(items, hand, "the items stay in the order by hand");
            let mut again = open(&file);
            refresh(&mut again).unwrap();
            assert_eq!(names(&again), expected);
        }
    }
}

/// A field is sorted by what the table shows of a value field: counts, averages and extremes as well as sums.
#[test]
/// Native-only: opens the Excel-saved workbook file of the fixture set.
fn dc_2y7n7__a_field_is_sorted_by_counts_averages_and_extremes() {
    let one = "R,N a,1 a,2 a,3 b,10 c,-4 c,9";
    let two = "R,S,N p,u,1 p,u,1 p,v,9 q,u,2 q,v,3 q,v,4 q,v,5";
    for (lines, rows, ways, sorts, expected) in [
        (one, &[0][..], &["count"][..], &[(0, false)][..], "b c a"),
        (one, &[0], &["countNums"], &[(0, true)], "a c b"),
        (one, &[0], &["average"], &[(0, true)], "b c a"),
        (one, &[0], &["max"], &[(0, false)], "a c b"),
        (one, &[0], &["min"], &[(0, false)], "c a b"),
        (one, &[0], &["sum", "count"], &[(0, false)], "c a b"),
        (two, &[0, 1], &["count"], &[(0, true), (1, true)], "q v u p u v"),
        (two, &[0, 1], &["average"], &[(1, true)], "p v u q v u"),
    ] {
        let mut book = made_with(lines, rows, &[], ways, |_, _| {});
        for &(field, descending) in sorts {
            sort(&mut book, field, descending);
        }
        assert_eq!(names(&book), expected, "{ways:?} {sorts:?}: {}", shown(&book));
        let mut again = open(&saved(&mut book));
        assert_eq!(names(&again), expected);
        refresh(&mut again).unwrap();
        assert_eq!(names(&again), expected, "{ways:?} {sorts:?} refreshed");
    }
    // By the second of two value fields.
    let mut book = made_with(one, &[0], &[], &["sum", "count"], |_, _| {});
    let by_count = calc_host::PivotSort::Sorted { descending: true, by: Some(1) };
    on_arrow(&mut book, 0, |host, at| calc_host::prepare_pivot_sort(host, at, 0, by_count));
    assert_eq!(names(&book), "a c b", "{}", shown(&book));
    // The items with the most records.
    let mut book = made_with(one, &[0], &[], &["count"], |_, _| {});
    let most = top(PivotTop::Items, false, "2");
    on_arrow(&mut book, 0, |host, at| calc_host::prepare_pivot_rule(host, at, 0, Some(most)));
    assert_eq!(names(&book), "a c", "{}", shown(&book));
}

/// Excel 16.0.20625, 23 December 2026 (dc-2y7n7).
#[test]
/// Native-only: opens the Excel-saved workbook file of the fixture set.
fn dc_2y7n7__a_filter_goes_along_with_its_field_until_the_page_area() {
    let lines = "R,S,N a,u,1 a,v,2 b,u,3 b,v,4 c,u,50 c,v,60";
    let total = |book: &HostSession| shown(book).rsplit('|').next().unwrap().to_owned();
    let first = |book: &HostSession| CellKey::new(area(book).first().sheet(), 3, area(book).first().column() + 1).unwrap();
    let begins = label(PivotTest::NotBegins, "c", None);
    let above = value(0, PivotTest::Less, "100", None);
    let most = top(PivotTop::Items, true, "2");
    for (rule, kept) in [(Some(begins), false), (Some(above), false), (Some(most), false), (None, true)] {
        let filtered = || {
            let mut book = made(lines, &[0, 1], &[]);
            match &rule {
                Some(rule) => on_arrow(&mut book, 0, |host, at| calc_host::prepare_pivot_rule(host, at, 0, Some(rule.clone()))),
                None => untick(&mut book, 0, "c"),
            }
            assert_eq!((names(&book).as_str(), total(&book).as_str()), ("a u v b u v", "10"));
            book
        };
        // To the columns, and back.
        let mut book = filtered();
        set_layout(&mut book, vec![1], vec![0]).unwrap();
        assert!(shown(&book).contains("Row Labels|a|b|Grand Total / u|1|3|4 / v|2|4|6 / Grand Total|3|7|10"), "{}", shown(&book));
        // Off the table it waits, also in a file.
        set_layout(&mut book, vec![1], vec![]).unwrap();
        assert_eq!((names(&book).as_str(), total(&book).as_str()), ("u v", "120"), "{rule:?}");
        let mut again = open(&saved(&mut book));
        refresh(&mut again).unwrap();
        assert_eq!(total(&again), "120");
        set_layout(&mut again, vec![0, 1], vec![]).unwrap();
        assert_eq!((names(&again).as_str(), total(&again).as_str()), ("a u v b u v", "10"), "{rule:?}");
        // The page area removes a filter and keeps the ticks.
        let mut book = filtered();
        set_layout_full(&mut book, vec![1], vec![], vec![0], None).unwrap();
        assert_eq!(cell(&book, first(&book)), if kept { "(Multiple Items)" } else { "(All)" });
        assert_eq!(total(&book), if kept { "10" } else { "120" }, "{rule:?}");
        let mut again = open(&saved(&mut book));
        set_layout(&mut again, vec![0, 1], vec![]).unwrap();
        assert_eq!(total(&again), if kept { "10" } else { "120" }, "{rule:?}");
    }
}

/// Excel writes the label of a date item as its serial number, in the number format of the source's cells, which stands in
/// the cache field and in the PivotTable field (its own workbooks: fixtures m1-calculation pvt_blank_line_compact_columns
/// and m8-axes).
#[test]
/// Native-only: opens the Excel-saved workbook file of the fixture set.
fn dc_2y7n7__dates_stay_dates_on_the_rows_and_columns_of_a_pivot_table() {
    let lines = "D,S,N 46059,u,1 46027,u,2 46027,v,3 46022,v,4";
    let labels = |book: &HostSession| {
        let host = book.host();
        let area = area(book);
        let mut found = Vec::new();
        for row in area.first().row()..=area.last().row() {
            for column in area.first().column()..=area.last().column() {
                let at = CellKey::new(area.first().sheet(), row, column).unwrap();
                let id = host.number_format_id(at).unwrap();
                if id != 0 {
                    found.push((row, column, id));
                }
            }
        }
        found
    };
    let source_format = |book: &HostSession| {
        book.host().number_format_id(CellKey::new(area(book).first().sheet(), 61, 1).unwrap()).unwrap()
    };
    let mut book = made_with(lines, &[0], &[1], &["sum"], as_dates);
    let format = source_format(&book);
    assert_ne!(format, 0);
    assert_eq!(names(&book), "46022 46027 46059");
    let first = area(&book).first();
    let rows: Vec<_> = (2..5).map(|row| (first.row() + row, first.column(), format)).collect();
    assert_eq!(labels(&book), rows);
    let arrow = |book: &HostSession| calc_host::pivot_arrows(book.host(), first.sheet()).into_iter()
        .find(|arrow| arrow.fields.contains(&0)).unwrap().at;
    let listed = |book: &HostSession| calc_host::pivot_field_choices(book.host(), arrow(book), Some(0)).unwrap().items
        .into_iter().map(|item| item.1).collect::<Vec<_>>();
    let shown = listed(&book);
    assert_eq!(shown, ["2025-12-31", "2026-01-05", "2026-02-06"]);

    let file = saved(&mut book);
    let pivots = book.host().model().definitions().pivots();
    let caches = pivots.caches.caches[&pivots.tables().next().unwrap().cache_id].part.clone();
    let xml = part_text(&file, &caches);
    for part in ["<d v=\"2026-02-06T00:00:00\"/><d v=\"2026-01-05T00:00:00\"/><d v=\"2025-12-31T00:00:00\"/>",
        "containsDate=\"1\"", &format!("numFmtId=\"{format}\"")] {
        assert!(xml.contains(part), "{part} in {xml}");
    }
    let mut again = open(&file);
    refresh(&mut again).unwrap();
    assert_eq!((names(&again).as_str(), labels(&again), listed(&again)), ("46022 46027 46059", rows, shown));

    // On the columns, and gone again: no cell keeps the format of a label it has no more.
    set_layout(&mut again, vec![1], vec![0]).unwrap();
    assert_eq!(labels(&again), (1..4).map(|column| (first.row() + 1, first.column() + column, format)).collect::<Vec<_>>());
    set_layout(&mut again, vec![1], vec![]).unwrap();
    assert_eq!(names(&again), "u v");
    let whole = GridArea::new(first, CellKey::new(first.sheet(), first.row() + 8, first.column() + 8).unwrap()).unwrap();
    assert!((whole.first().row()..=whole.last().row()).flat_map(|row| (first.column()..=whole.last().column())
        .map(move |column| CellKey::new(first.sheet(), row, column).unwrap()))
        .all(|at| again.host().number_format_id(at) == Some(0)));
}

/// The types, criteria and days of the file, and the days moving with each new layout but not with opening: Excel
/// 16.0.20625, 23 December 2026 (dc-2y7n7).
#[test]
/// Native-only: opens the Excel-saved workbook file of the fixture set.
fn dc_2y7n7__date_filters_show_and_save_what_excel_does() {
    // 2025-12-22, 2026-02-06, 2026-12-18, 2026-12-22, 2026-12-23, 2027-01-04.
    let lines = "D,S,N 46013,u,1 46059,u,2 46374,v,3 46378,v,4 46379,u,5 46391,v,6";
    let date = |test, operand: &str, upper: Option<&str>| {
        PivotRule::Date(PivotCondition { test, operand: operand.into(), upper: upper.map(str::to_owned), whole_days: false })
    };
    let period = |name: &str| PivotRule::Period(name.into());
    let custom = |kind: &str, both: bool, criteria: &[(&str, &str)]| {
        let mut tags = vec!["filters count=\"1\"".to_owned(), format!("filter evalOrder=\"-1\" fld=\"0\" type=\"{kind}\""),
            "autoFilter ref=\"A1\"".into(), "filterColumn colId=\"0\"".into(),
            if both { "customFilters and=\"1\"".into() } else { "customFilters".into() }];
        tags.extend(criteria.iter().map(|(operator, value)| if operator.is_empty() {
            format!("customFilter val=\"{value}\"")
        } else {
            format!("customFilter operator=\"{operator}\" val=\"{value}\"")
        }));
        tags
    };
    let dynamic = |name: &str, days: Option<(u32, u32)>| {
        let days = days.map_or(format!("type=\"{name}\""), |(first, end)| format!("maxVal=\"{end}\" type=\"{name}\" val=\"{first}\""));
        vec!["filters count=\"1\"".to_owned(), format!("filter evalOrder=\"-1\" fld=\"0\" type=\"{name}\""),
            "autoFilter ref=\"A1\"".into(), "filterColumn colId=\"0\"".into(), format!("dynamicFilter {days}")]
    };
    let arrow = |book: &HostSession| calc_host::pivot_arrows(book.host(), area(book).first().sheet()).into_iter()
        .find(|arrow| arrow.fields.contains(&0)).unwrap().at;
    let filter = |book: &mut HostSession, rule: PivotRule| {
        let edits = calc_host::prepare_pivot_rule(book.host(), arrow(book), 0, Some(rule)).unwrap().unwrap();
        commit(book, edits);
    };
    let written = |book: &mut HostSession| {
        let part = book.host().model().definitions().pivots().tables().next().unwrap().part.clone();
        let file = saved(book);
        (tags(&part_text(&file, &part), "filters"), file)
    };
    use PivotTest::*;
    let cases = [
        (date(Equal, "46374", None), "46374", custom("dateEqual", false, &[("", "46374")])),
        (date(NotEqual, "46374", None), "46013 46059 46378 46379 46391", custom("dateNotEqual", false, &[("notEqual", "46374")])),
        (date(Less, "46374", None), "46013 46059", custom("dateOlderThan", false, &[("lessThan", "46374")])),
        (date(LessOrEqual, "46374", None), "46013 46059 46374", custom("dateOlderThanOrEqual", false, &[("lessThanOrEqual", "46374")])),
        (date(Greater, "46378", None), "46379 46391", custom("dateNewerThan", false, &[("greaterThan", "46378")])),
        (date(GreaterOrEqual, "46378", None), "46378 46379 46391", custom("dateNewerThanOrEqual", false, &[("greaterThanOrEqual", "46378")])),
        (date(Between, "46374", Some("46382")), "46374 46378 46379",
            custom("dateBetween", true, &[("greaterThanOrEqual", "46374"), ("lessThanOrEqual", "46382")])),
        (date(NotBetween, "46374", Some("46382")), "46013 46059 46391",
            custom("dateNotBetween", false, &[("lessThan", "46374"), ("greaterThan", "46382")])),
        (period("yesterday"), "46378", dynamic("yesterday", Some((46378, 46379)))),
        (period("today"), "46379", dynamic("today", Some((46379, 46380)))),
        (period("lastWeek"), "46374", dynamic("lastWeek", Some((46369, 46376)))),
        (period("thisMonth"), "46374 46378 46379", dynamic("thisMonth", Some((46357, 46388)))),
        (period("nextQuarter"), "46391", dynamic("nextQuarter", Some((46388, 46478)))),
        (period("lastYear"), "46013", dynamic("lastYear", Some((45658, 46023)))),
        (period("yearToDate"), "46059 46374 46378 46379", dynamic("yearToDate", Some((46023, 46380)))),
        (period("Q1"), "46059 46391", dynamic("Q1", None)),
        (period("M12"), "46013 46374 46378 46379", dynamic("M12", None)),
        (period("tomorrow"), "", dynamic("tomorrow", Some((46380, 46381)))),
    ];
    let mut book = made_with(lines, &[0], &[1], &["sum"], as_dates);
    let refused = calc_host::prepare_pivot_rule(book.host(), arrow(&book), 0, Some(period("today"))).unwrap_err();
    assert!(refused.contains("clock"), "{refused}");
    book.set_clock(Some(46379.6));
    for (rule, kept, tags) in cases {
        filter(&mut book, rule.clone());
        assert_eq!(names(&book), kept, "{rule:?}");
        let (found, file) = written(&mut book);
        assert_eq!(found, tags, "{rule:?}");
        let again = open(&file);
        let choices = calc_host::pivot_field_choices(again.host(), arrow(&again), Some(0)).unwrap();
        assert!((choices.by_date, choices.by_label) == (true, false));
        match (&choices.rules[..], &rule) {
            ([PivotRule::Period(name)], PivotRule::Period(set)) => assert_eq!(name, set),
            ([PivotRule::Date(_)], PivotRule::Date(_)) => {}
            other => panic!("{other:?}"),
        }
        // What the menu states sets the same filter again.
        filter(&mut book, choices.rules[0].clone());
        assert_eq!((names(&book).as_str(), written(&mut book).0), (kept, tags), "{rule:?}");
    }

    // Opened on another day, the file shows the day it was saved. A refresh moves it, and so does a sort.
    filter(&mut book, period("today"));
    let file = written(&mut book).1;
    let day = |book: &mut HostSession| written(book).0.pop().unwrap();
    for sorted in [false, true] {
        let mut later = open(&file);
        later.set_clock(Some(46391.2));
        assert_eq!(names(&later), "46379");
        assert_eq!(day(&mut later), "dynamicFilter maxVal=\"46380\" type=\"today\" val=\"46379\"");
        if sorted {
            sort_labels(&mut later);
        } else {
            refresh(&mut later).unwrap();
        }
        assert_eq!(names(&later), "46391");
        assert_eq!(day(&mut later), "dynamicFilter maxVal=\"46392\" type=\"today\" val=\"46391\"");
    }
}

fn sort_labels(book: &mut HostSession) {
    on_arrow(book, 0, |host, at| calc_host::prepare_pivot_sort(host, at, 0, PivotSort::Sorted { descending: true, by: None }));
}

/// Each cell of the table with its value, number format and alignment.
fn looks(book: &HostSession) -> Vec<String> {
    let (host, area) = (book.host(), area(book));
    let mut found = Vec::new();
    for row in area.first().row()..=area.last().row() {
        for column in area.first().column()..=area.last().column() {
            let at = CellKey::new(area.first().sheet(), row, column).unwrap();
            let alignment = host.styles().cell_formats[host.cell_style(at) as usize].alignment.clone().unwrap_or_default();
            found.push(format!("{row},{column} {} {} {} {}", cell(book, at), host.number_format(at).unwrap_or("General"),
                alignment.horizontal.unwrap_or_default(), alignment.indent.unwrap_or_default()));
        }
    }
    found
}

/// Dates of one field in two number formats: each label has the one of its own source cell, dates on the rows stand on
/// the left and those on the columns do not (Excel 16.0.20625, 23 December 2026, dc-2y7n7).
#[test]
/// Native-only: opens the Excel-saved workbook files of the fixture set.
fn dc_2y7n7__each_date_label_has_the_format_of_its_source_cell() {
    let rows = open(include_bytes!("fixtures/pivot/filters/mixed-dates-rows.xlsx"));
    let columns = open(include_bytes!("fixtures/pivot/filters/mixed-dates-columns.xlsx"));
    let (on_rows, on_columns) = (looks(&rows), looks(&columns));
    assert!(on_rows.iter().any(|cell| cell.contains("46376.5 m/d/yyyy h:mm left")), "{on_rows:?}");
    let listed = |book: &HostSession| calc_host::pivot_field_choices(book.host(), area(book).first(), Some(0)).unwrap().items
        .into_iter().map(|item| item.1).collect::<Vec<_>>();
    assert_eq!(listed(&rows), ["12/18/2026", "12/19/2026", "12/20/2026 12:00", "12/23/2026", "12/26/2026", "1/3/2027", "(blank)"]);

    // From the file as it was opened, and after a refresh.
    for refreshed in [false, true] {
        let mut book = open(include_bytes!("fixtures/pivot/filters/mixed-dates-rows.xlsx"));
        if refreshed {
            refresh(&mut book).unwrap();
            assert_eq!(looks(&book), on_rows);
        }
        set_layout(&mut book, vec![1], vec![0]).unwrap();
        assert_eq!(looks(&book), on_columns, "refreshed {refreshed}");
        set_layout(&mut book, vec![0], vec![]).unwrap();
        assert_eq!(looks(&book), on_rows, "refreshed {refreshed}");
        let file = saved(&mut book);
        let mut again = open(&file);
        assert_eq!((looks(&again), listed(&again)), (on_rows.clone(), listed(&rows)));
        refresh(&mut again).unwrap();
        assert_eq!(looks(&again), on_rows);
    }
}

#[test]
/// Native-only: opens the Excel-saved workbook file of the fixture set.
fn dc_2y7n7__getpivotdata_compares_a_text_with_the_label_that_a_date_shows() {
    let mut book = open(include_bytes!("fixtures/pivot/filters/mixed-dates-rows.xlsx"));
    refresh(&mut book).unwrap();
    let (host, area) = (book.host(), area(&book));
    let table = host.model().definitions().pivots().tables().next().unwrap().clone();
    let field = host.model().definitions().pivots().caches.caches[&table.cache_id].fields[table.row_fields[0] as usize].name.clone();
    let measure = table.data_fields[0].attributes["name"].clone();
    let (sheet, first, last) = (area.first().sheet(), area.first(), area.last());
    let row = first.row() + 1;
    let total = cell(&book, CellKey::new(sheet, row, last.column()).unwrap());
    let at = CellKey::new(sheet, 60, 12).unwrap();
    // The first label is 18 December 2026, shown as 12/18/2026 (Excel 16.0.20625, region en-ZA: the label as shown
    // counts, so the other spelling gives #REF!).
    for (item, wanted) in [("DATE(2026,12,18)", total.as_str()), ("\"12/18/2026\"", total.as_str()), ("\"2026-12-18\"", "#REF!")] {
        let anchor = format!("${}${}", char::from(b'A' + first.column() as u8 - 1), first.row());
        let text = format!("=IFERROR(GETPIVOTDATA(\"{measure}\",{anchor},\"{field}\",{item}),\"#REF!\")");
        let receipt = book.dispatch(SkinIntent::EnterCell { at, text: text.clone() });
        assert!(receipt.accepted(), "{receipt:?}");
        while book.has_unfinished_calculation() {
            book.advance_calculation();
        }
        assert_eq!(cell(&book, at), wanted, "{text}");
    }
}

/// Row labels in compact form stand on the left, an inner field one step in; in another place nothing of it stays.
#[test]
/// Native-only: opens the Excel-saved workbook file of the fixture set.
fn dc_2y7n7__row_labels_stand_on_the_left_with_an_indent_for_an_inner_field() {
    let mut book = made("A,B,N 1,7,1 2,7,2 2,8,3", &[0, 1], &[]);
    let aligned = |book: &HostSession| looks(book).into_iter().filter(|cell| cell.contains(" left "))
        .map(|cell| cell.split_once(' ').unwrap().1.trim_end().to_owned()).collect::<Vec<_>>().join(" / ");
    let whole = "1 General left / 7 General left 1 / 2 General left / 7 General left 1 / 8 General left 1 / Grand Total General left";
    assert_eq!(aligned(&book), whole);
    let first = area(&book);
    set_layout(&mut book, vec![1], vec![0]).unwrap();
    assert_eq!(aligned(&book), "7 General left / 8 General left / Grand Total General left");
    let host = book.host();
    let left: usize = (first.first().row()..=first.last().row())
        .filter(|&row| host.styles().cell_formats[host.cell_style(CellKey::new(first.sheet(), row, first.first().column()).unwrap()) as usize]
            .alignment.as_ref().is_some_and(|alignment| alignment.horizontal.is_some()))
        .count();
    assert_eq!(left, 3);
    set_layout(&mut book, vec![0, 1], vec![]).unwrap();
    assert_eq!(aligned(&book), whole);
}

/// Excel's own workbooks with dates: a refresh gives what it saved, and so does its filter set anew, in the table and in
/// the file (Excel 16.0.20625, 23 December 2026, dc-2y7n7).
#[test]
/// Native-only: opens the Excel-saved workbook files of the fixture set.
fn dc_2y7n7__dates_with_blanks_times_and_whole_days_are_as_in_excels_workbooks() {
    macro_rules! file {
        ($name:literal) => {
            ($name, &include_bytes!(concat!("fixtures/pivot/filters/dates/", $name, ".xlsx"))[..])
        };
    }
    // Excel gives a total's label the format of its field's dates as well. It is text, so nothing shows of it.
    let looks = |book: &HostSession| looks(book).into_iter().map(|cell| {
        cell.split_once("Total").filter(|(date, _)| !date.contains("Amount")).map(|(date, _)| format!("{date}Total")).unwrap_or(cell)
    }).collect::<Vec<_>>();
    for ((name, bytes), days) in [
        (file!("1-not-equal"), Some(false)), (file!("1-not-between"), Some(false)), (file!("2-two-formats"), None),
        (file!("3-times"), None), (file!("4-equal-whole-True"), Some(true)), (file!("4-before-whole-True"), Some(true)),
        (file!("4-between-whole-True"), Some(true)), (file!("4-equal-whole-False"), Some(false)), (file!("6-outer"), None),
    ] {
        let excel = looks(&open(bytes));
        let mut book = open(bytes);
        refresh(&mut book).unwrap();
        assert_eq!(looks(&book), excel, "{name}");
        const CACHE: &str = "xl/pivotCache/pivotCacheDefinition1.xml";
        let ends = |xml: String| ["minDate", "maxDate"].map(|end| xml.split_once(&format!("{end}=\"")).unwrap().1.split('"').next().unwrap().to_owned());
        assert_eq!(ends(part_text(&saved(&mut book), CACHE)), ends(part_text(bytes, CACHE)), "{name}");
        let at = area(&book).first();
        let choices = calc_host::pivot_field_choices(book.host(), at, Some(0)).unwrap();
        assert!(choices.by_date && !choices.by_label, "{name}");
        let Some(days) = days else { continue };
        let [PivotRule::Date(condition)] = &choices.rules[..] else { panic!("{name}: {:?}", choices.rules) };
        assert_eq!(condition.whole_days, days, "{name}");
        let clear = calc_host::prepare_pivot_rule(book.host(), at, 0, None).unwrap().unwrap();
        commit(&mut book, clear);
        assert_ne!(looks(&book), excel, "{name}");
        let set = calc_host::prepare_pivot_rule(book.host(), at, 0, Some(choices.rules[0].clone())).unwrap().unwrap();
        commit(&mut book, set);
        assert_eq!(looks(&book), excel, "{name}");
        assert_eq!(tags(&part_text(&saved(&mut book), PART), "filters"), tags(&part_text(bytes, PART), "filters"), "{name}");
    }

    // A subtotal repeats the date in the field's number format.
    let mut book = open(include_bytes!("fixtures/pivot/filters/dates/6-outer.xlsx"));
    let totals = |book: &HostSession| shown(book).matches(" Total").count();
    let before = totals(&book);
    assert!(before > 2, "{}", shown(&book));
    set_layout(&mut book, vec![0], vec![]).unwrap();
    set_layout(&mut book, vec![0, 1], vec![]).unwrap();
    assert_eq!(totals(&book), before, "{}", shown(&book));
}
