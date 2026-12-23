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

/// A new PivotTable at T5 over `lines`, whose first line has the headings and whose last column is summed.
fn made(lines: &str, rows: &[u32], columns: &[u32]) -> HostSession {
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
    let sheet = String::from_utf16_lossy(book.host().model().sheet_by_id(out).unwrap().name().text().utf16_code_units());
    let receipt = book.dispatch(SkinIntent::Command(calc_host::WorkbookCommand::PivotCreateLayout {
        revision: book.host().revision().get(),
        source: GridArea::new(CellKey::new(out, 60, 1).unwrap(), last).unwrap(),
        destination: format!("'{sheet}'!T5"),
        rows: rows.to_vec(),
        columns: columns.to_vec(),
        values: vec![(last.column() - 1, "sum".into())],
        pages: Vec::new(),
    }));
    assert!(receipt.accepted(), "{receipt:?}");
    book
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
