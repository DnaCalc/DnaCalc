//! dc-e0v7r.1: a worksheet copied within its book is one planned batch. The copy holds what its source
//! holds, also after a save and reopen, one Undo removes it, and a sheet it cannot hold whole is refused.
#![allow(non_snake_case)]

use calc_host::value::{CellKey, GridArea, SheetId};
use calc_host::{
    CalcMode, CellEdit, HostOptions, HostSession, MemorySource, OpenPolicy, ProjectionRequest,
    SavePolicy, SheetChange, SheetCopyRefusal, SkinIntent, WorkbookCommand, project,
};
use std::sync::Arc;

const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><fonts count="2"><font><sz val="11"/><name val="Calibri"/></font><font><b/><sz val="11"/><name val="Calibri"/></font></fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="4"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="0" fontId="1" fillId="0" borderId="0" xfId="0" applyFont="1"/><xf numFmtId="2" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/><xf numFmtId="9" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/></cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles><dxfs count="1"><dxf><font><color rgb="FFFF0000"/></font></dxf></dxfs></styleSheet>"#;

/// What Excel writes for a worksheet with most of the ordinary records on it.
const SHEET: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetPr><tabColor theme="4" tint="0.39997558519241921"/></sheetPr><sheetViews><sheetView showGridLines="0" zoomScale="80" workbookViewId="0"><pane ySplit="1" topLeftCell="A2" activePane="bottomLeft" state="frozen"/></sheetView></sheetViews><sheetFormatPr defaultColWidth="12.7109375" defaultRowHeight="15"/><cols><col min="2" max="2" width="20.7109375" style="1" customWidth="1"/><col min="7" max="7" width="0" hidden="1" customWidth="1"/></cols><sheetData><row r="1"><c r="A1"><v>5</v></c><c r="B1" s="1"><f>A1*2</f><v>10</v></c><c r="C1" s="2"><v>1.5</v></c><c r="D1" t="inlineStr"><is><r><t>rich </t></r><r><rPr><b/></rPr><t>text</t></r></is></c></row><row r="2" ht="30" customHeight="1"><c r="A2"><f>SUM($A$1:B1)</f><v>15</v></c><c r="C2" s="3"/></row><row r="4" s="2" customFormat="1"><c r="A4" s="2"><f t="array" ref="A4:A5">TRANSPOSE(A1:B1)</f><v>5</v></c></row><row r="5"><c r="A5"><v>10</v></c></row><row r="6"><c r="A6"><f>Sheet2!A1+Twice</f><v>7</v></c></row></sheetData><sheetProtection sheet="1" formatCells="0"/><autoFilter ref="A1:C2"/><mergeCells count="1"><mergeCell ref="E5:F6"/></mergeCells><conditionalFormatting sqref="A1:A2"><cfRule type="cellIs" dxfId="0" priority="1" operator="greaterThan"><formula>B1</formula></cfRule></conditionalFormatting><dataValidations count="1"><dataValidation type="whole" operator="lessThan" showErrorMessage="1" sqref="C1:C2"><formula1>$A$1</formula1></dataValidation></dataValidations><pageMargins left="1" right="1" top="1" bottom="1" header="0.3" footer="0.3"/><pageSetup orientation="landscape"/></worksheet>"#;

fn package(sheet: &str) -> Vec<u8> {
    let blank = calc_doc::blank_package_for_sheets(&["Sheet1", "Sheet2"]).unwrap();
    let replace = |bytes: &[u8], part: &str, with: &dyn Fn(&str) -> String| {
        crate::round_trip::package_with_part_from(bytes, part, with)
    };
    let bytes = replace(&blank, "xl/worksheets/sheet1.xml", &|_| sheet.to_owned());
    let bytes = replace(&bytes, "xl/styles.xml", &|_| STYLES.to_owned());
    replace(&bytes, "xl/workbook.xml", &|xml| {
        xml.replace(
            "</sheets>",
            r#"</sheets><definedNames><definedName name="Block" localSheetId="0">Sheet1!$A$1:$B$2</definedName><definedName name="Rate" localSheetId="0">Sheet1!$C$1</definedName><definedName name="Twice">Sheet2!$A$1*2</definedName></definedNames>"#,
        )
    })
}

fn open(bytes: Vec<u8>) -> HostSession {
    HostSession::open(
        Arc::new(MemorySource::new(bytes)),
        &OpenPolicy::default(),
        HostOptions { calc_mode: Some(CalcMode::Automatic), ..Default::default() },
    )
    .unwrap()
}

fn sheet(book: &HostSession, name: &str) -> SheetId {
    let sheets = book.host().sheets();
    sheets.iter().find(|s| s.name().text().to_string_lossy() == name).unwrap_or_else(|| panic!("no {name}")).id()
}

fn tabs(book: &HostSession) -> String {
    let sheets = book.host().sheets();
    sheets.iter().map(|s| s.name().text().to_string_lossy()).collect::<Vec<_>>().join("|")
}

fn at(sheet: SheetId, row: u32, column: u32) -> CellKey {
    CellKey::new(sheet, row, column).unwrap()
}

