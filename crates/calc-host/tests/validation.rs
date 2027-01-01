//! dc-6yw: data validation as calc-host decides it, against what Excel 16.0.20430 decides for the
//! same workbook (tests/fixtures/dc_6yw: data-validation.xlsx, authored in Excel by make-dv.ps1,
//! which wrote each candidate entry and recorded Range.Validation.Value in dv-excel.txt).

// Case names are fixed identities of the form `<bead>__<case>`.
#![allow(non_snake_case)]

use calc_host::value::{CellKey, CoreRef, SheetId};
use calc_host::{
    ErrorStyle, HostOptions, HostSession, IntentError, MemorySource, OpenPolicy, PackageRead,
    SkinIntent, interpret_entry_in,
};
use std::sync::Arc;

const WORKBOOK: &[u8] = include_bytes!("fixtures/dc_6yw/data-validation.xlsx");
const EXCEL: &str = include_str!("fixtures/dc_6yw/dv-excel.txt");

fn session() -> HostSession {
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(WORKBOOK.to_vec()));
    // The en-US profile DNA Calc opens with, under which a typed 6/1/2024 is a date.
    let options = HostOptions {
        locale: calc_host::FormatProfile::for_culture("en-US"),
        ..HostOptions::default()
    };
    let mut session = HostSession::open(source, &OpenPolicy::default(), options).expect("it opens");
    assert!(session.dispatch(SkinIntent::Recalculate).accepted());
    session
}

fn at(sheet: SheetId, address: &str) -> CellKey {
    let split = address.find(|c: char| c.is_ascii_digit()).unwrap();
    let (letters, digits) = address.split_at(split);
    let column = letters
        .bytes()
        .fold(0u32, |n, b| n * 26 + u32::from(b - b'A' + 1));
    CellKey::new(sheet, digits.parse().unwrap(), column).unwrap()
}

/// Every candidate entry Excel judged: whole numbers, decimals, text length, dates, lists written
/// in the rule (case kept) and read from cells and a name (case ignored), blanks with and without
/// allowBlank.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_6yw__entries_allowed_as_excel_allows_them() {
    let session = session();
    let host = session.host();
    let sheet = host.sheets()[0].id();
    let environment = host.entry_environment();
    let mut compared = 0;
    for line in EXCEL.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        let [address, candidate, valid] = fields[..] else {
            panic!("a line of three fields: {line}");
        };
        let input = interpret_entry_in(candidate, Some(&environment)).expect("an entry");
        let allowed = host.check_entry(at(sheet, address), input.as_ref()).is_ok();
        assert_eq!(allowed, valid == "1", "{address} {candidate:?}");
        compared += 1;
    }
    assert_eq!(compared, 27);
}

/// The rules as a skin shows them, the lists' items, and the session refusing a stop rule's
/// disallowed entry while taking a warning rule's.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_6yw__lists_prompts_and_refusals() {
    let mut session = session();
    let sheet = session.host().sheets()[0].id();
    let host = session.host();
    let texts = |address: &str| -> Vec<String> {
        host.validation_list(at(sheet, address))
            .expect("a list")
            .iter()
            .map(|value| match value.core_ref() {
                CoreRef::Text(text) => text.to_string_lossy(),
                CoreRef::Number(n) => format!("{n}"),
                other => format!("{other:?}"),
            })
            .collect()
    };
    assert_eq!(texts("A2"), vec!["Red", "Green", "Blue"]);
    assert_eq!(texts("B3"), vec!["North", "South", "East"]);
    assert_eq!(texts("G1"), vec!["10", "20", "30"]);
    let rule = host.validation(at(sheet, "A1")).expect("a rule");
    assert!(rule.dropdown);
    assert_eq!(
        rule.prompt,
        Some(("Colour".to_owned(), "Pick a colour".to_owned()))
    );
    assert_eq!(
        host.validation(at(sheet, "D1")).map(|r| r.style),
        Some(ErrorStyle::Warning)
    );
    assert!(host.validation(at(sheet, "J1")).is_none());

    let receipt = session.dispatch(SkinIntent::EnterCell {
        at: at(sheet, "A1"),
        text: "Purple".to_owned(),
    });
    match receipt.error {
        Some(IntentError::Validation(failure)) => {
            assert_eq!(failure.title, "Not a colour");
            assert_eq!(failure.message, "Choose Red, Green or Blue");
        }
        other => panic!("refused by the rule: {other:?}"),
    }
    assert!(
        session
            .dispatch(SkinIntent::EnterCell {
                at: at(sheet, "A1"),
                text: "Blue".to_owned(),
            })
            .accepted()
    );
    // D1's rule is a warning: the entry is taken.
    assert!(
        session
            .dispatch(SkinIntent::EnterCell {
                at: at(sheet, "D1"),
                text: "-1".to_owned(),
            })
            .accepted()
    );
}

