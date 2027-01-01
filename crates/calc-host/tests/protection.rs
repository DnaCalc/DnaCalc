//! dc-7z17s: protecting sheets and the workbook's structure from the session, as the Review dialogs and the object
//! model do. A password is kept as a hash only.
#![allow(non_snake_case)]

use calc_host::value::SheetId;
use calc_host::{
    HostOptions, HostSession, MemorySource, OpenPolicy, ProtectSheet, ProtectionRefusal, SavePolicy, SheetChange,
    SkinIntent, WorkbookCommand,
};
use std::sync::Arc;

fn open(bytes: Vec<u8>) -> HostSession {
    HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default()).unwrap()
}

fn saved(book: &mut HostSession) -> Vec<u8> {
    let mut bytes = Vec::new();
    book.save(&SavePolicy::default(), &mut bytes).unwrap();
    bytes
}

fn part(bytes: &[u8], name: &str) -> String {
    let xml = std::cell::RefCell::new(String::new());
    crate::round_trip::package_with_part_from(bytes, name, |held| {
        xml.replace(held.to_owned());
        held.to_owned()
    });
    xml.into_inner()
}

fn first(book: &HostSession) -> SheetId {
    book.host().sheets()[0].id()
}

fn structure(book: &mut HostSession, sheet: Option<SheetId>, change: SheetChange) -> bool {
    book.dispatch(SkinIntent::Command(WorkbookCommand::Sheet { sheet, change })).accepted()
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_7z17s__a_protected_structure_survives_a_save_and_opens_with_its_password() {
    let mut book = open(calc_doc::blank_package_for_sheets(&["One", "Two"]).unwrap());
    let sheet = first(&book);
    assert!(book.host().book_protection().is_none());
    book.protect_workbook(Some("Open Sesame"), Some(true)).unwrap();
    assert!(!structure(&mut book, None, SheetChange::Add { name: "Three".into() }));
    assert!(!structure(&mut book, Some(sheet), SheetChange::Rename { name: "Other".into() }));
    assert_eq!(book.history_depth(), (0, 0));

    let bytes = saved(&mut book);
    let xml = part(&bytes, "xl/workbook.xml");
    assert!(xml.contains("<workbookProtection workbookAlgorithmName=\"SHA-512\""), "{xml}");
    assert!(xml.contains("workbookSpinCount=\"100000\" lockStructure=\"1\"/>"), "{xml}");
    assert!(xml.find("workbookProtection") < xml.find("<sheets"), "{xml}");
    assert!(!String::from_utf8_lossy(&bytes).contains("Sesame"));

    let mut again = open(bytes);
    let sheet = first(&again);
    assert!(again.host().structure_protected());
    for (given, refusal) in [
        (None, ProtectionRefusal::PasswordNeeded),
        (Some("open sesame"), ProtectionRefusal::WrongPassword),
        (Some(""), ProtectionRefusal::WrongPassword),
    ] {
        assert_eq!(again.unprotect_workbook(given), Err(refusal));
        assert!(again.host().structure_protected());
    }
    again.unprotect_workbook(Some("Open Sesame")).unwrap();
    assert!(structure(&mut again, Some(sheet), SheetChange::Rename { name: "Other".into() }));
    let bytes = saved(&mut again);
    assert!(!part(&bytes, "xl/workbook.xml").contains("workbookProtection"));
    assert!(!open(bytes).host().structure_protected());
}

/// The same password gives another salt and hash in each workbook, so a file does not tell which others share it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_7z17s__a_sheet_password_is_salted_and_its_options_are_saved() {
    let mut book = open(calc_doc::blank_package_for_sheets(&["One", "Two"]).unwrap());
    let sheets: Vec<_> = book.host().sheets().iter().map(|sheet| sheet.id()).collect();
    let mut allow = [false; 11];
    allow[0] = true;
    let protect = ProtectSheet {
        password: Some("abc".into()), contents: true, objects: true, scenarios: true, allow, no_select: [true, false],
        ..Default::default()
    };
    for &sheet in &sheets {
        book.protect_sheet(sheet, &protect).unwrap();
    }
    let again = open(saved(&mut book));
    let file = |index: usize| again.host().loaded().sheet(again.host().sheets()[index].id()).unwrap().protection().cloned().unwrap();
    assert_eq!((file(0).allow, file(0).no_select), (allow, [true, false]));
    assert_ne!(file(0).password.salt, file(1).password.salt);
    assert_ne!(file(0).password.hash, file(1).password.hash);
    assert_eq!(file(1).password.matches("abc"), Ok(true));
    assert_eq!(file(1).password.matches("Abc"), Ok(false));

    assert_eq!(book.unprotect_sheet(sheets[0], None), Err(ProtectionRefusal::PasswordNeeded));
    assert_eq!(book.unprotect_sheet(sheets[0], Some("x")), Err(ProtectionRefusal::WrongPassword));
    assert!(book.host().sheet_protection(sheets[0]).is_some());
    book.unprotect_sheet(sheets[0], Some("abc")).unwrap();
    assert!(book.host().sheet_protection(sheets[0]).is_none());
}

