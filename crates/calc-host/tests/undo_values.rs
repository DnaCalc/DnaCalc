//! Undo, Redo and a macro's restore put back the values as well as the cells: no number of one formula stands under
//! another, and nothing that was rounded for good comes back unrounded. What the workbook fuzzer can also reach is
//! kept beside this in `tools/workbook-cases/cases`.
#![allow(non_snake_case)]

use calc_doc_model::{AxisChange, AxisEdit, DataTable, DataTableInputs};
use calc_host::*;
use calc_value::{CellKey, ExcelText, GridArea, ReferenceLike, SheetId};
use std::sync::Arc;

fn at(sheet: SheetId, cell: &str) -> CellKey {
    let column = cell.bytes().next().unwrap() - b'A' + 1;
    CellKey::new(sheet, cell[1..].parse().unwrap(), column.into()).unwrap()
}

fn area(sheet: SheetId, first: &str, last: &str) -> GridArea {
    GridArea::new(at(sheet, first), at(sheet, last)).unwrap()
}

fn open(bytes: Vec<u8>) -> HostSession {
    HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default()).unwrap()
}

fn first(book: &HostSession) -> SheetId {
    book.host().sheets()[0].id()
}

fn send(book: &mut HostSession, intent: SkinIntent) {
    let done = book.dispatch(intent);
    assert!(done.accepted(), "{:?}", done.error);
}

fn enter(book: &mut HostSession, cell: &str, text: &str) {
    let at = at(first(book), cell);
    send(book, SkinIntent::EnterCell { at, text: text.into() });
}

fn start(cells: &[(&str, &str)]) -> (HostSession, SheetId) {
    let mut book = open(blank_package());
    for (cell, text) in cells {
        enter(&mut book, cell, text);
    }
    let sheet = first(&book);
    (book, sheet)
}

fn manual(book: &mut HostSession) {
    send(book, SkinIntent::SetCalcMode(CalcMode::Manual));
}

fn text(book: &HostSession, cell: &str) -> String {
    calc_host::search::entry_text(book.host().model().cell(at(first(book), cell)))
}

/// The number that `cell` shows, or `None` where it shows no number.
fn number(book: &HostSession, cell: &str) -> Option<f64> {
    let page = project(book.host(), &ProjectionRequest { cells: vec![at(first(book), cell)] }).unwrap();
    match page.cells()[0].value().shown()?.core() {
        calc_value::CoreValue::Number(number) => Some(*number),
        _ => None,
    }
}

/// The text and the number of a cell.
fn shows(book: &HostSession, cell: &str) -> (String, Option<f64>) {
    (text(book, cell), number(book, cell))
}

fn is(text: &str, number: f64) -> (String, Option<f64>) {
    (text.to_owned(), Some(number))
}

fn whole_numbers(sheet: SheetId, cell: &str) -> SkinIntent {
    SkinIntent::Command(WorkbookCommand::FormatCells {
        areas: vec![GridArea::cell(at(sheet, cell))],
        patch: FormatPatch { number_format: Some("0".into()), ..Default::default() },
    })
}

fn merge(sheet: SheetId, first: &str, last: &str) -> SkinIntent {
    SkinIntent::Command(WorkbookCommand::MergeCells { areas: vec![area(sheet, first, last)], across: false })
}

fn restore(book: &mut HostSession) {
    let id = book.skin_entry_for_restore(false).unwrap().id;
    send(book, SkinIntent::RestoreMacroCheckpoint(id));
}

fn entry(book: &HostSession) -> calc_session_types::HistoryEntry {
    use calc_session_types::*;
    HistoryEntry {
        id: EntryId(0),
        at: book.host().skin_stamp(),
        label: "Unit".into(),
        origin: Origin::Agent { agent: "Agent".into(), proposal: "1".into() },
        kind: ChangeKind::Model,
        targets: vec![],
        cells_touched: 1,
        reversibility: Reversibility::Reversible,
        group: Some("group".into()),
        proposal_unit: None,
        unreviewed: false,
    }
}

fn unit(book: &HostSession, edit: CellEdit) -> SkinEditUnit {
    SkinEditUnit { edits: vec![edit], history: entry(book), coordinates: None, selection: None }
}

fn typed(sheet: SheetId, cell: &str, text: &str) -> CellEdit {
    CellEdit::Set { at: at(sheet, cell), input: interpret_entry(text).unwrap().unwrap() }
}

