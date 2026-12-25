//! What an .xlsb save writes back into the binary parts: after each change the .xlsb file opens to the same workbook as
//! the .xlsx file of the same change, and an unchanged part keeps its bytes.
#![allow(non_snake_case)]

use calc_host::value::{CellKey, GridArea, SheetId};
use calc_host::{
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
    formula.replace("_xludf._xludf.", "_xludf.")
}

/// What a workbook holds, one line each.
fn told(book: &HostSession) -> Vec<String> {
    let host = book.host();
    let (model, definitions) = (host.model(), host.model().definitions());
    let mut out = vec![
        format!("sheets {:?}", model.sheets()),
        format!("names {:?}", definitions.names()),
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
        let mut book = open(bytes);
        change(&mut book);
        let xml = open(&save(&mut book, SaveFormat::Xml).unwrap());
        let binary = save(&mut book, SaveFormat::Xlsb).unwrap_or_else(|why| panic!("{name} in {file}: {why}"));
        if let Ok(folder) = std::env::var("BINARY_SAVES") {
            std::fs::write(format!("{folder}/{file}-{name}.xlsb"), &binary).unwrap();
        }
        let (wanted, written) = (told(&xml), told(&open(&binary)));
        for (wanted, written) in wanted.iter().zip(&written) {
            assert_eq!(written, wanted, "{name} in {file}");
        }
        assert_eq!(written.len(), wanted.len(), "{name} in {file}");
    }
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
        same_as_xml(&format!("filter-{name}"), &|book| {
            enter(book);
            let sheet = first(book);
            let area = area(sheet, (30, 8), (37, 14));
            let revision = book.host().revision().get();
            let change = FilterChange::EnableColumn { area, column: 8 + column, criteria: Some(criteria.clone()) };
            command(book, WorkbookCommand::AutoFilter { sheet, revision, change });
        });
    }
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