/// The hashes Excel saved for its passwords (docs/research/protection-2026-12-22/saved.tsv).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_7z17s__excels_own_workbook_protection_opens_with_its_password() {
    let table = include_str!("../../../docs/research/protection-2026-12-22/saved.tsv");
    let element = |file: &str| {
        table.lines().map(|line| line.split('\t').collect::<Vec<_>>()).find(|row| row[0] == file).unwrap()[1].to_owned()
    };
    for (file, password) in [("book-password.xlsx", "abc"), ("book-number.xlsx", "123"), ("book-none.xlsx", "")] {
        let bytes = calc_doc::blank_package_for_sheets(&["One"]).unwrap();
        let bytes = crate::round_trip::package_with_part_from(&bytes, "xl/workbook.xml", |xml| {
            xml.replace("<sheets>", &format!("{}<sheets>", element(file)))
        });
        let mut book = open(bytes);
        assert!(book.host().structure_protected(), "{file}");
        if !password.is_empty() {
            assert_eq!(book.unprotect_workbook(Some("x")), Err(ProtectionRefusal::WrongPassword), "{file}");
        }
        book.unprotect_workbook(Some(password)).unwrap();
        assert!(!book.host().structure_protected(), "{file}");
    }
}

/// undo.json: Protect Sheet empties both lists, a protected structure leaves them.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_7z17s__protecting_a_sheet_ends_undo_and_protecting_the_book_does_not() {
    let mut book = open(calc_doc::blank_package_for_sheets(&["One"]).unwrap());
    let sheet = first(&book);
    let key = |row| calc_host::value::CellKey::new(sheet, row, 1).unwrap();
    for row in 1..=3 {
        assert!(book.dispatch(SkinIntent::EnterCell { at: key(row), text: row.to_string() }).accepted());
    }
    assert!(book.dispatch(SkinIntent::Undo).accepted());
    assert_eq!(book.history_depth(), (2, 1));
    book.protect_workbook(None, None).unwrap();
    assert_eq!(book.history_depth(), (2, 1));
    book.protect_workbook(None, None).unwrap();
    assert!(!book.host().structure_protected(), "without Structure it switches");
    book.protect_sheet(sheet, &ProtectSheet { contents: true, ..Default::default() }).unwrap();
    assert_eq!(book.history_depth(), (0, 0));
    book.unprotect_sheet(sheet, None).unwrap();
    assert_eq!(book.history_depth(), (0, 0));
}

/// A locked cell of a protected sheet takes no entry, from a command line or a library either, and an unlocked one does.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_locked_formula_is_not_typed_over() {
    let mut book = open(calc_doc::blank_package_for_sheets(&["One"]).unwrap());
    let sheet = first(&book);
    let at = calc_host::value::CellKey::new(sheet, 1, 1).unwrap();
    let enter = |book: &mut HostSession, text: &str| book.dispatch(SkinIntent::EnterCell { at, text: text.to_owned() }).accepted();
    assert!(enter(&mut book, "=1+1"));
    book.protect_sheet(sheet, &ProtectSheet { contents: true, ..Default::default() }).unwrap();
    assert!(!enter(&mut book, "7"));
    assert!(matches!(book.host().model().cell(at), Some(calc_host::CellInput::Formula(_))));
}