/// Everything the host shows of a sheet, without the sheet's own identity or name.
fn shown(book: &HostSession, name: &str) -> Vec<String> {
    let id = sheet(book, name);
    let host = book.host();
    let defs = host.model().definitions();
    let mut out = Vec::new();
    for row in 1..=8 {
        for column in 1..=9 {
            let at = at(id, row, column);
            let page = project(host, &ProjectionRequest { cells: vec![at] }).unwrap();
            let cell = &page.cells()[0];
            let value = match cell.value() {
                calc_host::ProjectedValue::Calculated { value, .. } => format!("{:?}", value.core_ref()),
                calc_host::ProjectedValue::Literal(value) => format!("{:?}", value.core_ref()),
                calc_host::ProjectedValue::FileCached(cached) => format!("{:?}", cached.value()).replace("FiniteNumber(10.0)", "10.0"),
                other => format!("{other:?}"),
            };
            out.push(format!(
                "R{row}C{column} {:?} {value} format {} rich {}",
                cell.input(),
                host.cell_style(at),
                defs.text_sources().contains_key(&at),
            ));
        }
    }
    // Column B and row 4 carry their format down and across the whole sheet.
    out.push(format!("far {} {}", host.cell_style(at(id, 900_000, 2)), host.cell_style(at(id, 4, 9_000))));
    let layouts = defs.axis_layouts();
    for column in [1, 2, 7, 8, 16_000] {
        let band = layouts.get(id, calc_doc_model::Axis::Columns, column);
        let width = band.size().or_else(|| host.loaded().sheet(id)?.geometry().default_column_width);
        out.push(format!("column {column} {width:?} {}", band.hidden()));
    }
    let row = layouts.get(id, calc_doc_model::Axis::Rows, 2);
    out.push(format!("row 2 {:?}", row.size()));
    let area = |area: GridArea| (area.first().row(), area.first().column(), area.last().row(), area.last().column());
    out.push(format!("merges {:?}", host.merged_areas(id).into_iter().map(area).collect::<Vec<_>>()));
    out.push(format!(
        "arrays {:?}",
        defs.arrays().filter(|a| a.area().sheet() == id).map(|a| (area(a.area()), a.kind())).collect::<Vec<_>>()
    ));
    out.push(format!("filter {:?}", defs.auto_filter(id).map(|f| area(f.area))));
    out.push(format!("panes {:?}", defs.frozen_panes(id)));
    out.push(format!(
        "rules {:?}",
        defs.conditional_rules(id).iter().map(|r| (r.areas.iter().map(|a| area(*a)).collect::<Vec<_>>(), r.formulas.clone())).collect::<Vec<_>>()
    ));
    out.push(format!(
        "validations {:?}",
        defs.validations(id).iter().map(|v| (v.areas.clone(), v.kind.clone(), v.operator.clone(), v.formula1.clone(), v.show_error)).collect::<Vec<_>>()
    ));
    out.push(format!("page {:?}", defs.page_setup(id)));
    out.push(format!("tab {:?}", defs.tab_color(id)));
    let view = host.sheet_view(id).unwrap();
    out.push(format!("view grid {:?} zoom {}", view.show_grid_lines, view.display_zoom()));
    out.push(format!("protection {:?}", host.sheet_protection(id).map(|p| p.allow)));
    let names: Vec<_> = defs
        .names()
        .iter()
        .filter(|n| n.scope == calc_doc_model::NameScope::Sheet(id))
        .map(|n| (n.name.clone(), n.formula.rsplit_once('!').unwrap().1.to_owned()))
        .collect();
    out.push(format!("names {names:?}"));
    out
}

fn copy(book: &mut HostSession, source: &str, before: Option<&str>) -> SheetId {
    let before = before.map(|name| sheet(book, name));
    let plan = book.prepare_sheet_copy(sheet(book, source), before).unwrap();
    let previewed = book.preview_edits(plan.edits()).unwrap();
    let receipt = book.dispatch(SkinIntent::Edit { edits: plan.edits().to_vec() });
    assert!(receipt.accepted(), "{receipt:?}");
    assert_eq!(previewed.sheets(), book.host().model().sheets());
    book.finish_sheet_copy(&plan);
    assert_eq!(sheet(book, plan.name()), plan.sheet());
    plan.sheet()
}

fn reopened(book: &mut HostSession) -> HostSession {
    let mut bytes = Vec::new();
    book.save(&SavePolicy::default(), &mut bytes).unwrap();
    open(bytes)
}

