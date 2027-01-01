//! Conditional formats, data validation, filters and sorting where a change lost a rule, moved it to the wrong cells
//! or stopped the program (review of 25 December 2026, dc-971p.40). Each case is a small sheet made here.

// Case names are fixed identities of the form `<bead>__<case>`.
#![allow(non_snake_case)]

use super::round_trip::package_with_part_from;
use calc_doc_model::{Axis, AxisChange, AxisEdit, DifferentialFormat, Font, NameScope, StyleColor, Validation};
use calc_host::value::{CellKey, CoreRef, GridArea, SheetId};
use calc_host::{FilterChange as F, FilterCriteria as C, WorkbookCommand as W, *};
use std::sync::Arc;

const SHEET: &str = "xl/worksheets/sheet1.xml";

fn opened(bytes: &[u8]) -> HostSession {
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(bytes.to_vec()));
    HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).expect("it opens")
}
/// A workbook whose worksheet ends with `extra`.
fn book(extra: &str) -> HostSession {
    opened(&package_with_part_from(&blank_package(), SHEET, |xml| xml.replace("</worksheet>", &format!("{extra}</worksheet>"))))
}
fn named(extra: &str) -> HostSession {
    let names = package_with_part_from(&blank_package(), "xl/workbook.xml", |xml| {
        xml.replace("</sheets>", r#"</sheets><definedNames><definedName name="Rate">Sheet1!$C$1:$C$2</definedName><definedName name="FloorVal">4</definedName></definedNames>"#)
    });
    opened(&package_with_part_from(&names, SHEET, |xml| xml.replace("</worksheet>", &format!("{extra}</worksheet>"))))
}
fn sheet(book: &HostSession) -> SheetId {
    book.host().sheets()[0].id()
}
fn at(book: &HostSession, address: &str) -> CellKey {
    let row = address[1..].parse().unwrap();
    CellKey::new(sheet(book), row, u32::from(address.as_bytes()[0] - b'A' + 1)).unwrap()
}
fn area(book: &HostSession, first: &str, last: &str) -> GridArea {
    GridArea::new(at(book, first), at(book, last)).unwrap()
}
fn go(book: &mut HostSession, intent: SkinIntent) {
    let done = book.dispatch(intent);
    assert!(done.accepted(), "{:?}", done.error);
}
fn command(book: &mut HostSession, command: W) {
    go(book, SkinIntent::Command(command));
}
fn put(book: &mut HostSession, cells: &[(&str, &str)]) {
    for (address, text) in cells {
        let at = at(book, address);
        go(book, SkinIntent::EnterCell { at, text: (*text).into() });
    }
}
/// The values of these cells, parted by blanks.
fn shown(book: &HostSession, cells: &str) -> String {
    let cells = cells.split(' ').map(|cell| at(book, cell)).collect();
    let page = project(book.host(), &ProjectionRequest { cells }).unwrap();
    page.cells().iter().map(|cell| match cell.value().shown().as_ref().map(|value| value.core_ref()) {
        Some(CoreRef::Number(number)) => number.to_string(),
        Some(CoreRef::Text(text)) => text.to_string_lossy(),
        None => "-".into(),
        other => format!("{other:?}"),
    }).collect::<Vec<_>>().join(" ")
}
fn saved(book: &mut HostSession) -> Vec<u8> {
    let mut bytes = Vec::new();
    book.save(&SavePolicy::default(), &mut bytes).unwrap();
    bytes
}
fn again(book: &mut HostSession) -> HostSession {
    let mut book = opened(&saved(book));
    go(&mut book, SkinIntent::Recalculate);
    book
}
/// What the last change made, with undo, redo, saving and opening.
fn holds(book: &mut HostSession, look: impl Fn(&HostSession) -> String, before: &str, after: &str) {
    assert_eq!(look(book), after);
    go(book, SkinIntent::Undo);
    assert_eq!(look(book), before, "undone");
    go(book, SkinIntent::Redo);
    assert_eq!(look(book), after, "done again");
    assert_eq!(look(&again(book)), after, "opened again");
}
/// Two conditional formats and a validation on `areas`: `formula` stops the second format, which bars every cell else.
fn pair(areas: &str, formula: &str) -> String {
    format!(
        r#"<conditionalFormatting sqref="{areas}"><cfRule type="expression" priority="1" stopIfTrue="1"><formula>{formula}</formula></cfRule><cfRule type="expression" priority="2"><formula>1</formula></cfRule></conditionalFormatting><dataValidations count="1"><dataValidation type="custom" sqref="{areas}"><formula1>{formula}</formula1></dataValidation></dataValidations>"#
    )
}
/// For each cell, whether the condition of [`pair`] stops the second format there (`s`) or not (`c`), or `-` without
/// formats, and whether its entry is allowed.
fn rules(book: &HostSession, cells: &str) -> String {
    let host = book.host();
    cells.split(' ').map(|cell| {
        let at = at(book, cell);
        let held = host.conditional_formats(at.sheet()).explain(host, at);
        let any = |start: &str| held.iter().any(|(_, said)| said.starts_with(start));
        let held = if any("Skipped") { "s" } else if any("Condition true") { "c" } else { "-" };
        let allowed = match host.validation_status(at) {
            None => "free",
            Some(ValidationStatus::Valid) => "yes",
            Some(ValidationStatus::Invalid(_)) => "no",
            Some(ValidationStatus::Unavailable { .. }) => "unknown",
        };
        format!("{held}{allowed}")
    }).collect::<Vec<_>>().join(" ")
}
fn axis(book: &HostSession, axis: Axis, change: AxisChange, first: u32) -> CellEdit {
    CellEdit::Axis(AxisEdit::new(sheet(book), axis, change, first, 1).unwrap())
}
fn edit(book: &mut HostSession, edits: Vec<CellEdit>) {
    go(book, SkinIntent::Edit { edits });
}
fn filter(book: &mut HostSession, change: F) {
    let change = W::AutoFilter { sheet: sheet(book), revision: book.host().revision().get(), change };
    command(book, change);
}
fn sort(book: &HostSession, first: &str, last: &str, column: u32, descending: bool) -> W {
    W::SortRowsWithOptions {
        area: area(book, first, last),
        keys: vec![SortKey { column, descending }],
        header: false,
        revision: book.host().revision().get(),
        options: SortOptions::default(),
    }
}
fn cut(book: &mut HostSession, from: &str, to: &str) {
    let snapshot = CopySnapshot::capture(book.host(), area(book, from, from)).unwrap();
    let source = PasteSource::Snapshot { snapshot: &snapshot, cut: true };
    let plan = prepare_paste(book.host(), source, area(book, to, to), PasteMode::All).unwrap();
    command(book, W::Paste(plan));
}
/// The areas and the condition of each validation, which the first of two conditional formats has too.
fn said(book: &HostSession) -> String {
    let name = |row: u32, column: u32| format!("{}{row}", char::from(b'A' + column as u8 - 1));
    let area = |&(top, left, bottom, right): &(u32, u32, u32, u32)| {
        if (top, left) == (bottom, right) { name(top, left) } else { format!("{}:{}", name(top, left), name(bottom, right)) }
    };
    let all = |mut rules: Vec<(Vec<(u32, u32, u32, u32)>, String)>| {
        rules.sort();
        rules.iter().map(|(areas, text)| format!("{} {text}", areas.iter().map(area).collect::<Vec<_>>().join(","))).collect::<Vec<_>>().join(" ")
    };
    let definitions = book.host().model().definitions();
    let validations = all(definitions.validations(sheet(book)).iter().map(|rule| (rule.areas.clone(), rule.formula1.clone().unwrap())).collect());
    let formats = definitions.conditional_rules(sheet(book)).iter().filter(|rule| rule.stop).map(|rule| {
        let areas = rule.areas.iter().map(|area| (area.first().row(), area.first().column(), area.last().row(), area.last().column())).collect();
        (areas, rule.formulas[0].clone())
    }).collect();
    assert_eq!(all(formats), validations);
    validations
}
fn list(book: &mut HostSession, formula: &str, areas: Vec<(u32, u32, u32, u32)>) {
    let rule = Validation {
        authored_copy: false,
        source: None,
        areas,
        kind: "list".into(),
        operator: "between".into(),
        allow_blank: false,
        show_input: false,
        show_error: true,
        in_cell_dropdown: true,
        error_style: "stop".into(),
        error_title: None,
        error: None,
        prompt_title: None,
        prompt: None,
        ime_mode: None,
        formula1: Some(formula.into()),
        formula2: None,
    };
    let sheet = sheet(book);
    edit(book, vec![CellEdit::Validations { sheet, rules: vec![rule] }]);
}
/// The items the list of a cell offers, or `-` without a list.
fn items(book: &HostSession, cell: &str) -> String {
    let Some(items) = book.host().validation_list(at(book, cell)) else { return "-".into() };
    items.iter().map(|item| match item.core_ref() {
        CoreRef::Number(number) => number.to_string(),
        other => format!("{other:?}"),
    }).collect::<Vec<_>>().join(" ")
}
fn bar(book: &HostSession, cell: &str) -> Option<f64> {
    let host = book.host();
    host.conditional_formats(sheet(book)).look(host, at(book, cell)).and_then(|look| look.bar.map(|bar| bar.fraction))
}
fn bars(kind: &str, low: &str) -> String {
    format!(r#"<conditionalFormatting sqref="A1:A2"><cfRule type="dataBar" priority="1"><dataBar><cfvo type="{kind}" val="{low}"/><cfvo type="num" val="10"/><color rgb="FFABCDEF"/></dataBar></cfRule></conditionalFormatting>"#)
}
fn rename(book: &mut HostSession, old: &str, new: &str) {
    let node = book.host().model().definitions().name_table().lookup(NameScope::Workbook, old).unwrap();
    let edit = NameEdit {
        id: Some(node.id()),
        version: Some(node.binding_version()),
        scope: NameScope::Workbook,
        name: new.into(),
        formula: Some(node.definition().formula.clone()),
    };
    command(book, W::Name(edit));
}
fn font(rgb: &str) -> Box<DifferentialFormat> {
    let color = Some(StyleColor { rgb: Some(format!("FF{rgb}")), ..Default::default() });
    Box::new(DifferentialFormat { font: Some(Font { color, ..Default::default() }), ..Default::default() })
}
fn conditional(book: &mut HostSession, index: Option<u32>, change: ConditionalChange) {
    let change = W::Conditional { sheet: sheet(book), revision: book.host().revision().get(), index, change };
    command(book, change);
}

/// A filter by color keeps its color when the conditional format that has the same one changes.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_971p_40__a_changed_rule_leaves_the_color_of_a_filter() {
    let mut book = book("");
    put(&mut book, &[("A1", "Qty"), ("A2", "10"), ("A3", "20"), ("B1", "=SUBTOTAL(9,A2:A3)"), ("D1", "42")]);
    for (cell, color) in [("A2", "#ff0000"), ("A3", "#0000ff")] {
        let areas = vec![area(&book, cell, cell)];
        command(&mut book, W::FormatCells { areas, patch: FormatPatch { font_color: Some(color.into()), ..Default::default() } });
    }
    conditional(&mut book, None, ConditionalChange::Condition {
        kind: "expression".into(),
        applies: "D1".into(),
        color: String::new(),
        formulas: vec!["1".into()],
        operator: String::new(),
        rank: 1,
        percent: false,
        stop: false,
        format: font("FF0000"),
    });
    let range = area(&book, "A1", "A3");
    filter(&mut book, F::Enable { area: range });
    filter(&mut book, F::Color { column: 1, cell_color: false, color: "#ff0000".into() });
    assert_eq!(shown(&book, "B1"), "10");
    conditional(&mut book, Some(0), ConditionalChange::Format { dxf: font("0000FF") });
    filter(&mut book, F::Reapply);
    assert_eq!(shown(&book, "B1"), "10");
    let book = again(&mut book);
    assert_eq!(filter_menu(book.host(), at(&book, "A1")).unwrap().color.as_deref(), Some("#ff0000"));
    let look = book.host().conditional_formats(sheet(&book)).look(book.host(), at(&book, "D1")).unwrap();
    assert!(format!("{:?}", look.font_color).to_lowercase().contains("0000ff"), "{look:?}");
}

/// A sort leaves the validation rules where they are, and what they list with them (Excel 16.0.20729).
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_971p_40__a_sort_leaves_the_validation_rules_where_they_are() {
    let mut book = book("");
    put(&mut book, &[("A1", "2"), ("A2", "1"), ("B2", "7"), ("C1", "7"), ("D1", "8"), ("C3", "9"), ("D3", "10"), ("B4", "9")]);
    list(&mut book, "$C1:$D1", vec![(2, 2, 2, 2), (4, 2, 4, 2)]);
    let look = |book: &HostSession| format!("{}, {}, {}, {}", items(book, "B1"), items(book, "B2"), items(book, "B4"), shown(book, "A1 A2"));
    let before = look(&book);
    let change = sort(&book, "A1", "B2", 1, false);
    command(&mut book, change);
    holds(&mut book, look, &before, &before.replace("2 1", "1 2"));
}

/// The cells that a paste skips as blank keep their rules.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_971p_40__skipped_blanks_keep_their_rules() {
    let mut book = book(&pair("B2:B3", "B2=7"));
    put(&mut book, &[("A2", "3"), ("B2", "7"), ("B3", "7")]);
    let look = |book: &HostSession| format!("{} {}", shown(book, "B2 B3"), rules(book, "B2 B3"));
    let before = look(&book);
    assert_eq!(before, "7 7 syes syes");
    let snapshot = CopySnapshot::capture(book.host(), area(&book, "A2", "A3")).unwrap();
    let source = PasteSource::Snapshot { snapshot: &snapshot, cut: false };
    let plan = prepare_paste(book.host(), source, area(&book, "B2", "B2"), PasteMode::All)
        .unwrap()
        .with_cell_options(book.host(), PasteCellOptions { skip_blanks: true, arithmetic: None })
        .unwrap();
    command(&mut book, W::Paste(plan));
    holds(&mut book, look, &before, "3 7 -free syes");
    let priorities: Vec<_> = book.host().model().definitions().conditional_rules(sheet(&book)).iter().map(|rule| rule.priority).collect();
    assert_eq!(priorities, [1, 2]);
}