/// A list in cells takes its items in a workbook with more formulas than a candidate calculation holds, and a macro
/// writes what no rule allows, as in Excel.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_jiaqa__a_rule_that_reads_other_cells_works_in_a_large_workbook() {
    use calc_host::value::GridArea;
    let mut session = session();
    let sheet = session.host().sheets()[0].id();
    let area = GridArea::new(at(sheet, "T1"), at(sheet, "X1000")).unwrap();
    assert!(session.dispatch(SkinIntent::Select(calc_host::Selection { active: Some(area.first()), areas: vec![area] })).accepted());
    assert!(session.dispatch(SkinIntent::EnterSelection { text: "=ROW()*2".into() }).accepted());
    let mut enter = |address: &str, text: &str| session.dispatch(SkinIntent::EnterCell { at: at(sheet, address), text: text.into() }).error;
    assert!(enter("B1", "south").is_none());
    assert!(enter("G1", "=10*2").is_none());
    for (address, text) in [("B1", "West"), ("G1", "11"), ("G1", "=5*5")] {
        match enter(address, text) {
            Some(IntentError::Validation(failure)) => assert!(!failure.title.contains("unavailable"), "{address} {text}: {failure}"),
            other => panic!("{address} {text}: {other:?}"),
        }
    }
    // The cell shows the first of the values that the formula gives.
    assert!(enter("G1", "={10;7}*2").is_none());
    assert!(enter("G1", "=5").is_some());
    match enter("G2", "={7;10}*2") {
        Some(IntentError::Validation(failure)) => assert!(!failure.title.contains("unavailable"), "{failure}"),
        other => panic!("{other:?}"),
    }
    // The list itself depends on the entry, which a candidate this large does not calculate.
    assert!(enter("K1", "=B1").is_none());
    match enter("B1", "West") {
        Some(IntentError::Validation(failure)) => assert!(failure.title.contains("unavailable"), "{failure}"),
        other => panic!("{other:?}"),
    }
}

/// A typed formula is checked by the value that its cell will show. C1 takes whole numbers from 1 to 10, on row 1 beside the
/// first of the three numbers.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_entered_formula_is_checked_by_the_value_it_will_show() {
    let mut session = session();
    let [sheet, lists] = [0, 1].map(|tab| session.host().sheets()[tab].id());
    let settle = |session: &mut HostSession| while session.has_pending_calculation() {
        session.advance_calculation();
    };
    let name = calc_host::NameEdit { id: None, version: None, scope: calc_host::NameScope::Workbook, name: "Lot".into(), formula: Some("=Lists!$B$1:$B$3".into()) };
    assert!(session.dispatch(SkinIntent::Command(calc_host::WorkbookCommand::Name(name))).accepted());
    // The first number alone and all three fall on different sides of the limit.
    for (lots, all) in [([20, -15, 0], true), ([5, 5, 5], false)] {
        for (row, lot) in (1..).zip(lots) {
            assert!(session.dispatch(SkinIntent::EnterCell { at: CellKey::new(lists, row, 2).unwrap(), text: lot.to_string() }).accepted());
        }
        settle(&mut session);
        for (formula, allowed) in [
            ("=SUM(Lists!B1:B3+1)", all),
            ("=SUM(Lot+1)", all),
            ("=SUM(IF(Lot>-99,Lot+1))", all),
            ("=SUMPRODUCT(Lot+1)", all),
            ("=SUM(@Lists!B1:B3+1)", !all),
            // Of several numbers the first, which C1 will show.
            ("=Lists!B1:B3+1", !all),
        ] {
            let host = session.host();
            let input = interpret_entry_in(formula, Some(&host.entry_environment())).unwrap();
            let told = host.check_entry(at(sheet, "C1"), input.as_ref());
            assert_eq!(told.is_ok(), allowed, "{formula} of {lots:?}: {told:?}");
            let taken = session.dispatch(SkinIntent::EnterCell { at: at(sheet, "C1"), text: formula.into() }).accepted();
            assert_eq!(taken, allowed, "{formula} of {lots:?}");
            settle(&mut session);
            assert!(session.dispatch(SkinIntent::EnterCell { at: at(sheet, "C1"), text: "5".into() }).accepted());
        }
        // Ctrl+Shift+Enter in the one cell.
        let array = session.prepare_legacy_array(calc_host::value::GridArea::cell(at(sheet, "C1")), "=SUM(Lot+1)");
        assert_eq!(array.is_ok(), all, "{lots:?}");
    }
}

/// Each cell of an array formula is checked by its own value. C1:C3 take whole numbers from 1 to 10.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn each_cell_of_an_array_formula_is_checked_by_its_own_value() {
    let mut session = session();
    let [sheet, lists] = [0, 1].map(|tab| session.host().sheets()[tab].id());
    let area = calc_host::value::GridArea::new(at(sheet, "C1"), at(sheet, "C3")).unwrap();
    // The numbers stand in other rows than the cells that show them.
    for (lots, allowed) in [([5, 6, 7], true), ([5, 6, 70], false), ([50, 6, 7], false)] {
        for (row, lot) in (11..).zip(lots) {
            assert!(session.dispatch(SkinIntent::EnterCell { at: CellKey::new(lists, row, 2).unwrap(), text: lot.to_string() }).accepted());
        }
        while session.has_pending_calculation() {
            session.advance_calculation();
        }
        for formula in ["=Lists!B11:B13", "=Lists!B11:B13+1"] {
            let told = session.prepare_legacy_array(area, formula);
            assert_eq!(told.is_ok(), allowed, "{formula} of {lots:?}: {told:?}");
        }
        // The third cell shows #N/A.
        assert!(session.prepare_legacy_array(area, "=Lists!B12:B13").is_err());
    }
}