fn assert_same(book: &HostSession, source: &str, copy: &str) {
    for (source, copy) in shown(book, source).into_iter().zip(shown(book, copy)) {
        assert_eq!(source, copy);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_e0v7r_1__a_copied_sheet_holds_what_its_source_holds_also_after_reopening() {
    let mut book = open(package(SHEET));
    let settled = |book: &HostSession| shown(book, "Sheet1").into_iter().filter(|line| !line.contains("Formula")).collect::<Vec<_>>();
    let before = settled(&book);
    assert!(before.iter().any(|line| line.contains("rich true")), "{before:#?}");
    assert!(before.iter().any(|line| line.contains("tab Some(") && line.contains("0.39997558519241921")), "{before:#?}");
    let depth = book.history_depth();
    let added = copy(&mut book, "Sheet1", Some("Sheet1"));
    assert_eq!(tabs(&book), "Sheet1 (2)|Sheet1|Sheet2");
    for (now, before) in settled(&book).into_iter().zip(before) {
        assert_eq!(now, before, "the source is unchanged");
    }
    assert_same(&book, "Sheet1", "Sheet1 (2)");
    let anchor = at(added, 1, 1);
    let calc_host::ReferenceTarget::Area(block) = book.host().resolve_reference_text(anchor, "Block") else {
        panic!("the local name resolves");
    };
    assert_eq!(block.sheet(), added, "the copy's local name names the copy's cells");

    // One Undo takes the whole copy away, and Redo brings all of it back.
    assert_eq!(book.history_depth(), (depth.0 + 1, 0));
    assert!(book.dispatch(SkinIntent::Undo).accepted());
    assert_eq!(tabs(&book), "Sheet1|Sheet2");
    assert_eq!(book.host().model().definitions().names().len(), 3);
    let redo = book.dispatch(SkinIntent::Redo);
    assert!(redo.accepted(), "{:?}", redo.error);
    assert_same(&book, "Sheet1", "Sheet1 (2)");

    let again = reopened(&mut book);
    assert_eq!(tabs(&again), "Sheet1 (2)|Sheet1|Sheet2");
    assert_same(&again, "Sheet1", "Sheet1 (2)");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_e0v7r_1__the_copy_calculates_from_its_own_cells_and_takes_the_next_free_name() {
    // Without the protection, so its cells can be entered.
    let open_sheet = SHEET.replace(r#"<sheetProtection sheet="1" formatCells="0"/>"#, "");
    let mut book = open(package(&open_sheet));
    let added = copy(&mut book, "Sheet1", None);
    assert_eq!(tabs(&book), "Sheet1|Sheet2|Sheet1 (2)");
    assert!(book.dispatch(SkinIntent::EnterCell { at: at(added, 1, 1), text: "7".into() }).accepted());
    let value = |book: &HostSession, sheet, row, column| {
        let page = project(book.host(), &ProjectionRequest { cells: vec![at(sheet, row, column)] }).unwrap();
        format!("{:?}", page.cells()[0].value())
    };
    let source = sheet(&book, "Sheet1");
    assert!(value(&book, added, 1, 2).contains("14"), "{}", value(&book, added, 1, 2));
    assert!(value(&book, source, 1, 2).contains("10"), "{}", value(&book, source, 1, 2));
    copy(&mut book, "Sheet1 (2)", Some("Sheet2"));
    assert_eq!(tabs(&book), "Sheet1|Sheet1 (3)|Sheet2|Sheet1 (2)");
}

/// The names local to a sheet, each with its formula and whether it is hidden.
fn local_names(book: &HostSession, name: &str) -> Vec<(String, String, bool)> {
    let id = sheet(book, name);
    let names = book.host().model().definitions().names().iter();
    let mut names: Vec<_> = names
        .filter(|n| n.scope == calc_doc_model::NameScope::Sheet(id))
        .map(|n| (n.name.clone(), n.formula.clone(), n.hidden))
        .collect();
    names.sort();
    names
}

fn formula(book: &HostSession, at: CellKey) -> String {
    match book.host().model().cell(at) {
        Some(calc_doc_model::CellInput::Formula(formula)) => formula.text().to_string_lossy(),
        other => panic!("{other:?}"),
    }
}

fn number(book: &HostSession, at: CellKey) -> String {
    let page = project(book.host(), &ProjectionRequest { cells: vec![at] }).unwrap();
    match page.cells()[0].value() {
        calc_host::ProjectedValue::Calculated { value, .. } => format!("{:?}", value.core_ref()),
        other => format!("{other:?}"),
    }
}

/// Sheet1 and Sheet2 with these cells, names (with their attributes) and, on Sheet1, this view.
fn named_book(cells: &[(&str, &str)], names: &str, view: &str) -> HostSession {
    let mut rows = String::new();
    for (index, (value, formula)) in cells.iter().enumerate() {
        let row = index + 1;
        let formula = if formula.is_empty() { String::new() } else { format!(r#"<c r="C{row}"><f>{formula}</f></c>"#) };
        rows += &format!(r#"<row r="{row}"><c r="A{row}"><v>{value}</v></c>{formula}</row>"#);
    }
    let xml = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">{view}<sheetData>{rows}</sheetData></worksheet>"#);
    let blank = calc_doc::blank_package_for_sheets(&["Sheet1", "Sheet2"]).unwrap();
    let bytes = crate::round_trip::package_with_part_from(&blank, "xl/worksheets/sheet1.xml", |_| xml.clone());
    open(crate::round_trip::package_with_part_from(&bytes, "xl/workbook.xml", |xml| {
        xml.replace("</sheets>", &format!("</sheets><definedNames>{names}</definedNames>"))
    }))
}

/// dc-99tlz (Excel 16.0.20625, 2026-12-22): a reference that names the sheet names the copy, text in INDIRECT and
/// the formulas of other sheets stay, and a run of sheets that ends at the source is lost.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_99tlz__a_formula_that_names_its_own_sheet_names_the_copy() {
    let mut book = named_book(
        &[
            ("5", "Sheet1!A1*2"),
            ("6", "SUM(Sheet1!$A$1:A2,Sheet2!A1)+A1"),
            ("7", "INDIRECT(&quot;Sheet1!A1&quot;)"),
            ("8", "SUM(Sheet1:Sheet2!A1)"),
            ("9", "Sheet1!Local"),
        ],
        r#"<definedName name="Local" localSheetId="0">Sheet1!$A$1</definedName>"#,
        "",
    );
    let other = sheet(&book, "Sheet2");
    assert!(book.dispatch(SkinIntent::EnterCell { at: at(other, 3, 1), text: "=Sheet1!A1".into() }).accepted());
    let added = copy(&mut book, "Sheet1", None);
    let formulas = |book: &HostSession, sheet| (1..=5).map(|row| formula(book, at(sheet, row, 3))).collect::<Vec<_>>();
    let expected = [
        "'Sheet1 (2)'!A1*2",
        "SUM('Sheet1 (2)'!$A$1:A2,Sheet2!A1)+A1",
        "INDIRECT(\"Sheet1!A1\")",
        "SUM(#REF!A1)",
        "'Sheet1 (2)'!Local",
    ];
    assert_eq!(formulas(&book, added), expected);
    assert_eq!(formula(&book, at(other, 3, 1)), "Sheet1!A1");
    // The copy follows its own cells, not the source's.
    assert!(book.dispatch(SkinIntent::EnterCell { at: at(added, 1, 1), text: "50".into() }).accepted());
    assert_eq!(number(&book, at(added, 1, 3)), "Number(100.0)");
    assert_eq!(number(&book, at(added, 5, 3)), "Number(50.0)");
    let again = reopened(&mut book);
    assert_eq!(formulas(&again, sheet(&again, "Sheet1 (2)")), expected.map(|text| text.replace("#REF!A1", "#REF!")));
}

/// dc-99tlz: a sheet that holds nothing but cells takes the short way to its commit; its formulas still find it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_99tlz__a_bare_sheet_of_cells_reads_its_copy() {
    let mut book = named_book(&[("5", "Sheet1!A1*2")], r#"<definedName name="Other">Sheet2!$A$1</definedName>"#, "");
    let added = copy(&mut book, "Sheet1", None);
    assert_eq!(local_names(&book, "Sheet1 (2)"), []);
    assert!(book.dispatch(SkinIntent::EnterCell { at: at(added, 1, 1), text: "7".into() }).accepted());
    assert_eq!(number(&book, at(added, 1, 3)), "Number(14.0)");
}

/// dc-99tlz: each workbook name that refers to the source gets a twin local to the copy, also one no formula uses;
/// the sheet's own names follow whatever their formula; one Undo takes them all away.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_99tlz__workbook_names_for_the_sheet_get_a_twin_on_the_copy() {
    let mut book = named_book(
        &[("5", "Shared*2")],
        concat!(
            r#"<definedName name="Constant">3</definedName>"#,
            r#"<definedName name="Mixed" localSheetId="0">SUM(Sheet1!$A$1:$A$3,Sheet2!$A$1)</definedName>"#,
            r#"<definedName name="Other">Sheet2!$A$1</definedName>"#,
            r#"<definedName name="Relative" localSheetId="0">Sheet1!A1</definedName>"#,
            r#"<definedName name="Secret" hidden="1">Sheet1!$A$4</definedName>"#,
            r#"<definedName name="Shared">Sheet1!$A$1</definedName>"#,
            r#"<definedName name="Unused">Sheet1!$A$1:$B$2</definedName>"#,
        ),
        "",
    );
    let twin = |name: &str, formula: &str, hidden| (name.to_owned(), formula.to_owned(), hidden);
    let added = copy(&mut book, "Sheet1", None);
    let expected = [
        twin("Mixed", "SUM('Sheet1 (2)'!$A$1:$A$3,Sheet2!$A$1)", false),
        twin("Relative", "'Sheet1 (2)'!A1", false),
        twin("Secret", "'Sheet1 (2)'!$A$4", true),
        twin("Shared", "'Sheet1 (2)'!$A$1", false),
        twin("Unused", "'Sheet1 (2)'!$A$1:$B$2", false),
    ];
    assert_eq!(local_names(&book, "Sheet1 (2)"), expected);
    assert_eq!(formula(&book, at(added, 1, 3)), "Shared*2");
    assert!(book.dispatch(SkinIntent::EnterCell { at: at(added, 1, 1), text: "50".into() }).accepted());
    assert_eq!(number(&book, at(added, 1, 3)), "Number(100.0)");
    assert_eq!(number(&book, at(sheet(&book, "Sheet1"), 1, 3)), "Number(10.0)");
    assert!(book.dispatch(SkinIntent::Undo).accepted());

    assert!(book.dispatch(SkinIntent::Undo).accepted());
    assert_eq!(tabs(&book), "Sheet1|Sheet2");
    assert_eq!(book.host().model().definitions().names().len(), 7);
    assert!(book.dispatch(SkinIntent::Redo).accepted());
    assert_eq!(local_names(&book, "Sheet1 (2)"), expected);
    // A copy of the copy has the same names, now all its own.
    copy(&mut book, "Sheet1 (2)", None);
    assert_eq!(local_names(&book, "Sheet1 (3)").len(), 5);
    let again = reopened(&mut book);
    assert_eq!(local_names(&again, "Sheet1 (2)"), expected);
}

/// dc-99tlz: the copy's number counts up from the source's own.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_99tlz__the_copy_number_counts_up_from_the_sources() {
    for (source, expected) in [
        ("Sheet1 (4)", "Sheet1 (5)"),
        ("Data", "Data (2)"),
        ("A(2)", "A(3)"),
        ("B (02)", "B (3)"),
        ("(2)", "(3)"),
        ("A (0)", "A (1)"),
        ("A (99)", "A (100)"),
        ("C (x)", "C (x) (2)"),
        ("Abcdefghijklmnopqrstuvwxyz12345", "Abcdefghijklmnopqrstuvwxyz1 (2)"),
    ] {
        let mut book = open(calc_doc::blank_package_for_sheets(&[source, "Other"]).unwrap());
        copy(&mut book, source, None);
        assert_eq!(tabs(&book), format!("{source}|Other|{expected}"));
    }
    let mut book = open(calc_doc::blank_package_for_sheets(&["A ()", "A (1)"]).unwrap());
    copy(&mut book, "A ()", None);
    assert_eq!(tabs(&book), "A ()|A (1)|A (2)");
}

/// dc-99tlz: a workbook name over a run of sheets that ends at the source gets a twin with the run lost, as a
/// formula on the copy does.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_99tlz__the_twin_of_a_name_over_a_run_of_sheets_loses_the_run() {
    let mut book = named_book(
        &[("5", "")],
        r#"<definedName name="Run">SUM(Sheet1:Sheet2!$A$1)</definedName>"#,
        "",
    );
    copy(&mut book, "Sheet2", None);
    assert_eq!(local_names(&book, "Sheet2 (2)"), [("Run".to_owned(), "SUM(#REF!$A$1)".to_owned(), false)]);
}

/// dc-99tlz: the copy has the source's selection, scroll position, zoom and gridlines, live or from the file.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_99tlz__the_copy_is_shown_as_its_source_is() {
    let view = r#"<sheetViews><sheetView showGridLines="0" topLeftCell="C40" zoomScale="80" workbookViewId="0"><selection activeCell="D42" sqref="D42:E44"/></sheetView></sheetViews>"#;
    let mut book = named_book(&[("5", "")], "<definedName name=\"One\">1</definedName>", view);
    let source = sheet(&book, "Sheet1");
    let area = |sheet, a: (u32, u32), b: (u32, u32)| GridArea::new(at(sheet, a.0, a.1), at(sheet, b.0, b.1)).unwrap();
    let plan = book.prepare_sheet_copy(source, None).unwrap();
    assert_eq!(plan.selection().active, Some(at(plan.sheet(), 42, 4)));
    assert_eq!(plan.selection().areas, [area(plan.sheet(), (42, 4), (44, 5))]);

    let selection = calc_host::Selection {
        active: Some(at(source, 7, 2)),
        areas: vec![area(source, (1, 1), (2, 2)), area(source, (6, 2), (9, 3))],
    };
    assert!(book.dispatch(SkinIntent::Select(selection)).accepted());
    let plan = book.prepare_sheet_copy(source, None).unwrap();
    let added = copy(&mut book, "Sheet1", None);
    let kept = book.remembered_selection(added).unwrap();
    assert_eq!(&kept, plan.selection());
    assert_eq!(kept.active, Some(at(added, 7, 2)));
    assert_eq!(kept.areas, [area(added, (1, 1), (2, 2)), area(added, (6, 2), (9, 3))]);
    let mut again = reopened(&mut book);
    // dc-a5pyx: a workbook opens with the selection it was saved with, not on A1.
    let source = sheet(&again, "Sheet1");
    assert_eq!(again.selection_on(source).active, Some(at(source, 42, 4)));
    assert_eq!(again.selection_on(source).areas, [area(source, (42, 4), (44, 5))]);
    again.select_default();
    let opened = again.selection();
    let opened_on = opened.active.unwrap().sheet();
    assert_eq!(opened, again.selection_on(opened_on));
    for book in [&book, &again] {
        let view = book.host().sheet_view(sheet(book, "Sheet1 (2)")).unwrap();
        assert_eq!((view.top_left, view.display_zoom(), view.show_grid_lines), (Some((40, 3)), 80, Some(false)));
    }
}

/// dc-99tlz: the copy of a hidden sheet is hidden, also after Redo; a very hidden sheet is not copied.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_99tlz__the_copy_of_a_hidden_sheet_is_hidden() {
    use calc_host::SheetVisibility::{Hidden, VeryHidden, Visible};
    let mut book = named_book(&[("5", "")], r#"<definedName name="One">1</definedName>"#, "");
    let source = sheet(&book, "Sheet1");
    let set = |book: &mut HostSession, visibility| {
        let change = SheetChange::SetVisibility(visibility);
        let receipt = book.dispatch(SkinIntent::Command(WorkbookCommand::Sheet { sheet: Some(source), change }));
        assert!(receipt.accepted(), "{receipt:?}");
    };
    let seen = |book: &HostSession| book.host().sheets().iter().map(|s| s.visibility()).collect::<Vec<_>>();
    let start = at(sheet(&book, "Sheet2"), 3, 3);
    assert!(book.dispatch(SkinIntent::Select(calc_host::Selection::cell(start))).accepted());
    set(&mut book, Hidden);
    let plan = book.prepare_sheet_copy(source, None).unwrap();
    assert!(plan.hidden());
    copy(&mut book, "Sheet1", None);
    assert_eq!(seen(&book), [Hidden, Visible, Hidden]);
    assert_eq!(book.selection().active, Some(start));
    assert!(book.dispatch(SkinIntent::Undo).accepted());
    assert_eq!(seen(&book), [Hidden, Visible]);
    assert!(book.dispatch(SkinIntent::Redo).accepted());
    assert_eq!(seen(&book), [Hidden, Visible, Hidden]);
    assert_eq!(seen(&reopened(&mut book)), [Hidden, Visible, Hidden]);
    set(&mut book, VeryHidden);
    let answer = book.prepare_sheet_copy(source, None).unwrap_err();
    assert_eq!(answer.to_string(), "Unable to get the Copy property of the Worksheet class");
}

/// dc-99tlz: a sheet whose password only the file knows is copied under that password.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_99tlz__a_sheet_with_a_password_from_the_file_is_copied_with_it() {
    for held in [
        r#"password="CC1A""#,
        r#"algorithmName="SHA-512" hashValue="AAAA" saltValue="BBBB" spinCount="100000""#,
    ] {
        let xml = SHEET.replace("<sheetProtection ", &format!("<sheetProtection {held} "));
        let mut book = open(package(&xml));
        copy(&mut book, "Sheet1", None);
        assert_same(&book, "Sheet1", "Sheet1 (2)");
        let again = reopened(&mut book);
        let file = |name| again.host().loaded().sheet(sheet(&again, name)).unwrap().protection().cloned().unwrap();
        assert_eq!(file("Sheet1 (2)"), file("Sheet1"));
        assert!(!file("Sheet1 (2)").password.is_empty());
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_e0v7r_1__a_note_and_a_chart_made_in_the_session_are_copied_and_the_chart_reads_the_copy() {
    let mut book = open(package(&SHEET.replace(r#"<sheetProtection sheet="1" formatCells="0"/>"#, "")));
    let source = sheet(&book, "Sheet1");
    let receipt = book.dispatch(SkinIntent::Command(WorkbookCommand::ChartCreate {
        revision: book.host().revision().get(),
        area: GridArea::new(at(source, 1, 1), at(source, 2, 2)).unwrap(),
        kind: "bar".into(),
        rows: false,
        headers: false,
        categories: false,
    }));
    assert!(receipt.accepted(), "{receipt:?}");
    let receipt = book.dispatch(SkinIntent::Command(WorkbookCommand::ReviewAction {
        at: at(source, 9, 9),
        revision: book.host().revision().get(),
        action: calc_host::ReviewAction::Create {
            parent: None,
            threaded: false,
            author: "A".into(),
            text: "Check this".into(),
            timestamp: String::new(),
        },
    }));
    assert!(receipt.accepted(), "{receipt:?}");
    let notes = |book: &HostSession, sheet: SheetId| {
        let notes = book.host().model().definitions().review_notes(sheet).to_vec();
        notes.into_iter().map(|note| (note.at.row(), note.at.column(), note.text)).collect::<Vec<_>>()
    };
    let added = copy(&mut book, "Sheet1", None);
    assert_eq!(notes(&book, added), [(9, 9, "Check this".to_owned())]);
    let formulas = |book: &HostSession, sheet: SheetId| {
        let charts = book.host().model().definitions().charts(sheet).to_vec();
        assert_eq!(charts.len(), 1);
        charts[0].plots[0].series[0].values.as_ref().and_then(|data| data.formula.clone()).unwrap()
    };
    assert_eq!(formulas(&book, added), formulas(&book, source).replace("Sheet1!", "'Sheet1 (2)'!"));
    let again = reopened(&mut book);
    for name in ["Sheet1", "Sheet1 (2)"] {
        assert_eq!(notes(&again, sheet(&again, name)), [(9, 9, "Check this".to_owned())]);
    }
    assert_eq!(
        formulas(&again, sheet(&again, "Sheet1 (2)")),
        formulas(&again, sheet(&again, "Sheet1")).replace("Sheet1!", "'Sheet1 (2)'!"),
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_x8cb5__a_copy_has_the_ranges_that_may_be_changed_while_its_sheet_is_protected() {
    let ranges = r#"<protectedRanges><protectedRange password="CC1A" sqref="A1 B2:C3" name="Open" securityDescriptor="O:WDG:WD"/></protectedRanges><autoFilter"#;
    let mut book = open(package(&SHEET.replace("<autoFilter", ranges)));
    let added = copy(&mut book, "Sheet1", None);
    let held = |book: &HostSession, of| book.host().edit_ranges(of).into_iter()
        .map(|range| (range.name, range.areas.len(), range.password.legacy, range.security)).collect::<Vec<_>>();
    let expected = [("Open".to_owned(), 2, "CC1A".to_owned(), Some("O:WDG:WD".to_owned()))];
    assert_eq!(held(&book, added), expected);
    assert!(book.host().edit_ranges(added).iter().flat_map(|range| &range.areas).all(|area| area.sheet() == added));
    let again = reopened(&mut book);
    let kept: Vec<_> = again.host().model().sheets().iter().map(|tab| held(&again, tab.id()).len()).collect();
    assert_eq!((kept.len(), kept.iter().sum::<usize>()), (3, 2));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_e0v7r_1__content_a_copy_cannot_hold_refuses_it_and_changes_nothing() {
    let refused = |xml: String, what: &str| {
        let book = open(package(&xml));
        let revision = book.host().revision();
        let answer = book.prepare_sheet_copy(sheet(&book, "Sheet1"), None).unwrap_err();
        assert!(
            matches!(&answer, SheetCopyRefusal::NotModelled { what: told, .. } if told == what),
            "{answer:?}"
        );
        assert_eq!((book.host().revision(), book.history_depth(), tabs(&book).as_str()), (revision, (0, 0), "Sheet1|Sheet2"));
    };
    let scenarios = r#"<scenarios current="0"><scenario name="Low" count="1"><inputCells r="A1" val="1"/></scenario></scenarios><autoFilter"#;
    refused(SHEET.replace("<autoFilter", scenarios), "scenarios");

    // A workbook whose structure is protected takes no new sheet.
    let locked = crate::round_trip::package_with_part_from(&package(SHEET), "xl/workbook.xml", |xml| {
        xml.replace("<sheets>", r#"<workbookProtection lockStructure="1"/><sheets>"#)
    });
    let book = open(locked);
    assert!(matches!(
        book.prepare_sheet_copy(sheet(&book, "Sheet1"), None),
        Err(SheetCopyRefusal::Refused(_))
    ));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_e0v7r_1__a_batch_that_fills_a_new_sheet_reaches_no_other_sheet() {
    let mut book = open(package(SHEET));
    let source = sheet(&book, "Sheet1");
    let mut edits = book.prepare_sheet_copy(source, None).unwrap().edits().to_vec();
    edits.push(CellEdit::Clear { area: GridArea::cell(at(source, 1, 1)) });
    let revision = book.host().revision();
    assert!(!book.dispatch(SkinIntent::Edit { edits }).accepted());
    assert_eq!((book.host().revision(), tabs(&book).as_str()), (revision, "Sheet1|Sheet2"));
    // The identity the refused batch was planned with is still free.
    let receipt = book.dispatch(SkinIntent::Command(WorkbookCommand::Sheet {
        sheet: None,
        change: SheetChange::Add { name: "Next".into() },
    }));
    assert!(receipt.accepted(), "{receipt:?}");
}

/// dc-sei2d: a chart the file holds is copied with everything its part says, also what the model does not hold (a
/// surface, trend lines, drop lines), with its style and colors as parts of its own.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_sei2d__a_chart_of_the_file_is_copied_with_all_its_part_holds() {
    let file = include_bytes!("../../calc-doc/tests/fixtures/drawing/chart-kinds.xlsx").to_vec();
    let mut book = open(file.clone());
    let source = book.host().sheets()[0].id();
    let held = book.host().model().definitions().charts(source).to_vec();
    let names: Vec<String> = held.iter().map(|chart| chart.name.clone()).collect();
    assert!(held.len() > 20, "{names:?}");
    let copied = book.copy_objects(source, &names).unwrap();
    let edits = book.prepare_paste_objects(&copied, source, None).unwrap();
    book.preview_edits(&edits).unwrap();
    assert!(book.dispatch(SkinIntent::Edit { edits }).accepted());
    // The copy does not need its source any more.
    let edits = book.prepare_objects(source, &calc_host::ObjectsChange::Delete(vec![names[0].clone(), names[20].clone()])).unwrap();
    assert!(book.dispatch(SkinIntent::Edit { edits }).accepted());

    let bytes = |document: &calc_doc::OpenedDocument, part: &str| document.package().read_part(part).unwrap();
    let document = |bytes| calc_doc::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default()).unwrap();
    let mut saved = Vec::new();
    book.save(&SavePolicy::default(), &mut saved).unwrap();
    let (original, stored) = (document(file), document(saved.clone()));
    let again = open(saved);
    let charts = again.host().model().definitions().charts(again.host().sheets()[0].id()).to_vec();
    assert_eq!(charts.len(), 2 * held.len() - 2);
    let mut copies: Vec<_> = charts.iter().filter(|chart| !held.iter().any(|was| was.part == chart.part)).collect();
    assert_eq!(copies.len(), held.len());
    let mut own = std::collections::BTreeSet::new();
    for was in &held {
        let same = |copy: &&calc_doc::model::Chart| bytes(&original, &was.part) == bytes(&stored, &copy.part);
        let copy = copies.remove(copies.iter().position(same).unwrap_or_else(|| panic!("no copy has the bytes of {}", was.name)));
        assert_ne!(was.name, copy.name);
        let uses = |document: &calc_doc::OpenedDocument, part: &str| -> Vec<(String, String, String)> {
            document.package().relationships_of(Some(part)).map_or_else(Vec::new, |rels| rels.items().iter()
                .map(|used| (used.id.clone(), used.kind.clone(), used.resolved.clone().unwrap())).collect())
        };
        let (before, after) = (uses(&original, &was.part), uses(&stored, &copy.part));
        assert_eq!(before.len(), after.len());
        for (before, after) in before.iter().zip(&after) {
            assert_eq!((&before.0, &before.1), (&after.0, &after.1));
            assert!(own.insert(after.2.clone()), "{} is used by one copy", after.2);
            assert_eq!(bytes(&original, &before.2), bytes(&stored, &after.2));
        }
    }
    assert!(own.len() >= 14, "{own:?}");
}

/// dc-sei2d: the copy of a chart of the file reads the cells as they are now, changes on its own, and goes with a copy of
/// its sheet.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_sei2d__the_copy_of_a_chart_of_the_file_follows_the_cells_and_changes_on_its_own() {
    use calc_host::{Axis, AxisChange, AxisEdit};
    let mut book = open(include_bytes!("fixtures/dc_6yw/charts.xlsx").to_vec());
    let source = book.host().sheets().iter().map(|entry| entry.id())
        .find(|id| !book.host().model().definitions().charts(*id).is_empty()).unwrap();
    let charts = |book: &HostSession, sheet| book.host().model().definitions().charts(sheet).to_vec();
    let formulas = |chart: &calc_doc::model::Chart| chart.clone().formulas_mut().map(|formula| formula.clone()).collect::<Vec<_>>();
    let first = charts(&book, source).remove(0);
    let count = charts(&book, source).len();
    let before = formulas(&first);
    assert!(book.dispatch(SkinIntent::EditAxis(AxisEdit::new(source, Axis::Rows, AxisChange::Insert, 1, 1).unwrap())).accepted());
    let copied = book.copy_objects(source, &[first.name.clone()]).unwrap();
    let edits = book.prepare_paste_objects(&copied, source, Some(at(source, 30, 2))).unwrap();
    assert!(book.dispatch(SkinIntent::Edit { edits }).accepted());
    let copy = charts(&book, source).pop().unwrap();
    let moved = formulas(&copy);
    assert_ne!(moved, before);
    let edits = book.prepare_chart_design(source, &copy.name, &calc_host::ChartDesign::Title(Some("Mine".into())));
    // Two objects of one name cannot be told apart here: the copy has a name of its own.
    assert_ne!(copy.name, first.name);
    assert!(book.dispatch(SkinIntent::Edit { edits: edits.unwrap() }).accepted());
    let name = book.host().model().sheet_by_id(source).unwrap().name().text().to_string_lossy();
    let added = self::copy(&mut book, &name, None);
    let twin = book.host().model().sheet_by_id(added).unwrap().name().text().to_string_lossy();
    assert_eq!(charts(&book, added).len(), count + 1);

    let again = reopened(&mut book);
    let (source, added) = (sheet(&again, &name), sheet(&again, &twin));
    let kept = charts(&again, source);
    assert_eq!((kept[0].title.clone(), formulas(&kept[0])), (first.title.clone(), moved.clone()));
    assert_eq!((kept[count].title.as_deref(), formulas(&kept[count])), (Some("Mine"), moved.clone()));
    let on_twin = charts(&again, added);
    assert_eq!(on_twin.len(), count + 1);
    assert_eq!(on_twin[count].title.as_deref(), Some("Mine"));
    for (one, two) in kept.iter().zip(&on_twin) {
        let (one, two) = (formulas(one), formulas(two));
        assert!(one.iter().zip(&two).all(|(one, two)| one != two || !one.contains(name.as_str())), "{one:?} {two:?}");
        assert!(two.iter().all(|formula| formula.contains(twin.as_str())), "{two:?}");
    }
}

/// dc-zjsg.9: a shape with an equation is moved, copied, grouped and taken out of a group with it, and the file keeps the
/// equation each time. What would leave it out, another text, is refused before it reaches the workbook.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_9__an_equation_stays_through_edits_and_copies() {
    use calc_host::{Points, Shape, ShapeChange};
    let bytes = include_bytes!("../../calc-doc/tests/fixtures/drawing/equations.xlsx").to_vec();
    let book = || open(bytes.clone());
    let edit = |book: &mut HostSession, change: ShapeChange| {
        let (sheet, revision) = (sheet(book, "Equations"), book.host().revision().get());
        book.dispatch(SkinIntent::Command(WorkbookCommand::Shape { sheet, revision, change })).accepted()
    };
    fn lines(shapes: &[Shape]) -> Vec<String> {
        let mut all: Vec<String> = shapes.iter().flat_map(|shape| {
            shape.equations.iter().map(|equation| equation.linear.clone()).chain(lines(&shape.children)).collect::<Vec<_>>()
        }).collect();
        all.sort();
        all
    }
    let on = |book: &HostSession, name: &str| lines(book.host().shapes(sheet(book, name)));
    let after = |book: &mut HostSession, name: &str| {
        let shown = on(book, name);
        let saved = reopened(book);
        assert_eq!(on(&saved, name), shown, "the file has what the sheet had");
        shown
    };
    let with = |more: &[&str]| {
        let mut all: Vec<String> = ["(𝑎+𝑏)/2", "(𝑎+𝑏)/2", "(𝑎+𝑏)/2", "𝑥^2", "𝐱=▭𝑦"].iter().chain(more).map(|line| (*line).to_owned()).collect();
        all.sort();
        all
    };
    let points = Points::new;
    assert_eq!(on(&book(), "Equations"), with(&[]));

    for (what, change, more) in [
        ("move", ShapeChange::Nudge { id: 3, dx: points(12.0), dy: points(6.0) }, &[][..]),
        ("name", ShapeChange::Name { id: 3, name: "The mean".into() }, &[]),
        ("name in a group", ShapeChange::Name { id: 7, name: "In the group".into() }, &[]),
        ("duplicate", ShapeChange::Duplicate { id: 3, dx: points(12.0), dy: points(6.0) }, &["(𝑎+𝑏)/2", "𝑥^2"]),
        ("duplicate a group", ShapeChange::Duplicate { id: 5, dx: points(12.0), dy: points(6.0) }, &["(𝑎+𝑏)/2"]),
        ("group", ShapeChange::Group { ids: vec![2, 3] }, &[]),
        ("ungroup", ShapeChange::Ungroup { id: 5 }, &[]),
    ] {
        let mut book = book();
        assert!(edit(&mut book, change), "{what}");
        assert_eq!(after(&mut book, "Equations"), with(more), "{what}");
    }

    // The texts and fonts are refused, and the equations are still there.
    let mut changed = book();
    let body = Box::new(calc_host::ShapeBody { bold: true, ..changed.host().shapes(sheet(&changed, "Equations"))[1].body.clone() });
    for change in [
        ShapeChange::Text { id: 3, text: "Another".into() },
        ShapeChange::Text { id: 7, text: "Another".into() },
        ShapeChange::TextParts { id: 3, paragraphs: vec!["Another".into()], body: body.clone() },
        ShapeChange::TextLink { id: 3, link: Some("Equations!$A$1".into()) },
        ShapeChange::Body { id: 3, body: body.clone() },
    ] {
        assert!(!edit(&mut changed, change.clone()), "{change:?}");
    }
    let inset = Box::new(calc_host::ShapeBody { left_inset: Some(0), ..changed.host().shapes(sheet(&changed, "Equations"))[1].body.clone() });
    assert!(edit(&mut changed, ShapeChange::Body { id: 3, body: inset }));
    assert_eq!(after(&mut changed, "Equations"), with(&[]));

    // To another sheet, by itself and with its sheet.
    let mut pasted = book();
    let copied = pasted.copy_objects(sheet(&pasted, "Equations"), &["TextBox 2".into(), "Group 4".into()]).unwrap();
    let edits = pasted.prepare_paste_objects(&copied, sheet(&pasted, "Empty"), None).unwrap();
    assert!(pasted.dispatch(SkinIntent::Edit { edits }).accepted());
    assert_eq!(after(&mut pasted, "Empty").len(), 3);
    let mut whole = book();
    let added = copy(&mut whole, "Equations", None);
    let name = whole.host().model().sheet_by_id(added).unwrap().name().text().to_string_lossy();
    assert_eq!(after(&mut whole, &name), with(&[]));
}