/// Cells that move take a validation made in this session along as they take one of the file (Excel 16.0.20729).
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_971p_40__a_new_validation_moves_when_cells_are_inserted() {
    let mut book = book("");
    put(&mut book, &[("A2", "7"), ("A3", "8"), ("B1", "8")]);
    list(&mut book, "$A$2:$A$3", vec![(1, 2, 1, 2)]);
    let edits = shift_cell_edits(book.host(), area(&book, "A2", "A2"), true, true).unwrap();
    let opened = again(&mut book);
    assert_eq!(shift_cell_edits(opened.host(), area(&opened, "A2", "A2"), true, true).unwrap().len(), edits.len());
    // The list goes along with its cells (Excel 16.0.20729, 26 December 2026).
    edit(&mut book, edits);
    let look = |book: &HostSession| book.host().model().definitions().validations(sheet(book))[0].formula1.clone().unwrap();
    holds(&mut book, look, "$A$2:$A$3", "$A$3:$A$4");
    assert_eq!(items(&book, "B1"), "7 8");
}

/// A filter whose range the file writes with `$` moves with its columns.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_971p_40__a_filter_with_dollar_signs_moves_with_its_columns() {
    let mut book = book(r#"<autoFilter ref="$A$1:$B$3"><filterColumn colId="1"><filters><filter val="9"/></filters></filterColumn><sortState ref="$A$2:$B$3"><sortCondition ref="$B$2:$B$3"/></sortState></autoFilter>"#);
    put(&mut book, &[("A1", "Item"), ("B1", "Qty"), ("A2", "x"), ("B2", "5"), ("A3", "y"), ("B3", "9")]);
    let insert = axis(&book, Axis::Columns, AxisChange::Insert, 1);
    edit(&mut book, vec![insert]);
    let look = |book: &HostSession| {
        let filter = book.host().model().definitions().auto_filter(sheet(book)).unwrap();
        format!("{}-{} {:?}", filter.area.first().column(), filter.area.last().column(), filter.columns.keys().collect::<Vec<_>>())
    };
    holds(&mut book, look, "1-2 [2]", "2-3 [3]");
    let bytes = saved(&mut book);
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(bytes));
    let xml = calc_doc::open(source, &OpenPolicy::default()).unwrap().package().read_part(SHEET).unwrap().to_vec();
    let xml = String::from_utf8(xml).unwrap();
    assert!(xml.contains(r#"<sortCondition ref="C2:C3""#), "{xml}");
}

/// Renaming a name reaches the lists and the thresholds that use it.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_971p_40__a_renamed_name_stays_in_its_rules() {
    let mut book = named("");
    put(&mut book, &[("C1", "7"), ("C2", "8"), ("A2", "7")]);
    list(&mut book, "Rate", vec![(2, 1, 3, 1)]);
    rename(&mut book, "Rate", "YieldRate");
    let formula = |book: &HostSession| book.host().model().definitions().validations(sheet(book))[0].formula1.clone().unwrap();
    holds(&mut book, |book| format!("{} {}", formula(book), items(book, "A2")), "Rate 7 8", "YieldRate 7 8");
    // The file's own validation follows as well.
    let mut book = again(&mut book);
    rename(&mut book, "YieldRate", "Rate");
    holds(&mut book, |book| format!("{} {}", formula(book), items(book, "A2")), "YieldRate 7 8", "Rate 7 8");

    let mut book = named(&bars("formula", "FloorVal"));
    put(&mut book, &[("A1", "7"), ("A2", "10")]);
    assert_eq!(bar(&book, "A1"), Some(0.5));
    rename(&mut book, "FloorVal", "BoundVal");
    holds(&mut book, |book| format!("{:?}", bar(book, "A1")), "Some(0.5)", "Some(0.5)");
    let rule = &book.host().model().definitions().conditional_rules(sheet(&book))[0];
    assert_eq!(rule.threshold_formulas, ["BoundVal"]);
}

