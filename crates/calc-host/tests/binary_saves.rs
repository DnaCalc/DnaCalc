//! What an .xlsb save writes back into the binary parts: after each change the .xlsb file opens to the same workbook as
//! the .xlsx file of the same change, and an unchanged part keeps its bytes.
#![allow(non_snake_case)]

use super::round_trip::package_with_part_from;
use calc_host::value::{CellKey, GridArea, SheetId};
use calc_host::{
    TableChange, Axis, AxisChange, AxisEdit, NameEdit, NameScope,
    BorderPatch, CellInput, ConditionalChange, FilterChange, FilterCriteria, FilterOperator, FilterPredicate, FormatPatch, HostOptions, HostSession, MemorySource, OpenPolicy, SaveFormat,
    PageSetupChange, SavePolicy, SheetChange, SkinIntent, StyleColor, WorkbookCommand,
};
use std::sync::Arc;

const FEATURES: &[u8] = include_bytes!("../../calc-doc/tests/fixtures/dc_5sr/features.xlsb");
const LOCAL: &[u8] = include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/local.xlsb");
const ORACLE: &[u8] = include_bytes!("fixtures/dc_ylr/oracle.xlsb");

fn open(bytes: &[u8]) -> HostSession {
    HostSession::open(Arc::new(MemorySource::new(bytes.to_vec())), &OpenPolicy::default(), HostOptions::default())
        .expect("it opens")
}

fn save(book: &mut HostSession, format: SaveFormat) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    book.save(&SavePolicy { format, ..SavePolicy::default() }, &mut bytes).map_err(|error| error.to_string())?;
    Ok(bytes)
}

fn act(book: &mut HostSession, intent: SkinIntent) {
    let receipt = book.dispatch(intent);
    assert!(receipt.accepted(), "{:?}", receipt.error);
}

fn command(book: &mut HostSession, command: WorkbookCommand) {
    act(book, SkinIntent::Command(command));
}

fn first(book: &HostSession) -> SheetId {
    book.host().sheets()[0].id()
}

fn area(sheet: SheetId, from: (u32, u32), to: (u32, u32)) -> GridArea {
    GridArea::new(CellKey::new(sheet, from.0, from.1).unwrap(), CellKey::new(sheet, to.0, to.1).unwrap()).unwrap()
}

/// A literal name spelled `_xludf.X` is `_xludf._xludf.X` in a binary file's model, and Excel's XML files drop one prefix.
fn spelled(formula: &str) -> String {
    // A reference to a deleted sheet is an error alone in a binary file.
    let mut parts = formula.replace("_xludf._xludf.", "_xludf.").split("#REF!").map(str::to_owned).collect::<Vec<_>>();
    for part in parts.iter_mut().skip(1) {
        *part = part.trim_start_matches(|c: char| c == '$' || c == ':' || c.is_ascii_alphanumeric()).to_owned();
    }
    parts.join("#REF!")
}

/// What a workbook holds, one line each.
fn told(book: &HostSession) -> Vec<String> {
    let host = book.host();
    let (model, definitions) = (host.model(), host.model().definitions());
    let mut out = vec![
        format!("sheets {:?}", model.sheets()),
        format!("names {:?}", {
            let mut names: Vec<_> = definitions.names().iter().map(|name| spelled(&format!("{name:?}"))).collect();
            names.sort();
            names
        }),
        format!("tables {:?}", definitions.tables()),
        format!("data tables {:?}", definitions.data_tables()),
    ];
    out.extend(definitions.arrays().map(|array| format!("array {:?} {:?} {:?}", array.anchor(), array.kind(), array.area())));
    for entry in model.sheets() {
        out.extend(model.sheet_cells(entry.id()).into_iter().flatten().map(|(at, input)| match input {
            CellInput::Formula(text) => format!("{at:?} ={}", spelled(&text.text().to_string_lossy())),
            other => format!("{at:?} {other:?}"),
        }));
        let Some(sheet) = host.loaded().sheet(entry.id()) else { continue };
        out.extend(sheet.styled_cells().map(|cell| format!("{:?} style {cell:?}", entry.id())));
        // A column without a width has the sheet's in a binary file.
        out.push(format!("{:?}", sheet.geometry()).replace("Some(9.140625)", "None"));
        out.push(format!("filter {:?}", definitions.auto_filter(entry.id())));
        out.push(format!("page {:?}", definitions.page_setup(entry.id())));
        out.push(format!("tab {:?}", definitions.tab_color(entry.id())));
        out.push(format!("{:?}", sheet.conditional_formats()));
        out.extend(sheet.validations().iter().map(|rule| {
            let mut rule = rule.clone();
            rule.source = None;
            format!("{rule:?}")
        }));
    }
    let formats: Vec<_> = definitions.cell_formats().collect();
    out.push(format!("formats {formats:?}"));
    out
}

/// Makes `change` in each workbook, saves it both ways and compares what opens again.
fn same_as_xml(name: &str, change: &dyn Fn(&mut HostSession)) {
    for (file, bytes) in [("features", FEATURES), ("local", LOCAL), ("oracle", ORACLE)] {
        same(name, file, bytes, change);
    }
}

/// The binary save of `change` in the workbook `bytes`, which opens to the same workbook as its .xlsx save.
fn same(name: &str, file: &str, bytes: &[u8], change: &dyn Fn(&mut HostSession)) -> Vec<u8> {
    let mut book = open(bytes);
    change(&mut book);
    let xml = save(&mut book, SaveFormat::Xml).unwrap();
    let binary = save(&mut book, SaveFormat::Xlsb).unwrap_or_else(|why| panic!("{name} in {file}: {why}"));
    if let Ok(folder) = std::env::var("BINARY_SAVES") {
        std::fs::write(format!("{folder}/{file}-{name}.xlsb"), &binary).unwrap();
        let kind = if xml.windows(14).any(|name| name == b"vbaProject.bin") { "xlsm" } else { "xlsx" };
        std::fs::write(format!("{folder}/{file}-{name}.{kind}"), &xml).unwrap();
    }
    let (wanted, written) = (told(&open(&xml)), told(&open(&binary)));
    for (wanted, written) in wanted.iter().zip(&written) {
        assert_eq!(written, wanted, "{name} in {file}");
    }
    assert_eq!(written.len(), wanted.len(), "{name} in {file}");
    binary
}

