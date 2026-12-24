//! dc-4oy5: the worksheet's Lotus evaluation option (`sheetPr transitionEvaluation="1"`) reaches
//! the shared evaluator through CalcDoc and CalcEngine, and a save keeps it. Excel
//! 16.0.20527.20150 stored 5174218 for a sum over text in a flagged sheet (Dec Calcs B25 of the
//! archived Batch 1 workbook), where default-mode Excel gives #VALUE!. Only infix `+` is modelled;
//! the other operators wait on the flag-on/off matrix.

use calc_host::value::{CalcValue, CellKey, CoreRef, WorksheetErrorCode};
use calc_host::{
    CalcMode, HostOptions, HostProgress, HostState, MemorySource, OpenPolicy, PackageRead,
    ProjectedValue, ProjectionRequest, SavePolicy, Unobserved, WorkBudget, calculate_full, project,
    save, step,
};
use std::sync::Arc;

#[allow(dead_code)]
mod chost_m1_1_support;
use chost_m1_1_support::stored_zip;

const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const RELATIONSHIPS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// One sheet: A1 holds the text "abc"; B1..E1 are sums over it.
fn workbook(sheet_pr: &str) -> Vec<u8> {
    workbook_of(
        sheet_pr,
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>abc</t></is></c><c r="B1"><f>A1+5</f></c><c r="C1"><f>5+A1</f></c><c r="D1"><f>"abc"+5</f></c><c r="E1"><f>A1+A1</f></c></row>"#,
    )
}

fn workbook_of(sheet_pr: &str, rows: &str) -> Vec<u8> {
    let sheet = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><worksheet xmlns="{MAIN}">{sheet_pr}<sheetData>{rows}</sheetData></worksheet>"#
    );
    let types = r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#;
    let root = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="{RELATIONSHIPS}"><Relationship Id="rId1" Type="{R}/officeDocument" Target="xl/workbook.xml"/></Relationships>"#
    );
    let book = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><workbook xmlns="{MAIN}" xmlns:r="{R}"><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>"#
    );
    let book_rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="{RELATIONSHIPS}"><Relationship Id="rId1" Type="{R}/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#
    );
    stored_zip(&[
        ("[Content_Types].xml", types.as_bytes()),
        ("_rels/.rels", root.as_bytes()),
        ("xl/workbook.xml", book.as_bytes()),
        ("xl/_rels/workbook.xml.rels", book_rels.as_bytes()),
        ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
    ])
}

fn open(bytes: Vec<u8>) -> HostState {
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(bytes));
    HostState::open(
        source,
        &OpenPolicy::default(),
        HostOptions {
            calc_mode: Some(CalcMode::Manual),
            ..HostOptions::default()
        },
    )
    .expect("the package opens")
}

fn calculated_row(host: &mut HostState) -> Vec<CalcValue> {
    calculate_full(host);
    loop {
        match step(host, WorkBudget::UNLIMITED, &mut Unobserved) {
            HostProgress::Calculating { .. } => {}
            HostProgress::Failed(why) => panic!("recalculation failed: {why}"),
            _ => break,
        }
    }
    let sheet = host.sheets()[0].id();
    let cells: Vec<CellKey> = (2..=5).map(|c| CellKey::new(sheet, 1, c).unwrap()).collect();
    let projection = project(host, &ProjectionRequest { cells }).expect("projected");
    projection
        .cells()
        .iter()
        .map(|cell| match cell.value() {
            ProjectedValue::Calculated { value, .. } => value.clone(),
            other => panic!("not calculated: {other:?}"),
        })
        .collect()
}

fn number(value: &CalcValue) -> Option<f64> {
    match value.core_ref() {
        CoreRef::Number(n) => Some(n),
        _ => None,
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_4oy5__a_flagged_sheet_reads_text_as_zero_and_a_save_keeps_the_flag() {
    let flagged = r#"<sheetPr transitionEvaluation="1"/>"#;
    let mut host = open(workbook(flagged));
    let row = calculated_row(&mut host);
    let numbers: Vec<_> = row.iter().map(number).collect();
    assert_eq!(numbers, [Some(5.0), Some(5.0), Some(5.0), Some(0.0)], "{row:?}");

    let mut saved = Vec::new();
    save(&host, &SavePolicy::default(), &mut saved).expect("saved");
    let mut reopened = open(saved);
    let row = calculated_row(&mut reopened);
    let numbers: Vec<_> = row.iter().map(number).collect();
    assert_eq!(numbers, [Some(5.0), Some(5.0), Some(5.0), Some(0.0)], "after reopen: {row:?}");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_4oy5__an_unflagged_sheet_keeps_the_default_value_error() {
    for sheet_pr in ["", r#"<sheetPr transitionEvaluation="0"/>"#, r#"<sheetPr/>"#] {
        let mut host = open(workbook(sheet_pr));
        for value in calculated_row(&mut host) {
            assert_eq!(value, CalcValue::error(WorksheetErrorCode::Value), "{sheet_pr}");
        }
    }
}

/// The rows of ww35's `tev1-matrix-live.tsv` that read a cell (Excel 16.0.20625: A1 "abc", A3 blank, A4 TRUE, A5 7), and
/// a blank beside a text, as public workbooks saved with the option hold it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_4oy5__functions_and_blanks_under_the_option() {
    let value = CalcValue::error(WorksheetErrorCode::Value);
    let one = CalcValue::number;
    for (formulas, expected) in [
        (["PRODUCT(A1,2)", "PRODUCT(A1:A5)", "SUM(A4,5)", "SUM(A1:A5)"], [one(0.0), one(0.0), one(6.0), one(8.0)]),
        (["VALUE(A4)", "VALUE(\"\")", "LEN(A5)", "LEFT(A5)"], [one(1.0), one(0.0), value.clone(), value]),
        (
            ["IF(A3=\" \",1,2)", "IF(A3=\"Check\",1,2)", "IF(A1&gt;A3,1,2)", "IF(A1=\"\",1,2)"],
            [one(1.0), one(1.0), one(2.0), one(2.0)],
        ),
        (
            ["DATE(YEAR(A3)+14,MONTH(A3),DAY(A3))", "DATE(2020,2,1)", "SUM(A5,5)", "ROUND(IF(A3=\"\",\"\",1),2)"],
            [CalcValue::error(WorksheetErrorCode::Num), one(43862.0), one(12.0), one(0.0)],
        ),
    ] {
        let cells: String = ["B", "C", "D", "E"]
            .iter()
            .zip(formulas)
            .map(|(column, formula)| format!(r#"<c r="{column}1"><f>{formula}</f></c>"#))
            .collect();
        let rows = format!(
            r#"<row r="1"><c r="A1" t="inlineStr"><is><t>abc</t></is></c>{cells}</row><row r="2"><c r="A2" t="inlineStr"><is><t>5</t></is></c></row><row r="4"><c r="A4" t="b"><v>1</v></c></row><row r="5"><c r="A5"><v>7</v></c></row>"#
        );
        let mut host = open(workbook_of(r#"<sheetPr transitionEvaluation="1"/>"#, &rows));
        assert_eq!(calculated_row(&mut host), expected, "{formulas:?}");
    }
}