/// Rows hidden by the sheet's default stay where they are in a sort.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_971p_40__a_sort_leaves_the_rows_that_a_sheet_hides_by_default() {
    let mut book = opened(&package_with_part_from(&blank_package(), SHEET, |xml| {
        let start = xml.find("<sheetData").unwrap();
        format!(
            r#"{}<sheetFormatPr defaultRowHeight="15" zeroHeight="1"/><sheetData><row r="1"><c r="A1"><v>2</v></c></row><row r="3"><c r="A3"><v>1</v></c></row></sheetData></worksheet>"#,
            &xml[..start]
        )
    }));
    assert!(book.host().sheet_geometry(sheet(&book)).unwrap().row_hidden(2));
    let change = sort(&book, "A1", "A3", 1, false);
    command(&mut book, change);
    holds(&mut book, |book| shown(book, "A1 A2 A3"), "2 - 1", "1 - 2");
}

/// A rule stays when an earlier change of the same step moved its first cell under a deleted row.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_971p_40__two_changes_of_rows_do_not_lose_the_first_cell_of_a_rule() {
    let mut book = book(&pair("B2 D5", "$A2=7"));
    put(&mut book, &[("A5", "7"), ("D5", "1")]);
    let edits = [(AxisChange::Insert, 1), (AxisChange::Delete, 3)].map(|(change, row)| axis(&book, Axis::Rows, change, row)).to_vec();
    edit(&mut book, edits);
    holds(&mut book, |book| rules(book, "D5"), "syes", "syes");
    // The row that the first cell has left can go as well.
    let mut book = self::book(&pair("B2 D5", "$A2=7"));
    put(&mut book, &[("A5", "7"), ("D5", "1")]);
    let edits = [(AxisChange::Insert, 1), (AxisChange::Delete, 2)].map(|(change, row)| axis(&book, Axis::Rows, change, row)).to_vec();
    edit(&mut book, edits);
    holds(&mut book, |book| rules(book, "D5"), "syes", "syes");
}