/// What reads a held range, and a calculation that has still to finish, follow cells back when the cut is undone.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_v3ikr_59__an_undone_cut_takes_held_ranges_and_an_unfinished_calculation_back() {
    let (mut book, _) = start(&[("A1", "=D1"), ("A2", "=D1+1"), ("D1", "1")]);
    let mut saved = Vec::new();
    book.save(&SavePolicy::default(), &mut saved).unwrap();
    let mut book = open(saved);
    let sheet = first(&book);
    send(&mut book, SkinIntent::Recalculate);
    manual(&mut book);
    enter(&mut book, "D1", "10");
    let held = book.host().reference_view().retain(&ReferenceLike::cell(at(sheet, "A1"))).unwrap();
    let place = |book: &HostSession| book.host().reference_view().resolve(&held).unwrap().areas()[0].first();
    let range = area(sheet, "A1", "A2");
    book.set_calculation_budget(WorkBudget::evaluations(1));
    send(&mut book, SkinIntent::CalculateRange { areas: vec![range] });
    assert!(book.has_pending_calculation());
    send(&mut book, SkinIntent::Copy { from: range, to: area(sheet, "B1", "B1"), cut: true });
    assert_eq!(place(&book), at(sheet, "B1"));
    send(&mut book, SkinIntent::Undo);
    assert_eq!(place(&book), at(sheet, "A1"));
    while book.has_pending_calculation() {
        book.advance_calculation();
    }
    assert_eq!((number(&book, "A1"), number(&book, "A2")), (Some(10.), Some(11.)));
}

/// An entry in a sheet whose rows are hidden to the end lists its row; the two undone, the file is as it was.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_v3ikr_59__undo_leaves_no_hidden_row_in_the_file() {
    let (mut book, sheet) = start(&[]);
    let file = |book: &mut HostSession| {
        let mut saved = Vec::new();
        book.save(&SavePolicy::default(), &mut saved).unwrap();
        saved
    };
    let empty = file(&mut book);
    send(&mut book, SkinIntent::Command(WorkbookCommand::AxisFormat {
        sheet, rows: true, first: 6, count: 1_048_577 - 6, size_bits: None, hidden: Some(true),
    }));
    let hidden = file(&mut book);
    enter(&mut book, "A7", "5");
    send(&mut book, SkinIntent::Undo);
    assert!(file(&mut book) == hidden);
    send(&mut book, SkinIntent::Undo);
    assert!(!book.host().sheet_geometry(sheet).unwrap().row_hidden(7));
    assert!(file(&mut book) == empty);
}

/// "Set precision as displayed" rounds constants for good: neither Undo nor Redo of a step before it brings the
/// digits back.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_v3ikr_59__what_precision_as_displayed_rounded_stays_rounded() {
    let begin = || {
        let (mut book, sheet) = start(&[("A1", "1.7"), ("B1", "=A1*10")]);
        send(&mut book, whole_numbers(sheet, "A1"));
        (book, sheet)
    };
    for kind in ["rows", "merge", "entry", "macro"] {
        let (mut book, sheet) = begin();
        match kind {
            "rows" => send(&mut book, SkinIntent::EditAxis(AxisEdit::new(sheet, Axis::Rows, AxisChange::Insert, 3, 1).unwrap())),
            "merge" => send(&mut book, merge(sheet, "C1", "D1")),
            "entry" => enter(&mut book, "C1", "5"),
            _ => book.with_macro_history("1".into(), "Go", |book| enter(book, "C1", "5")),
        }
        send(&mut book, SkinIntent::SetDisplayedPrecision);
        if kind == "macro" { restore(&mut book) } else { send(&mut book, SkinIntent::Undo) }
        assert_eq!((shows(&book, "A1"), number(&book, "B1")), (is("2", 2.), Some(20.)), "{kind}");
    }
    // Redo of an entry that was rounded, once the setting is off again.
    let (mut book, sheet) = start(&[("B1", "=A1*10")]);
    send(&mut book, whole_numbers(sheet, "A1"));
    send(&mut book, SkinIntent::SetDisplayedPrecision);
    enter(&mut book, "A1", "1.7");
    assert_eq!(shows(&book, "A1"), is("2", 2.));
    send(&mut book, SkinIntent::Undo);
    send(&mut book, SkinIntent::SetFullPrecision);
    send(&mut book, SkinIntent::Redo);
    assert_eq!((shows(&book, "A1"), number(&book, "B1")), (is("2", 2.), Some(20.)));
}

/// Each unit of a group is undone by itself, to what the one before it left: its rounding and its value.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_v3ikr_59__units_of_a_group_are_undone_one_by_one() {
    let (mut book, sheet) = start(&[("B1", "=A1*10")]);
    send(&mut book, whole_numbers(sheet, "A1"));
    send(&mut book, SkinIntent::SetDisplayedPrecision);
    let merged = CellEdit::Merges { sheet, areas: vec![area(sheet, "C1", "D1")] };
    let units = vec![unit(&book, typed(sheet, "A1", "1.7")), unit(&book, merged)];
    assert!(book.dispatch_skin_group(units, vec![]).accepted());
    send(&mut book, SkinIntent::Undo);
    assert_eq!((shows(&book, "A1"), number(&book, "B1")), (is("2", 2.), Some(20.)));

    for by_hand in [false, true] {
        let (mut book, sheet) = start(&[("A1", "=1")]);
        if by_hand {
            manual(&mut book);
        }
        let units = vec![unit(&book, typed(sheet, "A1", "=2")), unit(&book, typed(sheet, "A1", "=3"))];
        assert!(book.dispatch_skin_group(units, vec![]).accepted());
        assert_eq!(shows(&book, "A1"), is("=3", 3.), "manual: {by_hand}");
        for (intent, text, value) in [
            (SkinIntent::Undo, "=2", 2.),
            (SkinIntent::Undo, "=1", 1.),
            (SkinIntent::Redo, "=2", 2.),
            (SkinIntent::Redo, "=3", 3.),
        ] {
            send(&mut book, intent);
            assert_eq!(shows(&book, "A1"), is(text, value), "manual: {by_hand}");
        }
    }
}

