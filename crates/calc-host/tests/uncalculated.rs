//! Workbooks with formulas no program calculated, as scripts write them (openpyxl without values, XlsxWriter with 0):
//! they are calculated as they open, also when the program gives the workbook its folder first.
//! tests/fixtures/uncalculated/make.py makes the files.
#![allow(non_snake_case)]

use super::round_trip::package_with_part_from;
use calc_host::value::{CellKey, CoreRef};
use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, ProjectedValue, ProjectionRequest, SkinIntent, project};
use std::sync::Arc;

const OPENPYXL: &[u8] = include_bytes!("fixtures/uncalculated/openpyxl.xlsx");
const XLSXWRITER: &[u8] = include_bytes!("fixtures/uncalculated/xlsxwriter.xlsx");
const CALCULATED: [&str; 4] = ["6", "5", "total 5", "29"];

fn open(bytes: &[u8]) -> HostSession {
    let source = Arc::new(MemorySource::new(bytes.to_vec()));
    let mut session = HostSession::open_named(source, &OpenPolicy::default(), HostOptions::default(), "Script.xlsx").unwrap();
    session.set_file_location("/home/someone/Script.xlsx".into());
    session.set_current_directory(Some("/home/someone".into()));
    while session.has_pending_calculation() {
        session.advance_calculation();
    }
    session
}

/// What B1, B2, B3 and C1 show.
fn shown(session: &HostSession) -> Vec<String> {
    let sheet = session.host().sheets()[0].id();
    let cells = [(1, 2), (2, 2), (3, 2), (1, 3)].map(|(row, column)| CellKey::new(sheet, row, column).unwrap()).to_vec();
    let page = project(session.host(), &ProjectionRequest { cells }).unwrap();
    let text = |cell: &ProjectedValue| match cell {
        ProjectedValue::Calculated { value, .. } => match value.core_ref() {
            CoreRef::Number(number) => number.to_string(),
            CoreRef::Text(text) => text.to_string_lossy().to_string(),
            other => format!("{other:?}"),
        },
        _ => "not calculated".into(),
    };
    page.cells().iter().map(|cell| text(cell.value())).collect()
}

fn with_calculation(bytes: &[u8], attributes: &str) -> Vec<u8> {
    package_with_part_from(bytes, "xl/workbook.xml", |xml| {
        let changed = xml.replace(r#"fullCalcOnLoad="1""#, attributes);
        assert_ne!(changed, xml);
        changed
    })
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn workbooks_written_by_scripts_are_calculated_as_they_open() {
    for bytes in [OPENPYXL, XLSXWRITER] {
        assert_eq!(shown(&open(bytes)), CALCULATED);
        // Without the request for a full calculation too.
        assert_eq!(shown(&open(&with_calculation(bytes, ""))), CALCULATED);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_manual_workbook_written_by_a_script_waits_for_calculate_now() {
    for bytes in [OPENPYXL, XLSXWRITER] {
        for attributes in [r#"calcMode="manual""#, r#"calcMode="manual" fullCalcOnLoad="1""#] {
            let mut session = open(&with_calculation(bytes, attributes));
            assert_eq!(shown(&session), ["not calculated"; 4]);
            assert!(session.dispatch(SkinIntent::Recalculate).accepted());
            while session.has_pending_calculation() {
                session.advance_calculation();
            }
            assert_eq!(shown(&session), CALCULATED);
        }
    }
}

/// A calculation the person stopped stays stopped when the workbook gets another folder.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_stopped_calculation_stays_stopped_in_another_folder() {
    let source = Arc::new(MemorySource::new(OPENPYXL.to_vec()));
    let mut session = HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap();
    session.cancel_calculation();
    session.set_file_location("/home/someone/Script.xlsx".into());
    assert!(!session.has_pending_calculation());
}