/// A cut changes a rule as its first cell reads it, and the rule stays one: Excel 16.0.20625 says `=D2>1 on B2:B3`
/// after A2, which only B2 reads, went to D2, and leaves `=A2>1 on B2:B3` when A3 goes.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_971p_40__a_cut_changes_a_rule_as_each_cell_reads_it() {
    // Each cell goes on reading the cell it read (Excel 16.0.20729, 26 December 2026).
    for (from, to, texts) in [("A2", "D2", "B2 $D2=7 B3 $A3=7"), ("A3", "D4", "B2 $A2=7 B3 $D4=7")] {
        let mut book = book(&pair("B2:B3", "$A2=7"));
        put(&mut book, &[("A2", "9"), ("A3", "7"), ("B3", "1")]);
        assert_eq!(rules(&book, "B2 B3"), "cno syes");
        cut(&mut book, from, to);
        holds(&mut book, said, "B2:B3 $A2=7", texts);
        assert_eq!(rules(&book, "B2 B3"), "cno syes");
    }
    // A long rule falls into three parts, of which the outer two stay one rule.
    let mut book = book(&pair("B1:C100000", "$A1+B$7=7"));
    cut(&mut book, "A50", "D50");
    assert_eq!(said(&book), "B1:C49,B51:C100000 $A1+B$7=7 B50:C50 $D50+B$7=7");

    // The rule of the cut cells themselves: B2 reads B3, which goes along, and B3 reads B4, which stays.
    let mut book = self::book(&pair("B2:B3", "B3=7"));
    put(&mut book, &[("B2", "1"), ("B3", "7"), ("B4", "7")]);
    let snapshot = CopySnapshot::capture(book.host(), area(&book, "B2", "B3")).unwrap();
    let source = PasteSource::Snapshot { snapshot: &snapshot, cut: true };
    let plan = prepare_paste(book.host(), source, area(&book, "D2", "D2"), PasteMode::All).unwrap();
    command(&mut book, W::Paste(plan));
    holds(&mut book, |book| rules(book, "B2 D2 D3"), "syes -free -free", "-free syes syes");
    assert_eq!(said(&book), "D2 D3=7 D3 B4=7");
    put(&mut book, &[("B4", "8")]);
    assert_eq!(rules(&book, "D2 D3"), "syes cno");
}

/// A paste isn't stopped by a rule, as in Excel (16.0.20729, 26 December 2026), and an entry in several cells is checked as
/// a whole.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_971p_40__a_paste_is_not_checked_and_an_entry_is_as_a_whole() {
    let rule = r#"<dataValidations count="1"><dataValidation type="custom" showErrorMessage="1" sqref="B1"><formula1>B1&lt;A1</formula1></dataValidation></dataValidations>"#;
    for (start, new, valid) in [("1", "10", "-yes"), ("10", "1", "-no")] {
        let mut book = book(rule);
        put(&mut book, &[("A1", start)]);
        let source = PasteSource::External(vec![vec![new.into(), "5".into()]]);
        let plan = prepare_paste(book.host(), source, area(&book, "A1", "A1"), PasteMode::Values).unwrap();
        command(&mut book, W::Paste(plan));
        assert_eq!((shown(&book, "A1 B1"), rules(&book, "B1")), (format!("{new} 5"), valid.into()));
    }
    // Values that one entry puts in several cells, too: B1 and A1 are equal then.
    let mut book = book(&rule.replace("&lt;", "="));
    put(&mut book, &[("A1", "1")]);
    let areas = vec![area(&book, "A1", "B1")];
    let origin = at(&book, "A1");
    let typed = book.prepare_typed(origin, "4", &areas).unwrap();
    edit(&mut book, typed.edits);
    assert_eq!(shown(&book, "A1 B1"), "4 4");
}

