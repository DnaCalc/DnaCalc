//! Calculated items of PivotTables against workbooks that Excel 16.0.20729 saved (`fixtures/pivot/calculated-items`,
//! dc-2y7n7). `calc-host-vba/tests/pivot_answers.rs` compares every step between them.

// Case names are fixed identities of the form `<bead>__<case>`.
#![allow(non_snake_case)]

use super::pivot_filters::cell;
use super::pivot_m5::saved;
use calc_doc_model::pivot::PivotTable;
use calc_host::value::{CellKey, SheetId};
use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, PackageRead, PivotCalculatedField, SkinIntent, WorkbookCommand};
use std::sync::Arc;

macro_rules! files {
    ($($name:literal),* $(,)?) => { &[$(($name, include_bytes!(concat!("fixtures/pivot/calculated-items/", $name, ".xlsx")).as_slice())),*] };
}

const FILES: &[(&str, &[u8])] = files![
    "add-a-number",
    "add-added",
    "add-deleted",
    "add-functions",
    "add-hidden",
    "add-item-by-distance",
    "add-item-it-uses-hidden",
    "add-other-formula",
    "add-other-name",
    "cross-rows-first",
    "cross2-a-calculated-field-too",
    "cross2-columns-first",
    "inner-also-in-the-outer-field",
    "inner-count",
    "inner-in-the-inner-field",
    "inner-max",
    "inner-percent-of-total",
    "inner-tabular",
    "lists-ListFormulas",
    "pages-ShowPages",
    "with-an-item-leaves-the-data",
    "with-back",
    "with-by-hand",
    "with-label-filter",
    "with-off-the-table",
    "with-refresh-with-other-numbers",
    "with-sorted-by-value",
    "with-sorted-down",
    "with-to-the-columns",
    "with-value-filter",
];

fn open(bytes: &[u8]) -> HostSession {
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(bytes.to_vec()));
    HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap()
}

fn file(name: &str) -> HostSession {
    open(FILES.iter().find(|(own, _)| *own == name).unwrap().1)
}

fn tables(book: &HostSession) -> Vec<PivotTable> {
    book.host().model().definitions().pivots().tables().cloned().collect()
}

/// The cells that have something, with their addresses.
fn cells(book: &HostSession, sheet: SheetId) -> Vec<(String, String)> {
    (1..=40).flat_map(|row| (1..=10u32).map(move |column| (row, column))).filter_map(|(row, column)| {
        let text = cell(book, CellKey::new(sheet, row, column).unwrap());
        (!text.is_empty()).then(|| (format!("{}{row}", char::from(b'A' + column as u8 - 1)), text))
    }).collect()
}