/// A macro or an add-in's command that changes the calculation mode on its way is put back with its values.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_v3ikr_59__a_macro_that_changes_the_calculation_mode_is_put_back() {
    for (addin, back) in [(false, false), (false, true), (true, false)] {
        let (mut book, _) = start(&[("A1", "=7")]);
        manual(&mut book);
        let run = |book: &mut HostSession| {
            send(book, SkinIntent::SetCalcMode(CalcMode::Automatic));
            enter(book, "A1", "=99");
            if back {
                manual(book);
            }
        };
        if addin {
            book.with_addin_history("Command", run);
        } else {
            book.with_macro_history("1".into(), "Run", run);
        }
        restore(&mut book);
        assert_eq!((book.calc_mode(), shows(&book, "A1")), (CalcMode::Manual, is("=7", 7.)));
        enter(&mut book, "B1", "=A1+1");
        assert_eq!(number(&book, "B1"), Some(8.));
    }
}

/// A paste under a table's last row first moves the cells below down; one Undo takes both back.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_v3ikr_59__a_paste_that_made_room_under_a_table_is_undone_whole() {
    for by_hand in [false, true] {
        let (mut book, sheet) = start(&[("A1", "Key"), ("B1", "Price"), ("A2", "X"), ("B2", "=3+4"), ("A3", "below")]);
        let revision = book.host().revision().get();
        let change = TableChange::Create { area: area(sheet, "A1", "B2"), name: "Sales".into() };
        send(&mut book, SkinIntent::Command(WorkbookCommand::Table { revision, change }));
        if by_hand {
            manual(&mut book);
        }
        let (prior, to, made) = (book.before_paste(), area(sheet, "A2", "B3"), entry(&book));
        let room = book.make_room_under_table(to, &made).unwrap();
        assert_eq!(room, 1);
        let rows = vec![vec!["Y".into(), "=99".into()], vec!["Z".into(), "6".into()]];
        let paste = prepare_paste(book.host(), PasteSource::External(rows), to, PasteMode::All).unwrap();
        assert!(book.dispatch_skin_paste(paste, made).accepted());
        book.join_room(room, &prior);
        let pasted = |book: &HostSession| {
            assert_eq!((number(book, "B2"), number(book, "B3"), text(book, "A4")), (Some(99.), Some(6.), "below".into()));
        };
        pasted(&book);
        send(&mut book, SkinIntent::Undo);
        assert_eq!((shows(&book, "B2"), text(&book, "A3")), (is("=3+4", 7.), "below".into()), "manual: {by_hand}");
        send(&mut book, SkinIntent::Redo);
        pasted(&book);
    }
}

/// A batch that writes a cell and then puts an array or a data table over it can be undone (dc-rprcp).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_v3ikr_59__a_batch_with_an_array_over_its_own_entry_is_undone() {
    for table in [false, true] {
        for before in [None, Some(6.)] {
            let (mut book, sheet) = start(&[("A2", "1"), ("A3", "2"), ("B1", "=D1*2")]);
            if before.is_some() {
                enter(&mut book, "B2", "6");
            }
            let over = if table {
                CellEdit::SetDataTable(DataTable::new(area(sheet, "B2", "B3"), DataTableInputs::Column(at(sheet, "D1"))).unwrap())
            } else {
                CellEdit::SetArray {
                    array: ArrayFormula::new(area(sheet, "B2", "B3"), ArrayKind::Legacy),
                    formula: FormulaText::new(ExcelText::from_interop_assignment("A2:A3*2")).unwrap(),
                }
            };
            send(&mut book, SkinIntent::Edit { edits: vec![typed(sheet, "B2", "9"), over] });
            assert_eq!((number(&book, "B2"), number(&book, "B3")), (Some(2.), Some(4.)));
            send(&mut book, SkinIntent::Undo);
            assert_eq!((number(&book, "B2"), text(&book, "B3")), (before, String::new()), "table: {table}");
        }
    }
}

/// The model and the engine tell the same size of a spill after an entry in it is undone.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_v3ikr_59__a_spill_has_one_size_after_undo() {
    let (mut book, _) = start(&[("A1", "=SEQUENCE(2)")]);
    let mut saved = Vec::new();
    book.save(&SavePolicy::default(), &mut saved).unwrap();
    let mut book = open(saved);
    let sheet = first(&book);
    send(&mut book, SkinIntent::Recalculate);
    enter(&mut book, "A2", "=SEQUENCE(2)");
    send(&mut book, SkinIntent::Undo);
    for cell in ["A1", "A2"] {
        assert_eq!(current_array(book.host(), at(sheet, cell)), Some(area(sheet, "A1", "A2")), "{cell}");
    }
}