fn format(book: &mut HostSession, from: (u32, u32), to: (u32, u32), patch: FormatPatch) {
    let areas = vec![area(first(book), from, to)];
    command(book, WorkbookCommand::FormatCells { areas, patch });
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_binary_save_writes_number_formats_and_looks_of_cells() {
    same_as_xml("number-format", &|book| {
        format(book, (1, 1), (3, 4), FormatPatch { number_format: Some("0.00 \"kg\"".into()), ..FormatPatch::default() });
        format(book, (4, 1), (4, 1), FormatPatch { number_format: Some("0.00%".into()), ..FormatPatch::default() });
    });
    same_as_xml("look", &|book| {
        let look = FormatPatch {
            bold: Some(true),
            italic: Some(true),
            underline_style: Some("doubleAccounting".into()),
            font_name: Some("Georgia".into()),
            font_size: Some("12.5".into()),
            font_color: Some("FF0000".into()),
            fill: Some("FFFF00".into()),
            horizontal: Some("center".into()),
            vertical: Some("top".into()),
            wrap: Some(true),
            rotation: Some(45),
            ..FormatPatch::default()
        };
        format(book, (2, 1), (12, 3), look);
        let edges = BorderPatch { left: true, right: true, top: true, bottom: true, style: "thin".into(), color: "00B050".into() };
        format(book, (3, 2), (5, 6), FormatPatch { borders: Some(edges), locked: Some(false), ..FormatPatch::default() });
        format(book, (6, 1), (6, 4), FormatPatch { strike: Some(true), superscript: Some(true), indent: Some(2), ..FormatPatch::default() });
    });
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_binary_save_writes_rows_columns_merged_cells_and_values_together() {
    same_as_xml("sizes", &|book| {
        let sheet = first(book);
        for (rows, first, size, hidden) in
            [(true, 2, Some(33.0f64), None), (true, 12, None, Some(true)), (false, 1, Some(20.0), None), (false, 5, None, Some(true))]
        {
            command(book, WorkbookCommand::AxisFormat { sheet, rows, first, count: 1, size_bits: size.map(f64::to_bits), hidden });
        }
        let look = FormatPatch { fill: Some("DDEBF7".into()), ..FormatPatch::default() };
        // A whole column, and a whole row.
        format(book, (1, 3), (1_048_576, 3), look.clone());
        format(book, (15, 1), (15, 16_384), look);
    });
    same_as_xml("merged-and-entered", &|book| {
        let sheet = first(book);
        command(book, WorkbookCommand::MergeCells { areas: vec![area(sheet, (20, 1), (21, 3))], across: false });
        for (row, column, text) in [(20, 1, "A title & more"), (22, 1, "12.5"), (22, 2, "=A22*2"), (23, 1, "TRUE"), (24, 1, "#N/A")] {
            act(book, SkinIntent::EnterCell { at: CellKey::new(sheet, row, column).unwrap(), text: text.into() });
        }
        format(book, (22, 1), (22, 2), FormatPatch { number_format: Some("#,##0.000".into()), ..FormatPatch::default() });
        command(book, WorkbookCommand::FreezePanes { sheet, rows: 2, columns: 1 });
    });
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_binary_save_writes_conditional_formats() {
    same_as_xml("conditions", &|book| {
        let sheet = first(book);
        for (kind, operator, formulas) in [
            ("cellIs", "greaterThan", vec!["3".to_owned()]),
            ("expression", "", vec!["A1>$B$2".to_owned()]),
            ("top10", "", Vec::new()),
            ("duplicateValues", "", Vec::new()),
        ] {
            let change = ConditionalChange::Condition {
                kind: kind.into(),
                applies: "B2:D9".into(),
                color: "FFC7CE".into(),
                formulas,
                operator: operator.into(),
                rank: 3,
                percent: false,
                stop: kind == "cellIs",
                format: Box::default(),
            };
            let revision = book.host().revision().get();
            command(book, WorkbookCommand::Conditional { sheet, revision, index: None, change });
        }
    });
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_binary_save_writes_filters_and_their_criteria() {
    let enter = |book: &mut HostSession| {
        let sheet = first(book);
        for row in 0..8u32 {
            for column in 0..7u32 {
                let text = match (row, column) {
                    (0, _) => format!("Column {column}"),
                    (_, 0) => ["", "Ann", "Ben", "", "Ann", "Cy", "Ben", "3"][row as usize].to_owned(),
                    (_, 5) => (46_037 + row * 30).to_string(),
                    _ => (row * (column + 1)).to_string(),
                };
                act(book, SkinIntent::EnterCell { at: CellKey::new(sheet, 30 + row, 8 + column).unwrap(), text });
            }
        }
    };
    let is = |operator, value: &str| FilterPredicate { operator, value: value.into() };
    let criteria = [
        ("values", 0, FilterCriteria::Values { values: vec!["Ann".into(), "3".into()], blank: true }),
        ("one", 1, FilterCriteria::Custom { and: false, predicates: vec![is(FilterOperator::Greater, "4")] }),
        (
            "or",
            2,
            FilterCriteria::Custom {
                and: false,
                predicates: vec![is(FilterOperator::Less, "7.5"), is(FilterOperator::GreaterEqual, "18")],
            },
        ),
        (
            "and",
            0,
            FilterCriteria::Custom {
                and: true,
                predicates: vec![is(FilterOperator::Equal, "*n*"), is(FilterOperator::NotEqual, "Ben")],
            },
        ),
        ("top", 3, FilterCriteria::Top { top: false, percent: true, value: "40".into() }),
        ("average", 4, FilterCriteria::Average { above: true, val: None }),
        ("dates", 5, FilterCriteria::Dates { groups: vec![vec![2026, 3], vec![2026, 5, 15]], values: Vec::new(), blank: false }),
        ("quarter", 5, FilterCriteria::Calendar { period: "Q2".into(), val: None, max_val: None }),
    ];
    for (name, column, criteria) in criteria {
        let change = |book: &mut HostSession| {
            enter(book);
            let sheet = first(book);
            let area = area(sheet, (30, 8), (37, 14));
            let revision = book.host().revision().get();
            let change = FilterChange::EnableColumn { area, column: 8 + column, criteria: Some(criteria.clone()) };
            command(book, WorkbookCommand::AutoFilter { sheet, revision, change });
        };
        let name = format!("filter-{name}");
        for (file, bytes) in [("features", FEATURES), ("local", LOCAL), ("oracle", ORACLE)] {
            let saved = same(&name, file, bytes, &change);
            // What Excel reads from BrtBeginCustomFilters: 1 for "and", 0 for "or".
            if let FilterCriteria::Custom { and, .. } = criteria {
                let begin = [0xAC, 0x01, 4, u8::from(and), 0, 0, 0, 0xAE, 0x01];
                let part = binary_part(&saved, "xl/worksheets/sheet1.bin");
                assert!(part.windows(begin.len()).any(|bytes| bytes == begin), "{name} in {file}");
            }
        }
    }
}

/// Excel shows a column whose `<col>` has no width as hidden, so none is written without one.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_column_saved_with_a_format_alone_has_its_width() {
    let mut book = open(FEATURES);
    let sheet = first(&book);
    format(&mut book, (1, 3), (1_048_576, 3), FormatPatch { fill: Some("DDEBF7".into()), ..FormatPatch::default() });
    command(&mut book, WorkbookCommand::AxisFormat { sheet, rows: false, first: 5, count: 1, size_bits: None, hidden: Some(true) });
    let saved = String::from_utf8(binary_part(&save(&mut book, SaveFormat::Xml).unwrap(), "xl/worksheets/sheet1.xml")).unwrap();
    let columns: Vec<&str> = saved.split("<col ").skip(1).collect();
    // The first is the file's own.
    assert_eq!(columns.len(), 3, "{saved}");
    assert!(columns[1..].iter().all(|column| column.split('>').next().unwrap().contains("width=\"9.140625\"")), "{columns:?}");
}

/// Excel saves a range over every row as its columns, and shows it so, but fills it by the ends that were entered.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_range_over_every_row_is_saved_as_its_columns() {
    let mut book = open(FEATURES);
    let at = CellKey::new(first(&book), 40, 8).unwrap();
    act(&mut book, SkinIntent::EnterCell { at, text: "=ROWS(A1:A1048576)+COLUMNS($A$1:$XFD$1)+ROWS(A1:A$1048576)".into() });
    let saved = String::from_utf8(binary_part(&save(&mut book, SaveFormat::Xml).unwrap(), "xl/worksheets/sheet1.xml")).unwrap();
    assert!(saved.contains(">ROWS(A:A)+COLUMNS($1:$1)+ROWS(A1:A$1048576)<"), "{saved}");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_binary_save_writes_page_settings_and_the_tabs_color() {
    same_as_xml("page", &|book| {
        let sheet = first(book);
        let set = |element: &str, name: &str, value: &str| (element.to_owned(), name.to_owned(), Some(value.to_owned()));
        let change = PageSetupChange {
            attributes: vec![
                set("pageSetup", "orientation", "landscape"),
                set("pageSetup", "paperSize", "9"),
                set("pageSetup", "scale", "85"),
                set("pageMargins", "left", "0.5"),
                set("printOptions", "gridLines", "1"),
            ],
            headers: vec![("oddHeader".into(), "&LTotals&R&D".into()), ("oddFooter".into(), "&CPage &P".into())],
            ..PageSetupChange::default()
        };
        let revision = book.host().revision().get();
        command(book, WorkbookCommand::PageSetup { sheet, revision, change });
        let change = SheetChange::SetTabColor(Some(StyleColor { rgb: Some("FF7030A0".into()), ..StyleColor::default() }));
        command(book, WorkbookCommand::Sheet { sheet: Some(sheet), change });
    });
}

fn shift(book: &mut HostSession, sheet: SheetId, axis: Axis, change: AxisChange, first: u32, count: u32) {
    act(book, SkinIntent::EditAxis(AxisEdit::new(sheet, axis, change, first, count).unwrap()));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_binary_save_writes_inserted_and_deleted_rows_and_columns() {
    use Axis::{Columns, Rows};
    use AxisChange::{Delete, Insert};
    same_as_xml("rows-inserted", &|book| shift(book, first(book), Rows, Insert, 3, 2));
    same_as_xml("row-first", &|book| shift(book, first(book), Rows, Insert, 1, 1));
    same_as_xml("columns-inserted", &|book| shift(book, first(book), Columns, Insert, 2, 1));
    same_as_xml("moved-and-entered", &|book| {
        let sheet = first(book);
        shift(book, sheet, Rows, Insert, 5, 3);
        act(book, SkinIntent::EnterCell { at: CellKey::new(sheet, 6, 1).unwrap(), text: "=SUM(B1:B4)".into() });
        shift(book, sheet, Columns, Insert, 1, 1);
        format(book, (6, 1), (7, 3), FormatPatch { bold: Some(true), ..FormatPatch::default() });
        shift(book, sheet, Rows, Delete, 40, 1);
    });
}

fn name(book: &mut HostSession, id: Option<&str>, scope: NameScope, to: &str, formula: Option<&str>) {
    let held = id.map(|id| {
        let names = book.host().model().definitions().name_table();
        let held = names.lookup(scope, id).expect("the name");
        (held.id(), held.binding_version())
    });
    command(book, WorkbookCommand::Name(NameEdit {
        id: held.map(|held| held.0),
        version: held.map(|held| held.1),
        scope,
        name: to.into(),
        formula: formula.map(str::to_owned),
    }));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_binary_save_writes_names() {
    same_as_xml("names", &|book| {
        let sheet = first(book);
        let tab = book.host().sheets()[0].name().text().to_string_lossy();
        name(book, None, NameScope::Workbook, "Kept_Zone", Some(&format!("='{tab}'!$B$2:$C$5")));
        name(book, None, NameScope::Sheet(sheet), "Kept_Apart", Some(&format!("='{tab}'!$A$1")));
        name(book, None, NameScope::Workbook, "Kept_Rate", Some("=0.15"));
        name(book, None, NameScope::Workbook, "Kept_Both", Some(&format!("='{tab}'!$A$1:$A$2,'{tab}'!$C$1:$C$2")));
        name(book, None, NameScope::Workbook, "Kept_Length", Some(&format!("=OFFSET('{tab}'!$A$1,0,0,COUNTA('{tab}'!$A:$A),1)")));
        name(book, None, NameScope::Workbook, "Kept_Choice", Some(&format!("=IF('{tab}'!$A$1:$A$3>1,'{tab}'!$A$1:$A$3,0)")));
        for (row, text) in [(40, "=SUM(Kept_Zone)"), (41, "=Kept_Rate*2"), (42, "=Kept_Apart"), (43, "=SUM(Kept_Both)"), (44, "=ROWS(Kept_Length)"), (45, "=SUM(Kept_Choice)")] {
            act(book, SkinIntent::EnterCell { at: CellKey::new(sheet, row, 1).unwrap(), text: text.into() });
        }
    });
    for (file, bytes) in [("local", LOCAL), ("oracle", ORACLE)] {
        let own = |book: &HostSession| format!("='{}'!", book.host().sheets()[0].name().text().to_string_lossy());
        let named = same("names-before", file, bytes, &|book| {
            let (sheet, own) = (first(book), own(book));
            name(book, None, NameScope::Workbook, "Kept_Zone", Some(&format!("{own}$B$2:$C$5")));
            name(book, None, NameScope::Workbook, "Kept_Other", Some(&format!("{own}$B$2")));
            name(book, None, NameScope::Workbook, "Kept_Last", Some("=\"text\""));
            for (row, text) in [(40, "=SUM(Kept_Zone)"), (41, "=Kept_Other"), (42, "=Kept_Last")] {
                act(book, SkinIntent::EnterCell { at: CellKey::new(sheet, row, 1).unwrap(), text: text.into() });
            }
        });
        let changed = same("names-changed", file, &named, &|book| {
            let (sheet, own) = (first(book), own(book));
            name(book, Some("Kept_Zone"), NameScope::Workbook, "Kept_Zone", Some(&format!("{own}$B$2:$C$6")));
            name(book, Some("Kept_Other"), NameScope::Workbook, "Kept_Other", None);
            let held = book.host().model().definitions().name_table().lookup(NameScope::Workbook, "Kept_Last").unwrap();
            let formula = format!("={}", held.definition().formula);
            name(book, Some("Kept_Last"), NameScope::Workbook, "A_first", Some(&formula));
            shift(book, sheet, Axis::Rows, AxisChange::Insert, 3, 1);
        });
        // The name that formulas still use is defined again.
        same("names-again", file, &changed, &|book| {
            let own = own(book);
            name(book, None, NameScope::Workbook, "Kept_Other", Some(&format!("{own}$C$2")));
        });
    }
}

/// Two names with one spelling: a formula means its own sheet's before the workbook's, whichever was defined first and
/// whatever stood in the cell (saved-rate of the reviewer's findings). The sheets' own names are ranges of three cells here and
/// the others single values, so a formula saved for the wrong one gives another total or takes one cell of the range.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_saved_formula_means_its_own_sheets_name_before_another_of_the_same_spelling() {
    let settle = |book: &mut HostSession| while book.has_pending_calculation() {
        book.advance_calculation();
    };
    // Where the other names of this spelling are: of the workbook, or of the first sheet. The formula is on the second.
    for (other_of_workbook, other_first) in [(true, true), (true, false), (false, true), (false, false)] {
        for old in [None, Some("=3+4"), Some("=SUM(D4:D6+2)")] {
            for format in [SaveFormat::Xml, SaveFormat::Xlsb] {
                let case = format!("workbook {other_of_workbook}, first {other_first}, over {old:?}, {format:?}");
                let mut book = open(FEATURES);
                let [one, two] = [0, 1].map(|tab| book.host().sheets()[tab].id());
                let tab = book.host().sheets()[1].name().text().to_string_lossy();
                let own = |book: &mut HostSession| name(book, None, NameScope::Sheet(two), "Price", Some(&format!("='{tab}'!$D$4:$D$6")));
                if !other_first {
                    own(&mut book);
                }
                name(&mut book, None, if other_of_workbook { NameScope::Workbook } else { NameScope::Sheet(one) }, "Price", Some("=0.05"));
                if other_first {
                    own(&mut book);
                }
                let enter = |book: &mut HostSession, row, column, text: &str| {
                    let sheet = book.host().sheets()[1].id();
                    act(book, SkinIntent::EnterCell { at: CellKey::new(sheet, row, column).unwrap(), text: text.into() });
                    settle(book);
                };
                for (row, text) in [(4, "7"), (5, "19"), (6, "29")] {
                    enter(&mut book, row, 4, text);
                }
                if let Some(old) = old {
                    enter(&mut book, 5, 8, old);
                }
                // The cell is edited in a workbook that was saved with what stood there before.
                let mut book = open(&save(&mut book, format).unwrap());
                enter(&mut book, 5, 8, "=SUM(Price+1)");
                // A name written with its sheet can't be saved in an .xlsb file yet (dc-snz.14). There H5 is the only edit:
                // a second array formula has the whole workbook written anew.
                let rows = if format == SaveFormat::Xml { vec![5, 6] } else { vec![5] };
                if format == SaveFormat::Xml {
                    enter(&mut book, 6, 8, "=SUM('Other Sheet'!Price+1)");
                }
                let read = |book: &HostSession| rows.iter().map(|&row| {
                    let at = CellKey::new(book.host().sheets()[1].id(), row, 8).unwrap();
                    let page = calc_host::project(book.host(), &calc_host::ProjectionRequest { cells: vec![at] }).unwrap();
                    (book.host().shown_formula(at).unwrap(), page.cells()[0].value().shown().and_then(|value| value.as_number()))
                }).collect::<Vec<_>>();
                let live = read(&book);
                assert!(live.iter().all(|(_, value)| *value == Some(58.0)), "{case}: {live:?}");
                let mut saved = open(&save(&mut book, format).unwrap());
                act(&mut saved, SkinIntent::Rebuild);
                settle(&mut saved);
                assert_eq!(read(&saved), live, "{case}");
            }
        }
    }
}

/// An array formula copied over another one stays one in the file, also while the name it reads is a single value: with the
/// name a range again it reads all of it (saved-rate of the reviewer's findings).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_array_formula_copied_over_another_is_saved_as_one() {
    let settle = |book: &mut HostSession| while book.has_pending_calculation() {
        book.advance_calculation();
    };
    for format in [SaveFormat::Xml, SaveFormat::Xlsb] {
        let mut book = open(FEATURES);
        let sheet = book.host().sheets()[1].id();
        let range = format!("='{}'!$D$4:$D$6", book.host().sheets()[1].name().text().to_string_lossy());
        let at = |row, column| CellKey::new(sheet, row, column).unwrap();
        name(&mut book, None, NameScope::Workbook, "Stock", Some(&range));
        for (row, column, text) in [(4, 4, "7"), (5, 4, "19"), (6, 4, "29"), (5, 7, "=SUM(Stock+1)"), (5, 8, "=SUM(D4:D6+2)")] {
            act(&mut book, SkinIntent::EnterCell { at: at(row, column), text: text.into() });
            settle(&mut book);
        }
        name(&mut book, Some("Stock"), NameScope::Workbook, "Stock", Some("=19"));
        let mut book = open(&save(&mut book, format).unwrap());
        let sheet = book.host().sheets()[1].id();
        let at = |row, column| CellKey::new(sheet, row, column).unwrap();
        let snapshot = calc_host::CopySnapshot::capture(book.host(), GridArea::cell(at(5, 7))).unwrap();
        let source = calc_host::PasteSource::Snapshot { snapshot: &snapshot, cut: false };
        let plan = calc_host::prepare_paste(book.host(), source, GridArea::cell(at(5, 8)), calc_host::PasteMode::All).unwrap();
        command(&mut book, WorkbookCommand::Paste(plan));
        settle(&mut book);
        let widen = |book: &mut HostSession| {
            name(book, Some("Stock"), NameScope::Workbook, "Stock", Some(&range));
            act(book, SkinIntent::Rebuild);
            settle(book);
            let page = calc_host::project(book.host(), &calc_host::ProjectionRequest { cells: vec![at(5, 8)] }).unwrap();
            (book.host().shown_formula(at(5, 8)).unwrap(), page.cells()[0].value().shown().and_then(|value| value.as_number()))
        };
        let mut saved = open(&save(&mut book, format).unwrap());
        let live = widen(&mut book);
        assert_eq!(live, ("=SUM(Stock+1)".into(), Some(58.0)), "{format:?}");
        assert_eq!(widen(&mut saved), live, "{format:?}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_binary_save_writes_added_renamed_moved_and_removed_sheets() {
    let sheet = |book: &mut HostSession, sheet: Option<SheetId>, change: SheetChange| {
        command(book, WorkbookCommand::Sheet { sheet, change });
    };
    same_as_xml("sheet-added", &|book| {
        let own = first(book);
        sheet(book, None, SheetChange::Add { name: "Extra data".into() });
        let extra = book.host().sheets().last().unwrap().id();
        for (row, text) in [(1, "Total"), (2, "12"), (3, "=A2*2")] {
            act(book, SkinIntent::EnterCell { at: CellKey::new(extra, row, 1).unwrap(), text: text.into() });
        }
        act(book, SkinIntent::EnterCell { at: CellKey::new(own, 50, 1).unwrap(), text: "=SUM('Extra data'!A1:A3)".into() });
    });
    same_as_xml("sheet-renamed", &|book| {
        let own = first(book);
        sheet(book, Some(own), SheetChange::Rename { name: "Jan & Feb".into() });
    });
    same_as_xml("sheet-moved", &|book| {
        let own = first(book);
        sheet(book, None, SheetChange::Add { name: "Extra".into() });
        sheet(book, Some(own), SheetChange::Move { position: 2 });
    });
    let remove = |book: &mut HostSession| {
        let own = first(book);
        let tab = book.host().sheets()[0].name().text().to_string_lossy();
        sheet(book, None, SheetChange::Add { name: "Kept".into() });
        let kept = book.host().sheets().last().unwrap().id();
        act(book, SkinIntent::EnterCell { at: CellKey::new(kept, 1, 1).unwrap(), text: format!("='{tab}'!A1") });
        sheet(book, Some(own), SheetChange::Remove);
    };
    same_as_xml("sheet-removed", &remove);
    // Excel opens no .xlsx with an address after the error.
    let mut book = open(ORACLE);
    remove(&mut book);
    let saved = save(&mut book, SaveFormat::Xml).unwrap();
    let kept = String::from_utf8(binary_part(&saved, "xl/worksheets/dnaSheet1.xml")).unwrap();
    assert!(kept.contains("<f>#REF!</f>"), "{kept}");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_binary_save_writes_new_changed_and_removed_tables() {
    let sales = |book: &HostSession| {
        let tables = book.host().model().definitions().tables();
        tables.iter().find(|table| table.name == "Kept_sales" || table.name == "Kept_orders").expect("the table").part.clone()
    };
    let table = |book: &mut HostSession, change: TableChange| {
        let revision = book.host().revision().get();
        command(book, WorkbookCommand::Table { revision, change });
    };
    for (file, bytes) in [("features", FEATURES), ("local", LOCAL), ("oracle", ORACLE)] {
        let made = same("table", file, bytes, &|book| {
            let sheet = first(book);
            for (row, texts) in [["Item", "Price", "Count"], ["Tea", "2.5", "4"], ["Milk", "1.25", "2"], ["Rice", "3", "1"]].iter().enumerate() {
                for (column, text) in texts.iter().enumerate() {
                    let at = CellKey::new(sheet, 260 + row as u32, 1 + column as u32).unwrap();
                    act(book, SkinIntent::EnterCell { at, text: (*text).into() });
                }
            }
            table(book, TableChange::Create { area: area(sheet, (260, 1), (263, 3)), name: "Kept_sales".into() });
            act(book, SkinIntent::EnterCell { at: CellKey::new(sheet, 270, 1).unwrap(), text: "=SUM(Kept_sales[Price])".into() });
        });
        let changed = same("table-changed", file, &made, &|book| {
            let sheet = first(book);
            let part = sales(book);
            table(book, TableChange::Options {
                part: part.clone(),
                headers: true,
                totals: true,
                style: "TableStyleMedium9".into(),
                row_stripes: false,
                column_stripes: true,
                first_column: true,
                last_column: false,
            });
            table(book, TableChange::Total { part: part.clone(), column: 2, function: "average".into() });
            table(book, TableChange::RenameColumn { part: part.clone(), column: 1, name: "Unit price".into() });
            table(book, TableChange::Rename { part, name: "Kept_orders".into() });
            shift(book, sheet, Axis::Rows, AxisChange::Insert, 258, 2);
        });
        same("table-removed", file, &changed, &|book| {
            let part = sales(book);
            table(book, TableChange::Convert { part });
        });
        same("table-on-removed-sheet", file, &changed, &|book| {
            let own = first(book);
            command(book, WorkbookCommand::Sheet { sheet: None, change: SheetChange::Add { name: "Kept".into() } });
            command(book, WorkbookCommand::Sheet { sheet: Some(own), change: SheetChange::Remove });
        });
    }
}

/// Formulas of the kinds that real workbooks hold; `Macro_one` is a function the workbook doesn't know yet.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_binary_save_writes_entered_formulas_of_many_kinds() {
    const FORMULAS: [&str; 28] = [
        "=IF( A1>0, YEAR(A2), -1 )",
        "=IFERROR(VLOOKUP(A1,$A$1:$D$9,2,FALSE),\"\")",
        "=INDEX(A1:C5, , 2)+MATCH(A1,A1:A5,0)",
        "=IF(OR(A1=1, ISBLANK(A2)),\n (A1 + 2)*3,\n LEN(B1) )",
        "=SUMPRODUCT(A1:A3*(B1:B3=C1))",
        "=SUMIFS(C:C,A:A,\">\"&A1,B:B,B1)/ROUND(MAX(A1:A5),2)",
        "=RIGHT(B1,2)&CONCATENATE(A1,B2)&CHAR(A3)",
        "=RANK(A1,$A$1:$A$5)+SMALL(A1:A5,A2)",
        "=SUMPRODUCT(A1*B1:B3)",
        "=LEN(A1:A3)",
        "=IF(A1=1,A2, )",
        "=SLOPE(A1:A5,B1:B5)",
        "=Macro_one(A1,B1:B3,2)&\" kg\"",
        "=1+ Macro_one( )",
        "=Macro.Two()",
        "=VLOOKUP(A1,{1,\"one\";2,\"two\"},2,FALSE)",
        "=SUM({1,2;3,4})+COUNTIF(A1:A5,{1})",
        "=SUM((A1:A2,B1:B2))",
        "=SUM(A1:INDEX(A1:A5,3))",
        "=LET(x,A1,y,2,x*y+x)",
        "=LAMBDA(x,x+1)(A1)",
        "=REDUCE(0,A1:A5,LAMBDA(total,each,total+N(each)))",
        "=SUM(MAP(A1:A5,LAMBDA(each,N(each)*2)))",
        "=NETWORKDAYS.INTL(45000,45100,11)",
        "=ISO.CEILING(4.3,2)",
        "=SUM(UNIQUE(A1:A5))",
        "=MMULT({1,2},{3;4})",
        "=ROWS(A1:A1048576)+COLUMNS($A$1:$XFD$1)",
    ];
    let enter = |book: &mut HostSession| {
        let sheet = first(book);
        for (row, text) in FORMULAS.iter().enumerate() {
            act(book, SkinIntent::EnterCell { at: CellKey::new(sheet, 40 + row as u32, 8).unwrap(), text: (*text).into() });
        }
    };
    for (file, bytes, flags) in [("features", FEATURES, 1), ("local", LOCAL, 0x0F), ("oracle", ORACLE, 1)] {
        let written = same("formulas", file, bytes, &enter);
        if file != "local" {
            // The rich error of the formula that can't spill: Excel reads its number after four bytes of its own.
            let metadata = binary_part(&written, "xl/metadata.bin");
            assert!(metadata.windows(11).any(|record| record == [0x8B, 0x27, 8, 0, 0, 0, 0, 0, 0, 0, 0]), "{file}");
        }
        let saved = binary_part(&written, "xl/workbook.bin");
        // A function that nobody defines is listed as a macro only beside a VBA project: Excel opens no other file.
        let name: Vec<u8> = "Macro_one".encode_utf16().flat_map(u16::to_le_bytes).collect();
        let at = saved.windows(name.len()).rposition(|bytes| bytes == name).expect("the function's name");
        assert_eq!(saved[at - 13], flags, "{file}");
    }
}

/// Several sheets at once, for which the workbook gets a new entry in its list of sheets, and a spilled range (`A1#`).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_binary_save_writes_formulas_of_several_sheets_and_spills() {
    same("sheets-and-spills", "features", FEATURES, &|book| {
        let sheet = first(book);
        let formulas = ["=SUM(Data:'Other Sheet'!A1)", "=SUM(Data:'Other Sheet'!A1:B2)", "=SUM(E1#)", "=E1#*2"];
        for (row, text) in formulas.iter().enumerate() {
            act(book, SkinIntent::EnterCell { at: CellKey::new(sheet, 40 + row as u32, 8).unwrap(), text: (*text).into() });
        }
    });
}

/// The first dynamic array of a workbook brings the metadata it needs, also where the workbook has some of another kind.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_binary_save_writes_dynamic_arrays() {
    let enter = |book: &mut HostSession| {
        let sheet = first(book);
        let formulas = [
            "=A1:A3*2", "=ROUND(A1:A5,1)", "=B1:B3&\"x\"", "=SUM(IF(A1:A5>1,A1:A5))+0*A1:A2", "=TRANSPOSE(A1:A3)",
            "=IF(ISNUMBER(A1:A5),ABS(A1:A5),0)", "=IFERROR(1/A1:A5,-1)", "=INDEX(A1:C5,2,0)*2",
        ];
        for (row, text) in formulas.iter().enumerate() {
            act(book, SkinIntent::EnterCell { at: CellKey::new(sheet, 60 + 10 * row as u32, 8).unwrap(), text: (*text).into() });
        }
    };
    for (file, bytes) in [("features", FEATURES), ("local", LOCAL), ("oracle", ORACLE)] {
        let filled = same("dynamic-arrays", file, bytes, &enter);
        // The second workbook calculates by hand.
        assert_eq!(filled_cells(&filled), if file == "local" { 0 } else { 21 }, "{file}");
        // One fills fewer cells, one is a plain formula now, one starts a row lower.
        let changed = same("dynamic-arrays-changed", file, &filled, &|book| {
            let sheet = first(book);
            for (row, text) in [(60, "=A1:A2*3"), (70, "=1+1"), (80, "")] {
                act(book, SkinIntent::EnterCell { at: CellKey::new(sheet, row, 8).unwrap(), text: text.into() });
            }
            act(book, SkinIntent::EnterCell { at: CellKey::new(sheet, 81, 8).unwrap(), text: "=B1:B3&\"y\"".into() });
            act(book, SkinIntent::EnterCell { at: CellKey::new(sheet, 62, 8).unwrap(), text: "5".into() });
            shift(book, sheet, Axis::Rows, AxisChange::Insert, 75, 1);
        });
        filled_cells(&changed);
    }
}

/// How many cells below row 50 of the first sheet array formulas fill beside their first cells. Each has to be a formula
/// that names the first cell, and no other cell may name one (MS-XLSB 2.4.6).
fn filled_cells(package: &[u8]) -> usize {
    let part = binary_part(package, "xl/worksheets/sheet1.bin");
    let number = |at: usize| u32::from_le_bytes(part[at..at + 4].try_into().unwrap());
    let (mut at, mut row, mut cells, mut areas) = (0, 0, Vec::new(), Vec::new());
    while at < part.len() {
        let mut variable = |bytes: usize| {
            let mut value = 0;
            for place in 0..bytes {
                let byte = usize::from(part[at]);
                at += 1;
                value |= (byte & 0x7F) << (7 * place);
                if byte < 0x80 {
                    break;
                }
            }
            value
        };
        let (kind, size) = (variable(2), variable(4));
        match kind {
            0 => row = number(at),
            1..=11 => {
                let value = match kind {
                    8 => 4 + 2 * number(at + 8) as usize,
                    9 => 8,
                    _ => 1,
                };
                let tokens = at + 8 + value + 2 + 4;
                let first = (kind >= 8 && number(tokens - 4) == 5 && part[tokens] == 1).then(|| (number(tokens + 1), number(tokens + 9)));
                cells.push(((row, number(at)), first));
            }
            426 => areas.push([number(at), number(at + 4), number(at + 8), number(at + 12)]),
            _ => {}
        }
        at += size;
    }
    let mut filled = 0;
    for (cell, named) in cells.into_iter().filter(|((row, _), _)| *row >= 50) {
        let area = areas.iter().find(|area| (area[0]..=area[1]).contains(&cell.0) && (area[2]..=area[3]).contains(&cell.1));
        let first = area.map(|area| (area[0], area[2]));
        assert_eq!(named, first, "{cell:?}");
        filled += usize::from(first.is_some_and(|first| first != cell));
    }
    filled
}

/// A part of an .xlsb file as it is.
fn binary_part(package: &[u8], name: &str) -> Vec<u8> {
    let archive = super::round_trip::existing_wire_support::parse_zip(package);
    let entry = archive.entries.iter().find(|entry| entry.name == name).expect("the part");
    match entry.method {
        0 => entry.payload(&package).to_vec(),
        _ => miniz_oxide::inflate::decompress_to_vec(entry.payload(&package)).unwrap(),
    }
}

/// A binary save keeps a PivotTable the conversion doesn't read, and an .xlsx save, which would lose it, says so.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_binary_save_keeps_parts_that_are_not_read() {
    const OFFICE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    // The first sheet's index and the calculation chain, which a save may leave out, as a PivotTable and its cache.
    const RELATIONSHIPS: &str = "xl/worksheets/_rels/sheet1.bin.rels";
    let bytes = package_with_part_from(FEATURES, "[Content_Types].xml", |text| {
        text.replace("application/vnd.ms-excel.binIndexWs", "application/vnd.ms-excel.pivotTable")
            .replace("application/vnd.ms-excel.calcChain", "application/vnd.ms-excel.pivotCacheDefinition")
    });
    let bytes = package_with_part_from(&bytes, RELATIONSHIPS, |text| {
        text.replace("http://schemas.microsoft.com/office/2006/relationships/xlBinaryIndex", &format!("{OFFICE}/pivotTable"))
    });
    let bytes = package_with_part_from(&bytes, "xl/_rels/workbook.bin.rels", |text| {
        text.replace(&format!("{OFFICE}/calcChain"), &format!("{OFFICE}/pivotCacheDefinition"))
    });
    let mut book = open(&bytes);
    let sheet = first(&book);
    act(&mut book, SkinIntent::EnterCell { at: CellKey::new(sheet, 30, 2).unwrap(), text: "12.5".into() });
    let refused = [
        SkinIntent::EditAxis(AxisEdit::new(sheet, Axis::Rows, AxisChange::Insert, 5, 2).unwrap()),
        SkinIntent::Command(WorkbookCommand::Sheet { sheet: Some(sheet), change: SheetChange::Rename { name: "Other".into() } }),
    ];
    for intent in refused {
        let receipt = book.dispatch(intent);
        assert!(!receipt.accepted() && format!("{:?}", receipt.error).contains("a PivotTable"), "{:?}", receipt.error);
    }
    let refusal = save(&mut book, SaveFormat::Xml).unwrap_err();
    assert_eq!(refusal, "the save was refused: The workbook has a PivotTable that is only kept in an .xlsb file. Save as .xlsb.");
    let saved = save(&mut book, SaveFormat::Xlsb).unwrap();
    for part in ["xl/worksheets/binaryIndex1.bin", "xl/calcChain.bin"] {
        assert_eq!(binary_part(&saved, part), binary_part(&bytes, part), "{part}");
    }
    let relationships = String::from_utf8(binary_part(&saved, RELATIONSHIPS)).unwrap();
    assert!(relationships.contains(&format!("{OFFICE}/pivotTable\"")), "{relationships}");
    assert!(told(&open(&saved)).iter().any(|line| line.contains("12.5")));
}

/// Tries changes on the .xlsb files in the folder `XLSB_FILES` and prints what a binary save refuses or writes otherwise
/// than the .xlsx save: `XLSB_SHARD=1/4` takes every fourth file.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn changes_in_other_files() {
    let Ok(folder) = std::env::var("XLSB_FILES") else { return };
    let shard = std::env::var("XLSB_SHARD").unwrap_or_else(|_| "0/1".into());
    let (own, of) = shard.split_once('/').map(|(own, of)| (own.parse().unwrap(), of.parse().unwrap())).unwrap();
    let mut paths: Vec<_> = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()).collect();
    paths.sort_by_key(|path| (std::fs::metadata(path).unwrap().len(), path.clone()));
    let try_act = |book: &mut HostSession, intent: SkinIntent| -> Result<(), String> {
        let receipt = book.dispatch(intent);
        if receipt.accepted() { Ok(()) } else { Err(format!("not accepted: {:?}", receipt.error)) }
    };
    type Change<'a> = &'a dyn Fn(&mut HostSession, SheetId) -> Result<(), String>;
    let changes: [(&str, Change<'_>); 8] = [
        ("entry", &|book, sheet| {
            try_act(book, SkinIntent::EnterCell { at: CellKey::new(sheet, 3, 2).unwrap(), text: "12.5".into() })?;
            let look = FormatPatch { bold: Some(true), number_format: Some("0.000".into()), ..FormatPatch::default() };
            try_act(book, SkinIntent::Command(WorkbookCommand::FormatCells { areas: vec![area(sheet, (2, 1), (6, 3))], patch: look }))
        }),
        ("insert-rows", &|book, sheet| {
            try_act(book, SkinIntent::EditAxis(AxisEdit::new(sheet, Axis::Rows, AxisChange::Insert, 5, 2).unwrap()))
        }),
        ("delete-rows", &|book, sheet| {
            try_act(book, SkinIntent::EditAxis(AxisEdit::new(sheet, Axis::Rows, AxisChange::Delete, 4, 3).unwrap()))
        }),
        ("insert-columns", &|book, sheet| {
            try_act(book, SkinIntent::EditAxis(AxisEdit::new(sheet, Axis::Columns, AxisChange::Insert, 3, 1).unwrap()))
        }),
        ("rename-sheet", &|book, sheet| {
            let change = SheetChange::Rename { name: "Renamed one".into() };
            try_act(book, SkinIntent::Command(WorkbookCommand::Sheet { sheet: Some(sheet), change }))
        }),
        ("add-sheet", &|book, _| {
            let change = SheetChange::Add { name: "Added one".into() };
            try_act(book, SkinIntent::Command(WorkbookCommand::Sheet { sheet: None, change }))?;
            let added = book.host().sheets().last().unwrap().id();
            try_act(book, SkinIntent::EnterCell { at: CellKey::new(added, 1, 1).unwrap(), text: "=1+1".into() })
        }),
        ("remove-sheet", &|book, sheet| {
            try_act(book, SkinIntent::Command(WorkbookCommand::Sheet { sheet: Some(sheet), change: SheetChange::Remove }))
        }),
        ("name", &|book, sheet| {
            let tab = book.host().sheets().iter().find(|held| held.id() == sheet).unwrap().name().text().to_string_lossy().replace('\'', "''");
            try_act(book, SkinIntent::Command(WorkbookCommand::Name(NameEdit {
                id: None,
                version: None,
                scope: NameScope::Workbook,
                name: "Added_name".into(),
                formula: Some(format!("='{tab}'!$A$1:$B$3")),
            })))
        }),
    ];
    // `XLSB_EACH=n` tries n of the changes on each file, other ones on the next file.
    let each = std::env::var("XLSB_EACH").map_or(changes.len(), |each| each.parse().unwrap());
    for (at, path) in paths.iter().enumerate().skip(own).step_by(of) {
        let bytes = std::fs::read(path).unwrap();
        let file: String = path.file_name().unwrap().to_string_lossy().chars().take(8).collect();
        for (name, change) in changes.iter().cycle().skip(at / of * each % changes.len()).take(each) {
            let times = std::cell::RefCell::new(vec![std::time::Instant::now()]);
            let step = || times.borrow_mut().push(std::time::Instant::now());
            let tried = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<(), String> {
                let source = Arc::new(MemorySource::new(bytes.clone()));
                // Without calculating: some of these workbooks calculate for minutes.
                let options = HostOptions {
                    calc_mode: Some(calc_doc::CalcMode::Manual),
                    calculate_before_save: Some(false),
                    ..HostOptions::default()
                };
                let mut book = HostSession::open(source, &OpenPolicy::default(), options)
                    .map_err(|error| format!("not opened: {error:?}"))?;
                step();
                let sheet = book.host().sheets()[0].id();
                change(&mut book, sheet)?;
                step();
                let xml = save(&mut book, SaveFormat::Xml);
                step();
                let binary = save(&mut book, SaveFormat::Xlsb)?;
                step();
                let xml = match xml {
                    Ok(xml) => xml,
                    Err(why) if why.contains("only kept in an .xlsb file") => {
                        open(&binary);
                        return Ok(());
                    }
                    Err(why) => return Err(format!("no .xlsx: {why}")),
                };
                let (wanted, written) = (told(&open(&xml)), told(&open(&binary)));
                match wanted.iter().zip(&written).find(|(wanted, written)| wanted != written) {
                    Some((wanted, written)) => {
                        let at = wanted.bytes().zip(written.bytes()).position(|(one, other)| one != other).unwrap_or(0);
                        let part = |text: &str| String::from_utf8_lossy(&text.as_bytes()[at.saturating_sub(120).min(text.len())..(at + 120).min(text.len())]).into_owned();
                        Err(format!("OTHER {} FOR {}", part(written), part(wanted)))
                    }
                    None if wanted.len() != written.len() => Err("OTHER length".to_owned()),
                    None => Ok(()),
                }
            }));
            let told = match tried {
                Ok(Ok(())) => "ok".to_owned(),
                Ok(Err(why)) => why,
                Err(_) => "PANIC".to_owned(),
            };
            // Opening, the change, the save as .xlsx and the one as .xlsb, in ms.
            let times: Vec<_> = times.borrow().windows(2).map(|pair| (pair[1] - pair[0]).as_millis()).collect();
            println!("{file}\t{name}\t{}\t{times:?}", told.replace(['\n', '\t'], " "));
        }
    }
}