fn edit(book: &mut HostSession, edits: Vec<calc_host::CellEdit>) {
    let answer = book.dispatch(SkinIntent::Edit { edits });
    assert!(answer.accepted(), "{answer:?}");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_2y7n7__workbooks_with_calculated_items_stay_the_same_when_refreshed_and_saved() {
    let mut wrong = Vec::new();
    for (name, bytes) in FILES {
        let mut book = open(bytes);
        let before = tables(&book);
        let excel: Vec<_> = before.iter().map(|table| cells(&book, table.area.sheet())).collect();
        for table in &before {
            let revision = book.host().revision().get();
            let answer = book.dispatch(SkinIntent::Command(WorkbookCommand::PivotRefresh { sheet: table.area.sheet(), revision, part: table.part.clone() }));
            if !answer.accepted() {
                wrong.push(format!("{name}: {:?}", answer.error));
            }
        }
        let again = open(&saved(&mut book));
        for (what, book) in [("refreshed", &book), ("saved", &again)] {
            for ((old, now), excel) in before.iter().zip(tables(book)).zip(&excel) {
                let ours = cells(book, now.area.sheet());
                if ours != *excel {
                    wrong.push(format!("{name}, {what}\n  Excel {excel:?}\n  ours  {ours:?}"));
                }
                if (now.area, &now.row_items, &now.col_items) != (old.area, &old.row_items, &old.col_items) {
                    wrong.push(format!("{name}, {what}: lines\n  Excel {:?} {:?} {:?}\n  ours  {:?} {:?} {:?}", old.area, old.row_items, old.col_items, now.area, now.row_items, now.col_items));
                }
                for (field, (old, now)) in old.fields.iter().zip(&now.fields).enumerate() {
                    if old.items != now.items {
                        wrong.push(format!("{name}, {what}: items of field {field}\n  Excel {:?}\n  ours  {:?}", old.items, now.items));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} differ\n{}", wrong.len(), wrong.join("\n"));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_2y7n7__the_windows_for_calculated_items_add_change_delete_and_order_them() {
    let mut book = file("cross-rows-first");
    let table = |book: &HostSession| tables(book).remove(0);
    let first = table(&book);
    let sheet = first.area.sheet();
    let label = cells(&book, sheet).into_iter().find(|(_, text)| text == "Share").unwrap().0;
    let at = CellKey::new(sheet, label[1..].parse().unwrap(), u32::from(label.as_bytes()[0] - b'A') + 1).unwrap();
    let read = |book: &HostSession| calc_host::pivot_item_formulas(book.host(), at).unwrap().unwrap();
    let names = |held: &calc_host::PivotItemFormulas| held.items.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>().join(" ");
    let held = read(&book);
    assert_eq!((held.field, names(&held).as_str()), (Some(0), "East North South West Share"));
    assert_eq!(held.items[4].1.as_deref(), Some("East/West"));
    assert_eq!(held.order, [("Share".to_owned(), "East/West".to_owned()), ("Half".to_owned(), "Q1+Q2".to_owned())]);
    // A cell of the values is on no field.
    let value = CellKey::new(sheet, first.area.last().row(), first.area.last().column()).unwrap();
    assert_eq!(calc_host::pivot_item_formulas(book.host(), value).unwrap().unwrap().field, None);

    // The other order gives Excel's other answer for the cell where both meet.
    let rows_first = cells(&book, sheet);
    let edits = calc_host::prepare_pivot_solve_order(book.host(), &first, &[1, 0]).unwrap();
    edit(&mut book, edits);
    let columns_first = file("cross2-columns-first");
    assert_eq!(cells(&book, sheet), cells(&columns_first, tables(&columns_first)[0].area.sheet()));
    assert_ne!(cells(&book, sheet), rows_first);

    let own = |name: &str, formula: Option<&str>| PivotCalculatedField { name: name.into(), formula: formula.map(str::to_owned) };
    let edits = calc_host::prepare_pivot_calculated_items(book.host(), &table(&book), 0, &[own("Both", Some("=East+West")), own("Share", Some("=East-West"))]).unwrap();
    edit(&mut book, edits);
    let held = read(&book);
    assert_eq!(names(&held), "East North South West Share Both");
    assert_eq!((held.items[4].1.as_deref(), held.items[5].1.as_deref()), (Some("East-West"), Some("East+West")));
    let edits = calc_host::prepare_pivot_calculated_items(book.host(), &table(&book), 0, &[own("Share", None)]).unwrap();
    edit(&mut book, edits);
    let edits = calc_host::prepare_pivot_solve_order(book.host(), &table(&book), &[1]).unwrap();
    edit(&mut book, edits);
    let held = read(&book);
    assert_eq!((names(&held).as_str(), held.order), ("East North South West Both", vec![("Both".to_owned(), "East+West".to_owned())]));
    // Excel's own words for a formula that names no item.
    let refused = calc_host::prepare_pivot_calculated_items(book.host(), &table(&book), 0, &[own("Bad", Some("=Nowhere*2"))]).unwrap_err();
    assert!(!refused.contains("dc-"), "{refused}");
}