/// A condition over a range judges by its first cell, at entry as in the audit (Excel 16.0.20729, 26 December 2026).
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_971p_40__an_entry_and_the_audit_judge_a_range_alike() {
    for (formula, allowed) in [("$A$2:$A$3&gt;0", true), ("$A$2:$A$3", true), ("$A$3&gt;0", false), ("$A$2&gt;0", true), ("$A$2:$A$3=0", false)] {
        let mut book = book(&format!(r#"<dataValidations count="1"><dataValidation type="custom" showErrorMessage="1" sqref="B3"><formula1>{formula}</formula1></dataValidation></dataValidations>"#));
        put(&mut book, &[("A2", "1"), ("A3", "0")]);
        let at = at(&book, "B3");
        assert_eq!(book.dispatch(SkinIntent::EnterCell { at, text: "5".into() }).accepted(), allowed, "{formula}");
        let five = CellEdit::Set { at, input: CellInput::Number(calc_doc_model::FiniteNumber::new(5.).unwrap()) };
        edit(&mut book, vec![five]);
        assert_eq!(rules(&book, "B3"), if allowed { "-yes" } else { "-no" }, "{formula}");
    }
}

/// A condition that gives an error allows nothing, at entry as in the audit (Excel 16.0.20625, 25 December 2026).
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_971p_40__a_condition_that_gives_an_error_allows_nothing() {
    for (formula, allowed) in [("1/A3", false), ("FALSE", false), ("A3&gt;1", false), ("TRUE", true)] {
        let mut book = book(&format!(r#"<dataValidations count="1"><dataValidation type="custom" allowBlank="1" showErrorMessage="1" sqref="B3"><formula1>{formula}</formula1></dataValidation></dataValidations>"#));
        put(&mut book, &[("A3", "0")]);
        let cell = at(&book, "B3");
        let seven = CellEdit::Set { at: cell, input: CellInput::Number(calc_doc_model::FiniteNumber::new(7.).unwrap()) };
        edit(&mut book, vec![seven]);
        assert_eq!(rules(&book, "B3"), if allowed { "-yes" } else { "-no" }, "{formula}");
        assert_eq!(book.dispatch(SkinIntent::EnterCell { at: cell, text: "5".into() }).accepted(), allowed, "{formula}");
        assert_eq!(shown(&book, "B3"), if allowed { "5" } else { "7" }, "{formula}");
    }
}

/// An Above Average format leaves errors out and counts a cell in two of its areas twice (Excel 16.0.20625,
/// 25 December 2026).
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_971p_40__above_average_leaves_out_errors_and_counts_a_cell_twice() {
    let colored = |areas: &str, cells: &[(&str, &str)]| {
        let mut book = book(&format!(
            r#"<conditionalFormatting sqref="{areas}"><cfRule type="aboveAverage" priority="1"/></conditionalFormatting>"#
        ));
        put(&mut book, cells);
        let host = book.host();
        (1..=8).filter(|row| {
            let at = CellKey::new(sheet(&book), *row, 1).unwrap();
            host.conditional_formats(at.sheet()).explain(host, at).iter().any(|(_, said)| said.starts_with("Condition true"))
        }).map(|row| row.to_string()).collect::<Vec<_>>().join(" ")
    };
    let three = [("A1", "0"), ("A2", "6"), ("A3", "10")];
    assert_eq!(colored("A1:A3", &three), "2 3");
    assert_eq!(colored("A1:A3 A3", &three), "3");
    let mixed = [("A2", "1"), ("A3", "Hi"), ("A4", "=NA()"), ("A6", "hi"), ("A7", "5"), ("A8", "5")];
    assert_eq!(colored("A2:A8", &mixed), "7 8");
}

/// Reapply filters a table again and sorts what it shows as it was sorted last, in one step.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_971p_40__reapply_repeats_the_sort_of_a_table() {
    let mut book = book("");
    put(&mut book, &[("A1", "Item"), ("B1", "Amount"), ("A2", "x"), ("B2", "5"), ("A3", "y"), ("B3", "9"), ("A4", "z"), ("B4", "2")]);
    let change = TableChange::Create { area: area(&book, "A1", "B4"), name: "Sales".into() };
    let revision = book.host().revision().get();
    command(&mut book, W::Table { revision, change });
    let change = sort(&book, "A2", "B4", 2, true);
    command(&mut book, change);
    let header = at(&book, "B1");
    let criteria = C::Values { values: vec!["9".into(), "5".into(), "10".into()], blank: false };
    let edits = prepare_filter_criteria(book.host(), header, Some(criteria)).unwrap();
    edit(&mut book, edits);
    put(&mut book, &[("B3", "10"), ("B4", "5")]);
    let look = |book: &HostSession| {
        let filter = book.host().model().definitions().tables()[0].filter.clone().unwrap();
        format!("{} {:?}", shown(book, "A2 B2 A3 B3 A4 B4"), filter.filtered_rows)
    };
    assert_eq!(look(&book), "y 9 x 10 z 5 {4}");
    let edits = prepare_filter_reapply(book.host(), header).unwrap();
    edit(&mut book, edits);
    holds(&mut book, look, "y 9 x 10 z 5 {4}", "x 10 y 9 z 5 {}");
    // A row that the filter hides now stays where it is.
    put(&mut book, &[("B2", "3"), ("B3", "5"), ("B4", "9")]);
    let edits = prepare_filter_reapply(book.host(), header).unwrap();
    edit(&mut book, edits);
    assert_eq!(look(&book), "x 3 z 9 y 5 {2}");
}

/// Reapply sorts a table and a sheet's own list as they were sorted last: by values, by a list, with upper case or by a
/// color, also after the file is opened again.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_971p_40__reapply_sorts_in_the_way_of_the_last_sort() {
    let red = |book: &mut HostSession, cell: &str| {
        let areas = vec![area(book, cell, cell)];
        command(book, W::FormatCells { areas, patch: FormatPatch { fill: Some("#FF0000".into()), font_color: Some("#FF0000".into()), ..Default::default() } });
    };
    let order = vec!["low".to_owned(), "mid".into(), "high".into()];
    let cases = [
        ("values", ["c", "a", "b"], "a b c", [("A2", "c"), ("A4", "a")], "a b c", SortOptions::default()),
        ("list", ["high", "low", "mid"], "low mid high", [("A2", "high"), ("A4", "low")], "low mid high",
            SortOptions { custom_orders: vec![order], ..Default::default() }),
        ("case", ["b", "A", "a"], "a A b", [("A2", "A"), ("A3", "a")], "a A b", SortOptions { case_sensitive: true, ..Default::default() }),
        ("font", ["x", "y", "z"], "y x z", [("A3", "x"), ("A4", "z")], "y z x",
            SortOptions { marks: vec![Some(SortMark::Font(Some("#FF0000".into())))], ..Default::default() }),
        ("color", ["x", "y", "z"], "y x z", [("A3", "x"), ("A4", "z")], "y z x",
            SortOptions { marks: vec![Some(SortMark::Fill(Some("#FF0000".into())))], ..Default::default() }),
    ];
    for table in [true, false] {
        for (name, values, first, changes, last, options) in cases.clone() {
            let mut book = book("");
            put(&mut book, &[("A1", "Item"), ("B1", "No"), ("A2", values[0]), ("A3", values[1]), ("A4", values[2]), ("B2", "1"), ("B3", "2"), ("B4", "3")]);
            red(&mut book, "A3");
            let list = area(&book, "A1", "B4");
            if table {
                let revision = book.host().revision().get();
                command(&mut book, W::Table { revision, change: TableChange::Create { area: list, name: "Items".into() } });
            } else {
                filter(&mut book, F::Enable { area: list });
            }
            let W::SortRowsWithOptions { area, keys, header, revision, .. } = sort(&book, "A2", "B4", 1, false) else { unreachable!() };
            command(&mut book, W::SortRowsWithOptions { area, keys, header, revision, options });
            assert_eq!(shown(&book, "A2 A3 A4"), first, "{name}, table: {table}");
            for mut book in [again(&mut book), book] {
                put(&mut book, &changes);
                if matches!(name, "font" | "color") {
                    red(&mut book, "A4");
                }
                let edits = prepare_filter_reapply(book.host(), at(&book, "A1")).unwrap();
                edit(&mut book, edits);
                assert_eq!(shown(&book, "A2 A3 A4"), last, "{name}, table: {table}");
            }
        }
    }
}

/// A text that reads like the inner form of a listed date is an entry of its own.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_971p_40__a_text_like_a_date_is_chosen_on_its_own() {
    let mut book = book("");
    put(&mut book, &[("A1", "Date"), ("A2", "45292"), ("A3", "'2024-01-01 00:00:00"), ("A4", "other")]);
    let areas = vec![area(&book, "A2", "A2")];
    command(&mut book, W::FormatCells { areas, patch: FormatPatch { number_format: Some("mm/dd/yyyy".into()), ..Default::default() } });
    let range = area(&book, "A1", "A4");
    filter(&mut book, F::Enable { area: range });
    let header = at(&book, "A1");
    let listed: Vec<_> = filter_menu(book.host(), header).unwrap().values.into_iter().map(|value| value.text).collect();
    for (chosen, hidden) in [(&listed[..2], "{4}"), (&listed[..1], "{3, 4}"), (&listed[1..2], "{2, 4}")] {
        let edits = prepare_filter_header(book.host(), header, chosen.to_vec(), false, false).unwrap();
        edit(&mut book, edits);
        let filter = book.host().model().definitions().auto_filter(sheet(&book)).unwrap();
        assert_eq!(format!("{:?}", filter.filtered_rows), hidden, "{chosen:?}");
    }
}

/// A threshold that the file gives as a formula is one also when it is a constant, or when its kind is a number.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_971p_40__every_threshold_formula_counts_and_moves() {
    for (kind, low) in [("formula", "0"), ("formula", "0+0"), ("num", "0"), ("num", "0+0")] {
        let mut book = book(&bars(kind, low));
        put(&mut book, &[("A1", "5"), ("A2", "10")]);
        assert_eq!(bar(&book, "A1"), Some(0.5), "{kind} {low}");
    }
    let mut book = book(&bars("num", "$B$1"));
    put(&mut book, &[("A1", "7"), ("A2", "10"), ("B1", "4")]);
    assert_eq!(bar(&book, "A1"), Some(0.5));
    let insert = axis(&book, Axis::Rows, AxisChange::Insert, 1);
    edit(&mut book, vec![insert]);
    holds(&mut book, |book| format!("{:?} {:?}", bar(book, "A1"), bar(book, "A2")), "Some(0.5) Some(0.9)", "None Some(0.5)");
    // It stays of the kind "num" (Excel 16.0.20729, 26 December 2026).
    let source = calc_doc::open(Arc::new(MemorySource::new(saved(&mut book))) as Arc<dyn PackageRead>, &OpenPolicy::default()).unwrap();
    let sheet = String::from_utf8(source.package().read_part(SHEET).unwrap()).unwrap();
    assert!(sheet.contains(r#"type="num" val="$B$2""#), "{sheet}");
}

/// Three files that stopped the program: an empty condition, a color scale without points, a filter column off the sheet.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_971p_40__broken_rules_of_a_file_do_not_stop_the_program() {
    let mut book = book(r#"<conditionalFormatting sqref="B2"><cfRule type="expression" priority="1"><formula/></cfRule></conditionalFormatting>"#);
    put(&mut book, &[("B2", "1")]);
    let insert = axis(&book, Axis::Rows, AxisChange::Insert, 1);
    edit(&mut book, vec![insert]);
    assert_eq!(shown(&again(&mut book), "B2 B3"), "- 1");

    let mut book = self::book(r#"<conditionalFormatting sqref="A1"><cfRule type="colorScale" priority="1"><colorScale/></cfRule></conditionalFormatting>"#);
    put(&mut book, &[("A1", "5")]);
    let look = book.host().conditional_formats(sheet(&book)).look(book.host(), at(&book, "A1"));
    assert!(look.is_none_or(|look| look.fill.is_none()));

    let mut book = self::book(r#"<autoFilter ref="A1:B3"><filterColumn colId="4294967295"/></autoFilter>"#);
    let insert = axis(&book, Axis::Columns, AxisChange::Insert, 1);
    edit(&mut book, vec![insert]);
    let filter = again(&mut book);
    let filter = filter.host().model().definitions().auto_filter(sheet(&filter)).unwrap().area;
    assert_eq!((filter.first().column(), filter.last().column()), (2, 3));
}

/// What a macro or a dialog changes of a validation rule that came with the file is saved, not the file's own rule.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_3zb90__a_changed_validation_of_the_file_is_saved_as_changed() {
    let rule = r#"<dataValidations count="1"><dataValidation type="whole" showErrorMessage="1" errorTitle="Old" imeMode="hiragana" sqref="A1:A2"><formula1>1</formula1><formula2>9</formula2></dataValidation></dataValidations>"#;
    let mut book = book(rule);
    let held = |book: &HostSession| book.host().model().definitions().validations(sheet(book))[0].clone();
    assert_eq!(held(&book).ime_mode.as_deref(), Some("hiragana"));
    let change = |book: &mut HostSession, change: &dyn Fn(&mut Validation)| {
        let mut rule = held(book);
        change(&mut rule);
        let sheet = sheet(book);
        edit(book, vec![CellEdit::Validations { sheet, rules: vec![rule] }]);
        *book = again(book);
    };
    change(&mut book, &|rule| (rule.error_title, rule.ime_mode) = (Some("New".into()), None));
    assert_eq!((held(&book).error_title.as_deref(), held(&book).ime_mode, held(&book).formula2.as_deref()), (Some("New"), None, Some("9")));
    change(&mut book, &|rule| (rule.operator, rule.formula2) = ("greaterThan".into(), None));
    assert_eq!((held(&book).operator.as_str(), held(&book).formula1.as_deref(), held(&book).formula2), ("greaterThan", Some("1"), None));
}

/// Conditions that ask for cells of another sheet, which Excel writes in the worksheet's extension list only.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_3zb90__a_condition_on_another_sheet_is_shown_kept_and_edited() {
    let mut two = book("");
    edit(&mut two, vec![CellEdit::Sheet(calc_doc_model::SheetEdit::Insert {
        key: calc_doc_model::SheetKey::new(2),
        name: calc_doc_model::SheetName::new(calc_value::ExcelText::from_interop_assignment("Other")).unwrap(),
        position: std::num::NonZeroU32::new(2).unwrap(),
    })]);
    let rules = r#"<extLst><ext uri="{78C0D931-6437-407d-A8EE-F0AAD7539E65}" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main"><x14:conditionalFormattings>
<x14:conditionalFormatting xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><x14:cfRule type="expression" priority="2" id="{00000001-0000-0000-0000-000000000001}"><xm:f>A1=Other!$A$1</xm:f><x14:dxf><font><b/></font><fill><patternFill><bgColor rgb="FF00B050"/></patternFill></fill></x14:dxf></x14:cfRule><x14:cfRule type="cellIs" priority="1" stopIfTrue="1" operator="between" id="{00000001-0000-0000-0000-000000000002}"><xm:f>Other!$B$1</xm:f><xm:f>Other!$B$2</xm:f><x14:dxf><fill><patternFill><bgColor rgb="FFFF0000"/></patternFill></fill><border><left style="thin"><color auto="1"/></left></border></x14:dxf></x14:cfRule><xm:sqref>A1:A4</xm:sqref></x14:conditionalFormatting>
<x14:conditionalFormatting xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><x14:cfRule type="containsText" priority="3" operator="containsText" id="{00000001-0000-0000-0000-000000000003}"><xm:f>NOT(ISERROR(SEARCH(Other!$C$1,B1)))</xm:f><xm:f>Other!$C$1</xm:f><x14:dxf><font><color rgb="FF0000FF"/></font></x14:dxf></x14:cfRule><xm:sqref>B1:B4</xm:sqref></x14:conditionalFormatting>
</x14:conditionalFormattings></ext></extLst>"#;
    let mut book = opened(&package_with_part_from(&saved(&mut two), SHEET, |xml| xml.replace("</worksheet>", &format!("{rules}</worksheet>"))));
    let other = book.host().sheets()[1].id();
    for (column, row, text) in [(1, 1, "7"), (2, 1, "20"), (2, 2, "30"), (3, 1, "oak")] {
        go(&mut book, SkinIntent::EnterCell { at: CellKey::new(other, row, column).unwrap(), text: text.into() });
    }
    put(&mut book, &[("A1", "7"), ("A2", "8"), ("A3", "25"), ("B2", "an oak"), ("B3", "a fir")]);
    // For each cell its fill, or its font color, or that it is bold.
    let look = |book: &HostSession, sheet: usize, cells: &str| {
        let host = book.host();
        let formats = host.conditional_formats(host.sheets()[sheet].id());
        let text = cells.split(' ').map(|cell| {
            let own = at(book, cell);
            let at = CellKey::new(host.sheets()[sheet].id(), own.row(), own.column()).unwrap();
            formats.look(host, at).map_or("-".into(), |look| {
                let color = look.fill.or(look.font_color).map(|color| format!("{color:?}")).unwrap_or_default();
                let digits: String = color.chars().filter(char::is_ascii_digit).collect();
                format!("{digits}{}", if look.bold == Some(true) { "b" } else { "" })
            })
        }).collect::<Vec<_>>().join(" ");
        assert_eq!(formats.refused(), 0);
        text
    };
    let first = look(&book, 0, "A1 A2 A3 A4 B1 B2 B3");
    let shown: Vec<&str> = first.split(' ').collect();
    assert!(shown[0].ends_with('b') && !shown[2].ends_with('b'), "{first}");
    assert_eq!((shown[1], shown[3], shown[4], shown[6]), ("-", "-", "-", "-"), "{first}");
    assert!(shown[2] != "-" && shown[5] != "-", "{first}");
    assert_eq!(look(&again(&mut book), 0, "A1 A2 A3 A4 B1 B2 B3"), first);
    // Saved as they came: in the extension list, each with its own format.
    let xml = |book: &mut HostSession, part: &str| super::round_trip::part_text(&saved(book), part);
    let kept = |text: &str| (text.matches("<x14:cfRule ").count(), text.matches("<x14:dxf").count(), text.matches("<cfRule ").count());
    assert!(xml(&mut book, SHEET).contains(rules.split('\n').nth(1).unwrap()));

    // A row above moves the cells and the rules.
    let row = axis(&book, Axis::Rows, AxisChange::Insert, 1);
    edit(&mut book, vec![row]);
    assert_eq!(look(&book, 0, "A2 A3 A4 A5 B2 B3 B4"), first);
    let text = xml(&mut book, SHEET);
    assert_eq!(kept(&text), (3, 3, 0), "{text}");
    assert!(text.contains("<xm:f>A2=Other!$A$1</xm:f>") && text.contains("<xm:sqref>A2:A5</xm:sqref>"), "{text}");
    assert_eq!(look(&again(&mut book), 0, "A2 A3 A4 A5 B2 B3 B4"), first);

    // A copy of the sheet has them too.
    let copy = book.prepare_sheet_copy(sheet(&book), None).unwrap();
    edit(&mut book, copy.edits().to_vec());
    book.finish_sheet_copy(&copy);
    assert_eq!(look(&book, 2, "A2 A3 A4 A5 B2 B3 B4"), first);
    let mut opened_again = again(&mut book);
    assert_eq!(look(&opened_again, 2, "A2 A3 A4 A5 B2 B3 B4"), first);
    let styles = |book: &mut HostSession| xml(book, "xl/styles.xml").matches("<dxf>").count();
    assert_eq!(styles(&mut opened_again), 0);

    // A new format is one of the workbook's, and the rule goes into the worksheet with it.
    let green = DifferentialFormat { font: Some(Font { bold: true, ..Font::default() }), ..DifferentialFormat::default() };
    conditional(&mut book, Some(2), ConditionalChange::Format { dxf: Box::new(green) });
    assert_eq!(look(&book, 0, "B3 B4"), "b -");
    let text = xml(&mut book, SHEET);
    assert_eq!(kept(&text), (2, 2, 1), "{text}");
    assert_eq!(look(&again(&mut book), 0, "A2 A3 A4 B3 B4"), format!("{} {} {} b -", shown[0], shown[1], shown[2]));
    conditional(&mut book, Some(0), ConditionalChange::Remove);
    assert_eq!(kept(&xml(&mut book, SHEET)), (1, 1, 1));
}

/// Formats go onto cells that a condition on another sheet covers already: Excel writes that rule in the worksheet's
/// extension list only.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_3zb90__formats_are_pasted_where_a_condition_reads_another_sheet() {
    let mut two = book("");
    edit(&mut two, vec![CellEdit::Sheet(calc_doc_model::SheetEdit::Insert {
        key: calc_doc_model::SheetKey::new(2),
        name: calc_doc_model::SheetName::new(calc_value::ExcelText::from_interop_assignment("Other")).unwrap(),
        position: std::num::NonZeroU32::new(2).unwrap(),
    })]);
    let rules = r#"<extLst><ext uri="{78C0D931-6437-407d-A8EE-F0AAD7539E65}" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main"><x14:conditionalFormattings><x14:conditionalFormatting xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><x14:cfRule type="expression" priority="89" id="{00000001-0000-0000-0000-000000000001}"><xm:f>AND(A1&lt;&gt;"", ISNA(MATCH(A1, Other!$B$1:$B$3, 0)))</xm:f><x14:dxf><fill><patternFill><bgColor rgb="FFFF0000"/></patternFill></fill></x14:dxf></x14:cfRule><xm:sqref>A1 A4:A1048576</xm:sqref></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst>"#;
    let mut book = opened(&package_with_part_from(&saved(&mut two), SHEET, |xml| xml.replace("</worksheet>", &format!("{rules}</worksheet>"))));
    let snapshot = CopySnapshot::capture(book.host(), area(&book, "A1", "C1")).unwrap();
    let edits = snapshot.edits(book.host(), area(&book, "A4", "C400"), PasteMode::Formats, false, None).unwrap();
    edit(&mut book, edits);
    let xml = super::round_trip::part_text(&saved(&mut book), SHEET);
    assert!(xml.contains("A4") && xml.contains("Other!$B$1:$B$3"), "{xml}");
}

/// An empty cell in a list's source is no 0: a typed 0, =0 or =7-7 is refused, and allowed beside a 0 that is there. An
/// empty text allows none either (Excel 16.0.20729, en-ZA, 1 January 2027).
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn a_list_with_an_empty_cell_refuses_a_typed_zero() {
    for (cell, zeros) in [("", false), ("0", true), ("=1-1", true), ("=\"\"", false)] {
        let mut book = book("");
        put(&mut book, &[("A1", "11"), ("A3", "33")]);
        if !cell.is_empty() {
            put(&mut book, &[("A2", cell)]);
        }
        list(&mut book, "$A$1:$A$3", vec![(1, 2, 1, 2)]);
        let at = at(&book, "B1");
        for (text, allowed) in [("0", zeros), ("=0", zeros), ("=7-7", zeros), ("11", true), ("77", false)] {
            assert_eq!(book.dispatch(SkinIntent::EnterCell { at, text: text.into() }).accepted(), allowed, "{text} beside {cell:?}");
        }
    }
}
