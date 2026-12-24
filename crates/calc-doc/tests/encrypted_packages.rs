//! Workbooks saved with a password to open (MS-OFFCRYPTO agile and standard encryption): they open with the
//! password, and what is saved needs it again.

use calc_doc::model::value::{CellKey, IdAllocator, SheetId};
use calc_doc::model::{CellInput, FiniteNumber, OpBatch, WorkbookOp};
use calc_doc::{MemorySource, OpenError, OpenPolicy, OpenedDocument, SavePolicy};
use std::sync::Arc;

const PASSWORD: &str = "p\u{e4}ssw\u{f6}rd";
const AGILE: &[u8] = include_bytes!("fixtures/encrypted/agile.xlsx");
const VELVET: &[u8] = include_bytes!("fixtures/encrypted/velvet.xlsx");
const STANDARD_128: &[u8] = include_bytes!("fixtures/encrypted/standard-128.xlsx");
const STANDARD_256: &[u8] = include_bytes!("fixtures/encrypted/standard-256.xlsx");

fn open(bytes: &[u8], password: Option<&str>) -> Result<OpenedDocument, OpenError> {
    let source = MemorySource::new(bytes.to_vec());
    let source = match password {
        Some(password) => source.with_password(password),
        None => source,
    };
    calc_doc::open(Arc::new(source), &OpenPolicy::default())
}

/// A1 and B1, as text.
fn cells(document: &OpenedDocument) -> String {
    let mut ids: IdAllocator<SheetId> = IdAllocator::new();
    let loaded = calc_doc::load(document, &mut ids).expect("loads");
    let sheet = loaded.model().sheets()[0].id();
    let cell = |column| format!("{:?}", loaded.model().cell(CellKey::new(sheet, 1, column).unwrap()));
    format!("{} {}", cell(1), cell(2))
}

/// "classified", as [`cells`] shows it.
const B1: &str = "[99, 108, 97, 115, 115, 105, 102, 105, 101, 100]";

fn saved(document: &OpenedDocument) -> Vec<u8> {
    let plan = calc_doc::prepare_save(&document.snapshot(), &SavePolicy::default()).unwrap();
    let mut out: Vec<u8> = Vec::new();
    let receipt = calc_doc::write(plan, &mut out).unwrap();
    assert_eq!(receipt.bytes_written, out.len() as u64);
    out
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn encrypted_workbooks_open_with_their_password_only() {
    for (name, bytes) in [("agile", AGILE), ("standard 128", STANDARD_128), ("standard 256", STANDARD_256)] {
        let shown = cells(&open(bytes, Some(PASSWORD)).unwrap());
        assert!(shown.contains("42.5") && shown.contains(B1), "{name}: {shown}");
        assert_eq!(open(bytes, None).err(), Some(OpenError::PasswordRequired), "{name}");
        assert_eq!(open(bytes, Some("password")).err(), Some(OpenError::WrongPassword), "{name}");
    }
    // A workbook that Excel opens without asking.
    assert!(cells(&open(VELVET, None).unwrap()).contains(B1));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_save_is_encrypted_again_with_the_same_password() {
    for bytes in [AGILE, STANDARD_128] {
        let first = saved(&open(bytes, Some(PASSWORD)).unwrap());
        assert!(first.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]), "a compound file, not a readable package");
        assert_eq!(open(&first, None).err(), Some(OpenError::PasswordRequired));
        assert_eq!(open(&first, Some("password")).err(), Some(OpenError::WrongPassword));
        let again = open(&first, Some(PASSWORD)).unwrap();
        assert!(cells(&again).contains(B1));
        // The next save has another key, so equal parts of the two files don't show as equal bytes.
        let second = saved(&again);
        let info = |file: &[u8]| {
            let at = file.windows(11).position(|w| w == b"<encryption").expect("the description");
            file[at..at + 1200].to_vec()
        };
        assert_ne!(info(&first), info(&second));
        assert!(cells(&open(&second, Some(PASSWORD)).unwrap()).contains(B1));
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_edited_encrypted_workbook_keeps_its_password() {
    let document = open(AGILE, Some(PASSWORD)).unwrap();
    let mut ids: IdAllocator<SheetId> = IdAllocator::new();
    let loaded = calc_doc::load(&document, &mut ids).unwrap();
    let at = CellKey::new(loaded.model().sheets()[0].id(), 3, 1).unwrap();
    let input = CellInput::Number(FiniteNumber::new(7.25).unwrap());
    let edited = calc_doc::prepare_edit(
        loaded.model(),
        &OpBatch { base: loaded.model().revision(), operations: vec![WorkbookOp::SetCell { at, input }] },
    )
    .unwrap();
    let plan = calc_doc::prepare_save(&loaded.snapshot(edited.model()), &SavePolicy::default()).unwrap();
    let mut out: Vec<u8> = Vec::new();
    calc_doc::write(plan, &mut out).unwrap();
    assert_eq!(open(&out, None).err(), Some(OpenError::PasswordRequired));
    let again = open(&out, Some(PASSWORD)).unwrap();
    let sheet = String::from_utf8(again.package().read_part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    assert!(sheet.contains("7.25"), "{sheet}");
}
