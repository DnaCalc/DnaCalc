//! Sheets as a page changes them (UI_PLAN U0.08, dc-qwlhk): the host picks the active sheet once and says so in the
//! commit's reply, a very hidden sheet stays out of reach, and what is refused changes nothing.

use calc_host::{
    HostOptions, HostSession, MemorySource, OpenPolicy, SavePolicy, SheetChange, SkinIntent, WorkbookCommand,
    blank_package,
};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::query::{self, Query};
use calc_skin::*;
use calc_skin_host::{Connection, SkinHost};
use std::cell::Cell;
use std::sync::Arc;

const BUDGET: Budget = Budget { cells: 1024, nodes: 1024, edges: 1024, bytes: 1024 * 1024, millis: 10_000 };

fn open(bytes: Vec<u8>) -> HostSession {
    HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default()).unwrap()
}

fn save(book: &mut HostSession) -> Vec<u8> {
    let mut bytes = Vec::new();
    book.save(&SavePolicy::default(), &mut bytes).unwrap();
    bytes
}

/// Data, Chart1 (a chart sheet), Notes, Away (hidden) and Secret (very hidden). Data!A1 is 5 and Notes!A1 doubles it.
fn package() -> Vec<u8> {
    let mut book = open(blank_package());
    let data = book.host().sheets()[0].id();
    let mut run = |sheet, change| {
        let receipt = book.dispatch(SkinIntent::Command(WorkbookCommand::Sheet { sheet, change }));
        assert!(receipt.accepted(), "{receipt:?}");
        book.host().sheets().last().unwrap().id()
    };
    run(Some(data), SheetChange::Rename { name: "Data".into() });
    let notes = run(None, SheetChange::Add { name: "Notes".into() });
    let away = run(None, SheetChange::Add { name: "Away".into() });
    let secret = run(None, SheetChange::Add { name: "Secret".into() });
    let chart = run(None, SheetChange::AddChart { name: "Chart1".into() });
    run(Some(chart), SheetChange::Move { position: 2 });
    run(Some(away), SheetChange::Hide);
    run(Some(secret), SheetChange::SetVisibility(calc_host::SheetVisibility::VeryHidden));
    for (sheet, text) in [(data, "5"), (notes, "=Data!A1*2")] {
        let at = calc_host::value::CellKey::new(sheet, 1, 1).unwrap();
        assert!(book.dispatch(SkinIntent::EnterCell { at, text: text.into() }).accepted());
    }
    save(&mut book)
}

/// A page on the workbook, as its carrier holds it.
struct Page {
    host: SkinHost,
    port: Connection,
    next: Cell<u64>,
    selects: Cell<u64>,
}

impl Page {
    fn open(bytes: Vec<u8>) -> Self {
        Self::greeted(bytes, Envelope::hello(1))
    }

    fn greeted(bytes: Vec<u8>, hello: Envelope) -> Self {
        let host = SkinHost::new(open(bytes));
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let welcome = port.handle(Packet { envelope: hello, bytes: None });
        assert!(matches!(welcome.envelope.message, Message::WorkbookReply(WorkbookReply::Welcome { .. })));
        let page = Self { host, port, next: Cell::new(0), selects: Cell::new(1) };
        page.selections();
        page
    }

    fn book(&self) -> Answer<WorkbookSummary> {
        query::Summary::decode(self.port.ask(query::Summary.request(), BUDGET).unwrap()).unwrap()
    }

    fn stamp(&self) -> Stamp {
        self.book().stamp
    }

    fn sheet(&self, name: &str) -> Sheet {
        self.book().body.sheets.iter().find(|entry| entry.name == name).unwrap_or_else(|| panic!("no sheet {name}")).sheet
    }

    fn name(&self, sheet: Sheet) -> String {
        self.book().body.sheets.into_iter().find(|entry| entry.sheet == sheet).expect("a sheet of the workbook").name
    }

    /// Every sheet in order: `~` marks a hidden one, `~~` a very hidden one.
    fn tabs(&self) -> String {
        self.book().body.sheets.iter().map(|entry| {
            let mark = match entry.visibility.expect("this host says which") {
                SheetVisibility::Visible => "",
                SheetVisibility::Hidden => "~",
                SheetVisibility::VeryHidden => "~~",
            };
            assert_eq!(entry.visible, mark.is_empty());
            assert_eq!(entry.can_unhide(), mark == "~");
            format!("{}{mark}", entry.name)
        }).collect::<Vec<_>>().join("|")
    }

    /// The active tab as the window holds it.
    fn active(&self) -> String {
        let sheet = self.host.with_session(SelectionCause::History, |book| {
            book.active_chart().or_else(|| book.selection().active.map(|at| at.sheet())).map(Sheet::of)
        });
        self.name(sheet.expect("an active sheet"))
    }

    /// The workbook copy the page downloads.
    fn copy(&self) -> Vec<u8> {
        let message = Message::WorkbookRequest(WorkbookRequest::SaveCopy { workbook: self.stamp().workbook });
        let reply = self.port.handle(Packet { envelope: Envelope::new(9, message), bytes: None });
        reply.bytes.unwrap_or_else(|| panic!("no copy: {:?}", reply.envelope.message))
    }

    fn history(&self) -> (usize, usize) {
        self.host.with_session(SelectionCause::History, |book| book.history_depth())
    }

    fn entry(&self, sheet: &str) -> String {
        let at = self.sheet(sheet);
        let at = Key(at.0, at.1, 1, 1);
        let entry = query::Formula { at };
        query::Formula::decode(self.port.ask(entry.request(), BUDGET).unwrap()).unwrap().body.input
    }

    /// The selection events the page is sent now.
    fn selections(&self) -> Vec<Selection> {
        let mut told = Vec::new();
        while let Some(frame) = self.port.next_frame().unwrap() {
            told.extend(frame.events.into_iter().filter_map(|event| match event {
                Event::Selection { selection, .. } => Some(selection),
                _ => None,
            }));
        }
        told
    }

    fn batch(&self, change: ModelChange) -> Batch {
        let stamp = self.stamp();
        self.next.set(self.next.get() + 1);
        Batch {
            id: self.next.get().to_string(),
            workbook: Some(stamp.workbook),
            base: Some(stamp.model),
            expects: Vec::new(),
            selection_seq: None,
            label: None,
            changes: vec![Change::Model(change)],
        }
    }

    fn send(&self, batch: Batch) -> Message {
        let message = Message::WorkbookRequest(WorkbookRequest::Commit(batch));
        self.port.handle(Packet { envelope: Envelope::new(9, message), bytes: None }).envelope.message
    }

    /// Commit and check what every sheet change owes: the reply names the stamp, the active sheet and the
    /// selection, and the frame says the same selection once or not at all.
    fn commit(&self, change: ModelChange) -> String {
        let reply = self.send(self.batch(change));
        let Message::WorkbookReply(WorkbookReply::Receipt(receipt)) = reply else { panic!("expected a receipt: {reply:?}") };
        assert_eq!(receipt.stamp, self.stamp());
        let told = self.selections();
        assert!(told.len() <= 1, "selected twice: {told:?}");
        assert!(told.iter().all(|selection| *selection == receipt.selection), "{told:?} is not {receipt:?}");
        let active = self.name(receipt.sheet.expect("an active sheet"));
        assert_eq!(active, self.active());
        active
    }

    fn undo(&self) -> String {
        self.port.run(Operation::Undo).unwrap();
        self.active()
    }

    fn redo(&self) -> String {
        self.port.run(Operation::Redo).unwrap();
        self.active()
    }

    fn go(&self, name: &str) {
        let target = SourceRef::Sheet(self.sheet(name));
        self.port.select(Selection { seq: 0, target, active: None, grouped: Vec::new(), item: None }, self.selects.replace(self.selects.get() + 1)).unwrap();
        self.selections();
        assert_eq!(self.active(), name);
    }

    /// Refused by the preview and by a commit that skips it. Stamp, tabs, active sheet and history stay as they were.
    fn refuse(&self, batch: Batch) -> Refusal {
        let state = || (self.stamp(), self.tabs(), self.active(), self.history());
        let before = state();
        let previewed = self.port.preview(&batch, PreviewDepth::WritesOnly).unwrap().refusal;
        let Message::Failure(reason) = self.send(batch) else { panic!("the commit was accepted") };
        if let Some(previewed) = previewed {
            assert_eq!(previewed, reason);
        }
        assert_eq!(state(), before);
        assert!(self.selections().is_empty());
        reason
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_qwlhk__the_host_shows_an_inserted_sheet_once_and_history_brings_the_active_tab_back() {
    let page = Page::open(package());
    assert_eq!(page.tabs(), "Data|Chart1|Notes|Away~|Secret~~");
    page.go("Notes");

    // On either side of a worksheet, and of a chart sheet.
    assert_eq!(page.commit(ModelChange::InsertWorksheetBefore { before: page.sheet("Notes") }), "Sheet6");
    assert_eq!(page.tabs(), "Data|Chart1|Sheet6|Notes|Away~|Secret~~");
    assert_eq!(page.undo(), "Notes");
    assert_eq!(page.tabs(), "Data|Chart1|Notes|Away~|Secret~~");
    assert_eq!(page.redo(), "Sheet6");
    page.go("Chart1");
    assert_eq!(page.commit(ModelChange::InsertWorksheetAfter { after: page.sheet("Chart1") }), "Sheet7");
    assert_eq!(page.tabs(), "Data|Chart1|Sheet7|Sheet6|Notes|Away~|Secret~~");
    // Undo returns to the chart sheet, which has no cells to select.
    assert_eq!(page.undo(), "Chart1");
    assert_eq!(page.redo(), "Sheet7");

    // Formulas follow a rename, a move and a save.
    assert_eq!(page.commit(ModelChange::RenameSheet { sheet: page.sheet("Data"), name: "Source data".into() }), "Sheet7");
    assert_eq!(page.entry("Notes"), "='Source data'!A1*2");
    assert_eq!(page.commit(ModelChange::RenameSheet { sheet: page.sheet("Chart1"), name: "Trend".into() }), "Sheet7");
    assert_eq!(page.commit(ModelChange::MoveSheet { sheet: page.sheet("Source data"), position: 5 }), "Sheet7");
    assert_eq!(page.commit(ModelChange::MoveSheet { sheet: page.sheet("Trend"), position: 1 }), "Sheet7");
    let tabs = "Trend|Sheet7|Sheet6|Notes|Source data|Away~|Secret~~";
    assert_eq!(page.tabs(), tabs);
    let again = Page::open(page.copy());
    assert_eq!((again.tabs().as_str(), again.active().as_str()), (tabs, "Sheet7"));
    assert_eq!(again.entry("Notes"), "='Source data'!A1*2");

    // A page of contract 1.0 gets the stamp it knows, and the selection from the frame.
    let old = Message::WorkbookRequest(WorkbookRequest::Hello { major: 1, minor: 0, features: Vec::new() });
    let old = Page::greeted(package(), Envelope::new(1, old));
    let reply = old.send(old.batch(ModelChange::InsertWorksheetBefore { before: old.sheet("Data") }));
    assert!(matches!(reply, Message::WorkbookReply(WorkbookReply::Stamp(stamp)) if stamp == old.stamp()), "{reply:?}");
    assert_eq!((old.selections().len(), old.active().as_str()), (1, "Sheet6"));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_qwlhk__hide_unhide_and_delete_move_the_active_tab_with_the_change_and_its_undo() {
    let page = Page::open(package());
    let hide = |name: &str, hidden| ModelChange::SetSheetHidden { sheet: page.sheet(name), hidden };
    page.go("Data");

    // The visible sheet next to it, a chart sheet too.
    assert_eq!(page.commit(hide("Data", true)), "Chart1");
    assert_eq!(page.undo(), "Data");
    assert_eq!(page.redo(), "Chart1");
    assert_eq!(page.commit(hide("Chart1", true)), "Notes");
    assert_eq!(page.tabs(), "Data~|Chart1~|Notes|Away~|Secret~~");
    assert_eq!(page.undo(), "Chart1");
    assert_eq!(page.redo(), "Notes");
    // Unhide shows the sheet and goes to it.
    assert_eq!(page.commit(hide("Chart1", false)), "Chart1");
    assert_eq!(page.commit(hide("Away", false)), "Away");
    assert_eq!(page.undo(), "Chart1");
    assert_eq!(page.tabs(), "Data~|Chart1|Notes|Away~|Secret~~");
    // Hiding another sheet leaves the active one, and its selection.
    assert_eq!(page.commit(hide("Notes", true)), "Chart1");
    assert_eq!(page.commit(hide("Notes", false)), "Notes");

    // A sheet that holds something is deleted once the person confirmed it.
    let data = page.sheet("Data");
    let forget = |confirmed| ModelChange::DeleteSheet { sheet: data, confirmed };
    let warned = page.port.preview(&page.batch(forget(false)), PreviewDepth::WritesOnly).unwrap();
    assert!(warned.refusal.is_none() && warned.warnings.len() == 1, "{warned:?}");
    assert!(matches!(page.refuse(page.batch(forget(false))), Refusal::Invalid { .. }));
    assert_eq!(page.commit(forget(true)), "Notes");
    assert_eq!(page.entry("Notes"), "=#REF!A1*2");
    assert_eq!(page.undo(), "Notes");
    assert_eq!(page.entry("Notes"), "=Data!A1*2");
    let chart = page.sheet("Chart1");
    page.go("Chart1");
    assert!(matches!(page.refuse(page.batch(ModelChange::DeleteSheet { sheet: chart, confirmed: false })), Refusal::Invalid { .. }));
    assert_eq!(page.commit(ModelChange::DeleteSheet { sheet: chart, confirmed: true }), "Notes");
    assert_eq!(page.tabs(), "Data~|Notes|Away~|Secret~~");
    assert_eq!(page.undo(), "Chart1");
    assert_eq!(page.redo(), "Notes");
    let again = Page::open(page.copy());
    assert_eq!((again.tabs().as_str(), again.active().as_str()), ("Data~|Notes|Away~|Secret~~", "Notes"));

    // An empty sheet goes without a question.
    page.commit(ModelChange::InsertWorksheetBefore { before: page.sheet("Notes") });
    let empty = page.host.with_session(SelectionCause::Open, |book| Sheet::of(book.selection().active.unwrap().sheet()));
    assert_eq!(page.commit(ModelChange::DeleteSheet { sheet: empty, confirmed: false }), "Notes");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_qwlhk__a_forged_stale_or_last_visible_change_leaves_stamp_and_history_untouched() {
    let page = Page::open(package());
    let secret = page.sheet("Secret");
    let hidden = |sheet, hidden| ModelChange::SetSheetHidden { sheet, hidden };
    let delete = |sheet| ModelChange::DeleteSheet { sheet, confirmed: true };

    // No tab command reaches a very hidden sheet: it is not shown, nor made a sheet that Unhide lists.
    for change in [
        hidden(secret, false),
        hidden(secret, true),
        ModelChange::RenameSheet { sheet: secret, name: "Found".into() },
        ModelChange::MoveSheet { sheet: secret, position: 1 },
        delete(secret),
    ] {
        assert!(matches!(page.refuse(page.batch(change)), Refusal::Excel { .. }));
    }

    // Prepared at a revision that has passed.
    let changes = [
        ModelChange::InsertWorksheetBefore { before: page.sheet("Notes") },
        ModelChange::InsertWorksheetAfter { after: page.sheet("Notes") },
        ModelChange::RenameSheet { sheet: page.sheet("Notes"), name: "Later".into() },
        ModelChange::MoveSheet { sheet: page.sheet("Notes"), position: 1 },
        hidden(page.sheet("Notes"), true),
        hidden(page.sheet("Away"), false),
        delete(page.sheet("Notes")),
    ];
    let stale: Vec<_> = changes.into_iter().map(|change| page.batch(change)).collect();
    page.commit(ModelChange::RenameSheet { sheet: page.sheet("Data"), name: "Input".into() });
    for (serial, mut batch) in stale.into_iter().enumerate() {
        batch.id = (100 + serial).to_string();
        page.refuse(batch);
    }
    page.next.set(200);

    // A sheet that is gone.
    let gone = page.sheet("Notes");
    page.commit(delete(gone));
    for change in [hidden(gone, true), hidden(gone, false), delete(gone), ModelChange::MoveSheet { sheet: gone, position: 1 }] {
        page.refuse(page.batch(change));
    }

    // The last visible sheet, here a chart sheet.
    page.commit(hidden(page.sheet("Input"), true));
    assert_eq!(page.tabs(), "Input~|Chart1|Away~|Secret~~");
    let chart = page.sheet("Chart1");
    for change in [hidden(chart, true), delete(chart)] {
        assert!(matches!(page.refuse(page.batch(change)), Refusal::Excel { .. }));
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[path = "../../calc-doc/tests/cdoc_m1_1_support/mod.rs"]
#[allow(dead_code)]
mod support;

/// The [`package`] with `added` put before the first of `before` found in each named part.
#[cfg(not(target_arch = "wasm32"))]
fn edited(edits: &[(&str, &str, &str)]) -> Vec<u8> {
    let bytes = package();
    let entries: Vec<_> = support::parse_zip(&bytes).entries.iter().map(|entry| {
        let payload = entry.payload(&bytes);
        let mut content = match entry.method {
            0 => payload.to_vec(),
            _ => miniz_oxide::inflate::decompress_to_vec(payload).unwrap(),
        };
        for (_, before, added) in edits.iter().filter(|(part, ..)| *part == entry.name) {
            let xml = String::from_utf8(content).unwrap();
            let at = xml.find(before).unwrap_or_else(|| panic!("no {before} in {xml}"));
            content = format!("{}{added}{}", &xml[..at], &xml[at..]).into_bytes();
        }
        support::RawEntry::stored(&entry.name, &content)
    }).collect();
    support::build_zip(&entries)
}

const LOCKED: (&str, &str, &str) = ("xl/workbook.xml", "<sheets", r#"<workbookProtection lockStructure="1"/>"#);

/// Native-only: writes the protected package with the shared calc-doc fixture helpers.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn dc_qwlhk__protected_workbook_structure_refuses_every_sheet_change_in_the_host() {
    let page = Page::open(edited(&[LOCKED]));
    let notes = page.sheet("Notes");
    for change in [
        ModelChange::InsertWorksheetBefore { before: notes },
        ModelChange::InsertWorksheetAfter { after: notes },
        ModelChange::RenameSheet { sheet: notes, name: "Later".into() },
        ModelChange::MoveSheet { sheet: notes, position: 1 },
        ModelChange::SetSheetHidden { sheet: notes, hidden: true },
        ModelChange::SetSheetHidden { sheet: page.sheet("Away"), hidden: false },
        ModelChange::DeleteSheet { sheet: notes, confirmed: true },
    ] {
        let reason = page.refuse(page.batch(change));
        assert!(matches!(&reason, Refusal::Excel { reason } if reason.contains("protected")), "{reason:?}");
    }
    // The cells of a workbook with protected structure stay editable.
    let at = Key(notes.0, notes.1, 2, 1);
    page.port.commit(page.batch(ModelChange::Enter { at, text: "1".into(), over: false })).unwrap();
}

/// Data, Embedded and a chart sheet whose series read Data, as Excel lays the package out.
const CHARTED: &[u8] =
    include_bytes!("../../calc-doc/tests/fixtures/preserved_sheets/chart-sheet-and-embedded.xlsx");

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_qwlhk__a_chart_sheets_series_follow_a_renamed_sheet_through_save_and_reopen() {
    let page = Page::open(CHARTED.to_vec());
    let chart = page.book().body.sheets.into_iter().find(|entry| entry.chart).expect("a chart sheet");
    let series = |page: &Page| page.host.with_session(SelectionCause::History, |book| {
        format!("{:?}", book.host().model().definitions().all_charts().collect::<Vec<_>>())
    });
    assert!(series(&page).contains("Data!") && !series(&page).contains("Figures!"));
    page.commit(ModelChange::RenameSheet { sheet: page.sheet("Data"), name: "Figures".into() });
    page.commit(ModelChange::RenameSheet { sheet: chart.sheet, name: "Trend".into() });
    assert!(series(&page).contains("Figures!") && !series(&page).contains("Data!"));
    let again = Page::open(page.copy());
    assert_eq!(again.tabs(), page.tabs());
    assert!(again.tabs().contains("Trend") && again.tabs().contains("Figures"));
    assert!(series(&again).contains("Figures!") && !series(&again).contains("Data!"));

    // The chart sheet goes with its chart, and comes back with it.
    page.commit(ModelChange::DeleteSheet { sheet: chart.sheet, confirmed: true });
    let without = Page::open(page.copy());
    assert!(!without.tabs().contains("Trend"));
    page.undo();
    let back = Page::open(page.copy());
    assert_eq!((back.tabs(), series(&back)), (again.tabs(), series(&again)));
}

/// Excel renames and deletes sheets beside a dialog sheet, and the dialog sheet itself (Excel 16.0.20625). A control that
/// names a sheet would be left behind by the save, so there the change is refused when it is made.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_hnb1m__sheets_beside_a_dialog_sheet_are_renamed_and_deleted_through_undo_save_and_reopen() {
    let page = Page::open(
        include_bytes!("../../calc-doc/tests/fixtures/preserved_sheets/dialog-controls.xlsx").to_vec(),
    );
    assert_eq!(page.tabs(), "Data|Chart1|Dialog1|After");
    let formula = |page: &Page| {
        let at = page.sheet("After");
        let entry = query::Formula { at: Key(at.0, at.1, 1, 2) };
        query::Formula::decode(page.port.ask(entry.request(), BUDGET).unwrap()).unwrap().body.input
    };
    let reopened = |page: &Page| {
        let again = Page::open(page.copy());
        assert_eq!(again.tabs(), page.tabs());
        again
    };
    page.commit(ModelChange::RenameSheet { sheet: page.sheet("Data"), name: "Figures".into() });
    page.commit(ModelChange::RenameSheet { sheet: page.sheet("Dialog1"), name: "Ask".into() });
    assert_eq!(page.tabs(), "Figures|Chart1|Ask|After");
    assert_eq!(formula(&page), "=Figures!B2+Rate");
    assert_eq!(formula(&reopened(&page)), "=Figures!B2+Rate");

    page.refuse(page.batch(ModelChange::DeleteSheet { sheet: page.sheet("Ask"), confirmed: false }));
    page.go("Figures");
    for sheet in ["Figures", "Ask"] {
        let deleted = ModelChange::DeleteSheet { sheet: page.sheet(sheet), confirmed: true };
        assert_eq!(page.commit(deleted), "Chart1", "deleting {sheet}");
    }
    assert_eq!((page.tabs(), formula(&page)), ("Chart1|After".into(), "=#REF!B2+Rate".into()));
    reopened(&page);
    // Its controls leave the file with it.
    let holds = |part: &str| page.copy().windows(part.len()).any(|name| name == part.as_bytes());
    let controls = ["xl/dialogsheets/sheet1.xml", "xl/drawings/vmlDrawing1.vml", "xl/ctrlProps/ctrlProp1.xml"];
    assert_eq!(controls.map(holds), [false; 3]);
    for _ in 0..2 {
        page.port.run(Operation::Undo).unwrap();
    }
    assert_eq!((page.tabs(), formula(&page)), ("Figures|Chart1|Ask|After".into(), "=Figures!B2+Rate".into()));
    // The dialog sheet is back in the file with its controls.
    assert_eq!(controls.map(holds), [true; 3]);
    let again = reopened(&page);
    again.commit(ModelChange::RenameSheet { sheet: again.sheet("Ask"), name: "Dialog1".into() });
    page.port.run(Operation::Redo).unwrap();
    assert_eq!(page.tabs(), "Chart1|Ask|After");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_e0v7r_1__a_page_copies_a_sheet_before_a_tab_and_to_the_end() {
    let page = Page::open(package());
    let copy = |sheet, before| ModelChange::CopySheet { sheet, before };
    let notes = page.sheet("Notes");
    page.go("Notes");

    // The preview names the new sheet and changes nothing.
    let before = (page.stamp(), page.tabs(), page.history());
    let preview = page.port.preview(&page.batch(copy(notes, Some(page.sheet("Data")))), PreviewDepth::WritesOnly).unwrap();
    assert!(preview.refusal.is_none(), "{:?}", preview.refusal);
    let [ModelPropertyDiff::WorksheetInserted { name, .. }] = preview.properties.as_slice() else {
        panic!("one new sheet: {:?}", preview.properties)
    };
    assert_eq!(name, "Notes (2)");
    assert_eq!((page.stamp(), page.tabs(), page.history()), before);

    // The host shows the copy; the copy's formula is the source's.
    let depth = page.history();
    assert_eq!(page.commit(copy(notes, Some(page.sheet("Data")))), "Notes (2)");
    assert_eq!(page.tabs(), "Notes (2)|Data|Chart1|Notes|Away~|Secret~~");
    assert_eq!(page.history(), (depth.0 + 1, 0));
    assert_eq!(page.entry("Notes (2)"), "=Data!A1*2");

    // One Undo removes it and goes back to the tab the person was on.
    assert_eq!(page.undo(), "Notes");
    assert_eq!(page.tabs(), "Data|Chart1|Notes|Away~|Secret~~");
    assert_eq!(page.redo(), "Notes (2)");
    assert_eq!(page.entry("Notes (2)"), "=Data!A1*2");

    // To the end, after the hidden sheets, under the next free name.
    assert_eq!(page.commit(copy(notes, None)), "Notes (3)");
    assert_eq!(page.tabs(), "Notes (2)|Data|Chart1|Notes|Away~|Secret~~|Notes (3)");
    let again = Page::open(page.copy());
    assert_eq!(again.tabs(), page.tabs());
    assert_eq!(again.entry("Notes (3)"), "=Data!A1*2");
}

/// dc-99tlz (Excel 16.0.20625, 2026-12-22): the page shows the copy with the source's selection, also after Redo; the
/// copy of a hidden sheet is hidden and the page stays on its tab.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_99tlz__a_page_sees_the_copy_as_it_saw_the_source() {
    let page = Page::open(package());
    let copy = |name: &str| ModelChange::CopySheet { sheet: page.sheet(name), before: None };
    let selected = || page.host.with_session(SelectionCause::History, |book| {
        let selection = book.selection();
        let active = selection.active.unwrap();
        let areas = selection.areas.iter().map(|area| (area.first().row(), area.last().row())).collect::<Vec<_>>();
        ((active.row(), active.column()), areas)
    });
    page.go("Notes");
    let sheet = page.sheet("Notes");
    let at = Key(sheet.0, sheet.1, 6, 2);
    page.port.select(Selection { seq: 0, target: SourceRef::Cells { sheet, areas: vec![Area(at, Key(sheet.0, sheet.1, 8, 3))] }, active: Some(at), grouped: Vec::new(), item: None }, 50).unwrap();
    page.selections();
    let source = selected();
    assert_eq!(source, ((6, 2), vec![(6, 8)]));
    assert_eq!(page.commit(copy("Notes")), "Notes (2)");
    assert_eq!(selected(), source);
    assert_eq!(page.undo(), "Notes");
    assert_eq!(page.redo(), "Notes (2)");
    assert_eq!(selected(), source);

    assert_eq!(page.commit(copy("Away")), "Notes (2)");
    assert_eq!(page.tabs(), "Data|Chart1|Notes|Away~|Secret~~|Notes (2)|Away (2)~");
    assert_eq!(page.undo(), "Notes (2)");
    assert_eq!(page.tabs(), "Data|Chart1|Notes|Away~|Secret~~|Notes (2)");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_e0v7r_1__a_refused_sheet_copy_leaves_stamp_and_history_untouched() {
    let page = Page::open(package());
    let copy = |sheet, before| ModelChange::CopySheet { sheet, before };
    let (notes, secret) = (page.sheet("Notes"), page.sheet("Secret"));
    assert!(matches!(page.refuse(page.batch(copy(secret, None))), Refusal::Excel { .. }));

    // Not beside another change, not at a revision that has passed, not before a sheet that is gone.
    let mut two = page.batch(copy(notes, None));
    two.changes.push(two.changes[0].clone());
    page.refuse(two);
    let mut stale = page.batch(copy(notes, None));
    stale.id = "100".into();
    page.commit(ModelChange::RenameSheet { sheet: page.sheet("Data"), name: "Input".into() });
    page.refuse(stale);
    page.next.set(200);
    let gone = page.sheet("Input");
    page.commit(ModelChange::DeleteSheet { sheet: gone, confirmed: true });
    page.refuse(page.batch(copy(notes, Some(gone))));
}

/// A chart sheet is copied as a worksheet is, and the copy has the next free name.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_chart_sheet_is_copied() {
    let page = Page::open(package());
    page.commit(ModelChange::CopySheet { sheet: page.sheet("Chart1"), before: None });
    assert!(page.book().body.sheets.iter().any(|entry| entry.name == "Chart1 (2)"));
}

/// U0.10 (dc-e0v7r.2): the color of a sheet's tab.
fn tab_color(page: &Page, name: &str) -> Option<TabColor> {
    page.book().body.sheets.into_iter().find(|entry| entry.name == name).expect("the sheet").tab_color
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_e0v7r_2__a_tab_takes_a_theme_tint_a_standard_and_a_custom_color_then_none() {
    let page = Page::open(package());
    let paint = |name: &str, color: Option<PaletteColor>| {
        let reply = page.send(page.batch(ModelChange::SetTabColor { sheet: page.sheet(name), color }));
        assert!(matches!(reply, Message::WorkbookReply(WorkbookReply::Stamp(_))), "{reply:?}");
    };
    let palette = query::PaletteOf::decode(page.port.ask(query::PaletteOf {}.request(), BUDGET).unwrap()).unwrap().body;
    assert_eq!(palette.rows.iter().map(Vec::len).collect::<Vec<_>>(), [10; 6]);
    assert_eq!(palette.rows[0][0].name, "Background 1");
    assert_eq!(palette.rows[0][0].rgb, "FFFFFF");
    assert_eq!(palette.rows[1][0].name, "Background 1, Darker 5%");
    assert_eq!(palette.rows[1][1].name, "Text 1, Lighter 50%");
    let light = palette.rows[3][4].clone();
    assert_eq!((light.name.as_str(), &light.color), ("Accent 1, Lighter 40%", &PaletteColor::Theme { index: 4, tint: 13106 }));

    let depth = page.history().0;
    let shown = |color: &PaletteColor, rgb: &str| Some(TabColor { color: color.clone(), rgb: rgb.into() });
    let (standard, custom) = (PaletteColor::Rgb("FF0000".into()), PaletteColor::Rgb("12ab3F".into()));
    paint("Notes", Some(light.color.clone()));
    assert_eq!(tab_color(&page, "Notes"), shown(&light.color, &light.rgb));
    paint("Data", Some(standard.clone()));
    paint("Chart1", Some(custom));
    assert_eq!(tab_color(&page, "Data"), shown(&standard, "FF0000"));
    let custom = PaletteColor::Rgb("12AB3F".into());
    assert_eq!(tab_color(&page, "Chart1"), shown(&custom, "12AB3F"));
    assert_eq!(page.history(), (depth + 3, 0));

    // The theme color is a theme color again after a reopen, not the color it drew.
    let again = Page::open(page.copy());
    for name in ["Data", "Chart1", "Notes", "Away"] {
        assert_eq!(tab_color(&again, name), tab_color(&page, name), "{name}");
    }
    let stored = |page: &Page, name: &str| {
        page.host.with_session(SelectionCause::History, |book| {
            let host = book.host();
            let id = host.sheets().iter().find(|sheet| sheet.name().text().to_string_lossy() == name).unwrap().id();
            host.model().definitions().tab_color(id).cloned()
        })
    };
    let theme = stored(&again, "Notes").unwrap();
    assert_eq!((theme.theme.as_deref(), theme.rgb), (Some("4"), None));

    // Undo and Redo, and No Color as an edit of its own.
    paint("Notes", Some(standard.clone()));
    page.port.run(Operation::Undo).unwrap();
    assert_eq!(tab_color(&page, "Notes"), shown(&light.color, &light.rgb));
    page.port.run(Operation::Redo).unwrap();
    assert_eq!(tab_color(&page, "Notes"), shown(&standard, "FF0000"));
    paint("Notes", None);
    assert_eq!(tab_color(&page, "Notes"), None);
    page.port.run(Operation::Undo).unwrap();
    assert_eq!(tab_color(&page, "Notes"), shown(&standard, "FF0000"));
    page.port.run(Operation::Redo).unwrap();
    assert_eq!(tab_color(&Page::open(page.copy()), "Notes"), None);
    // The color a sheet has already is no edit.
    let depth = page.history();
    page.send(page.batch(ModelChange::SetTabColor { sheet: page.sheet("Notes"), color: None }));
    assert_eq!(page.history(), depth);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_e0v7r_2__a_copy_has_its_sources_tab_color_and_a_wrong_color_changes_nothing() {
    let page = Page::open(package());
    let notes = page.sheet("Notes");
    let accent = PaletteColor::Theme { index: 7, tint: 0 };
    page.send(page.batch(ModelChange::SetTabColor { sheet: notes, color: Some(accent.clone()) }));
    assert_eq!(page.commit(ModelChange::CopySheet { sheet: notes, before: None }), "Notes (2)");
    assert_eq!(tab_color(&page, "Notes (2)").unwrap().color, accent);
    assert_eq!(tab_color(&Page::open(page.copy()), "Notes (2)").unwrap().color, accent);

    let before = (page.stamp(), page.history());
    let secret = page.sheet("Secret");
    for (sheet, color) in [
        (notes, PaletteColor::Theme { index: 12, tint: 0 }),
        (notes, PaletteColor::Rgb("red".into())),
        (notes, PaletteColor::Rgb("#FF0000".into())),
        (secret, accent),
    ] {
        let reply = page.send(page.batch(ModelChange::SetTabColor { sheet, color: Some(color) }));
        assert!(matches!(reply, Message::Failure(_)), "{reply:?}");
        assert_eq!((page.stamp(), page.history()), before);
    }
}

/// Measured in Excel 16.0.20625 (dc-e0v7r.2): protection of a sheet lets its tab color change, protection of the
/// workbook's structure does not, and a workbook without a theme part has the current Office theme on its tabs.
/// Native-only: writes the packages with the shared calc-doc fixture helpers.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn dc_e0v7r_2__a_protected_sheet_takes_a_tab_color_and_a_protected_structure_does_not() {
    let sheet = "xl/worksheets/sheet1.xml";
    let accent = (sheet, "<sheetData", r#"<sheetPr><tabColor theme="5" tint="0.6"/></sheetPr>"#);
    let red = |page: &Page| {
        let color = Some(PaletteColor::Rgb("FF0000".into()));
        page.send(page.batch(ModelChange::SetTabColor { sheet: page.sheet("Data"), color }))
    };
    let page = Page::open(edited(&[accent, (sheet, "</worksheet>", r#"<sheetProtection sheet="1"/>"#)]));
    assert_eq!(tab_color(&page, "Data").unwrap().rgb, "F7C7AC");
    let reply = red(&page);
    assert!(matches!(reply, Message::WorkbookReply(WorkbookReply::Stamp(_))), "{reply:?}");
    assert_eq!(tab_color(&page, "Data").unwrap().rgb, "FF0000");
    // A cell's theme colors are the same twelve.
    let drawn = page.host.with_session(SelectionCause::History, |book| {
        [0, 1, 2, 3, 4, 5, 9].map(|index: u32| {
            let color = calc_doc_model::StyleColor { theme: Some(index.to_string()), ..Default::default() };
            book.host().resolved_style_color(&color).unwrap().to_uppercase()
        })
    });
    assert_eq!(drawn, ["#FFFFFF", "#000000", "#E8E8E8", "#0E2841", "#156082", "#E97132", "#4EA72E"]);
    let page = Page::open(edited(&[accent, LOCKED]));
    let reply = red(&page);
    assert!(matches!(reply, Message::Failure(_)), "{reply:?}");
    assert_eq!(tab_color(&page, "Data").unwrap().rgb, "F7C7AC");
}

/// Excel neither opens nor repairs a workbook with a chart sheet that has no chart (dc-ls3gu), so an empty one is saved
/// with the empty chart Excel gives it, and stays the one chart sheet through further saves.
/// Native-only: reads the packages with the shared calc-doc fixture helpers.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn dc_ls3gu__an_empty_chart_sheet_is_saved_with_a_drawing_and_a_chart() {
    let mut bytes = package();
    for round in 0..3 {
        let part = |name: &str| {
            let zip = support::parse_zip(&bytes);
            let entry = zip.entries.iter().find(|entry| entry.name.starts_with(name)).unwrap_or_else(|| panic!("round {round}: no {name}"));
            let payload = entry.payload(&bytes);
            let content = if entry.method == 0 { payload.to_vec() } else { miniz_oxide::inflate::decompress_to_vec(payload).unwrap() };
            String::from_utf8(content).unwrap()
        };
        assert!(part("xl/chartsheets/dnaChart").contains("<drawing "));
        assert!(part("xl/chartsheets/_rels/").contains("/drawings/"));
        let drawing = part("xl/drawings/dnaDrawing");
        assert!(drawing.contains("<xdr:absoluteAnchor") && drawing.contains("<xdr:graphicFrame"), "{drawing}");
        assert!(part("xl/drawings/_rels/").contains("/charts/"));
        let chart = part("xl/charts/dnaChart");
        for element in ["<c:barChart>", "<c:barDir ", "<c:dLbls>", "<c:gapWidth", "<c:catAx>", "<c:valAx>"] {
            assert!(chart.contains(element), "{element} in {chart}");
        }
        assert!(!chart.contains("<c:ser>"), "{chart}");
        // Two edits and saves in one session, then the next round opens what was saved.
        let page = Page::open(bytes);
        assert_eq!(page.book().body.sheets.iter().filter(|entry| entry.chart).count(), 1);
        for text in ["1", "2"] {
            let sheet = page.sheet("Data");
            let at = Key(sheet.0, sheet.1, 3, 1);
            page.port.commit(page.batch(ModelChange::Enter { at, text: format!("{round}{text}"), over: false })).unwrap();
            page.copy();
        }
        bytes = page.copy();
    }
}

/// A Notebook goes with the worksheet of its formulas and their names, and one Undo brings all of it back.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_worksheet_goes_with_its_names_and_its_document_in_one_step() {
    let page = Page::open(package());
    let away = page.sheet("Away");
    let at = Key(away.0, away.1, 1, 1);
    page.port.commit(page.batch(ModelChange::Enter { at, text: "7".into(), over: false })).unwrap();
    let name = |change| ModelChange::Name { scope: NameScope::Workbook, change };
    page.port.commit(page.batch(name(NameChange::Define { name: "Flights".into(), formula: "=Away!$A$1".into(), comment: None }))).unwrap();
    let reader = page.sheet("Data");
    page.port.commit(page.batch(ModelChange::Enter { at: Key(reader.0, reader.1, 9, 9), text: "=Flights*2".into(), over: false })).unwrap();
    let doc = DocId(std::num::NonZeroU128::new(1).unwrap());
    let anchor = calc_skin::AnchorId(std::num::NonZeroU128::new(1).unwrap());
    let mut keep = page.batch(ModelChange::SetSheetHidden { sheet: away, hidden: true });
    keep.changes = vec![Change::Presentation(PresentationChange::CreateDoc {
        doc, expect_view_rev: None, view: ViewId("notebook".into()), sheet: None, schema: 1, body: serde_json::json!({ "cells": [] }),
    }), Change::Presentation(PresentationChange::Bind { anchor, source: SourceRef::Cells { sheet: away, areas: vec![Area(at, at)] } })];
    page.port.commit(keep).unwrap();
    let holds = || {
        let part = query::ViewPartOf::decode(page.port.ask(query::ViewPartOf.request(), BUDGET).unwrap()).unwrap().body;
        let names = query::Inventory { kinds: vec![InventoryKind::NamedRanges] };
        let names = query::Inventory::decode(page.port.ask(names.request(), BUDGET).unwrap()).unwrap().body.len();
        (part.documents.len(), names, page.tabs(), part.anchors.iter().map(|anchor| anchor.area).collect::<Vec<_>>())
    };
    let before = holds();
    assert_eq!((before.0, before.1, before.3.as_slice()), (1, 1, &[Some(Area(at, at))][..]));
    let mut batch = page.batch(ModelChange::DeleteSheet { sheet: away, confirmed: true });
    batch.changes.splice(0..0, [
        Change::Presentation(PresentationChange::RemoveAnchor { anchor }),
        Change::Presentation(PresentationChange::RemoveDoc { doc }),
        Change::Model(name(NameChange::Remove { name: "Flights".into() })),
    ]);
    // The person has been asked already, also about the formula that reads the name.
    let asked = page.port.preview(&batch, PreviewDepth::WritesOnly).unwrap();
    assert!(asked.refusal.is_none() && asked.warnings.is_empty(), "{asked:?}");
    page.port.commit(batch.clone()).unwrap();
    assert_eq!(holds(), (0, 0, "Data|Chart1|Notes|Secret~~".into(), Vec::new()));
    page.port.run(Operation::Undo).unwrap();
    assert_eq!(holds(), before);
    page.port.run(Operation::Redo).unwrap();
    assert_eq!(holds(), (0, 0, "Data|Chart1|Notes|Secret~~".into(), Vec::new()));
    page.port.run(Operation::Undo).unwrap();
    // With another change of the workbook beside it, it is still refused.
    let mut two = page.batch(ModelChange::DeleteSheet { sheet: page.sheet("Away"), confirmed: true });
    two.changes.push(Change::Model(ModelChange::Enter { at, text: "8".into(), over: false }));
    assert!(matches!(page.port.commit(two), Err(Refusal::Invalid { .. })));
}

/// A name goes in the command that hides or shows its worksheet, and one Undo takes both back
/// (docs/reviews/codex/visibility.md).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_name_goes_with_the_worksheet_that_is_hidden_and_one_undo_brings_both_back() {
    let page = Page::open(package());
    let away = page.sheet("Away");
    let name = |change| ModelChange::Name { scope: NameScope::Workbook, change };
    page.port.commit(page.batch(name(NameChange::Define { name: "Flights".into(), formula: "=Away!$A$1".into(), comment: None }))).unwrap();
    let holds = || {
        let names = query::Inventory { kinds: vec![InventoryKind::NamedRanges] };
        (query::Inventory::decode(page.port.ask(names.request(), BUDGET).unwrap()).unwrap().body.len(), page.tabs())
    };
    // Away is hidden in the file.
    let hidden = holds();
    for hide in [false, true] {
        if hide {
            page.port.commit(page.batch(ModelChange::SetSheetHidden { sheet: away, hidden: false })).unwrap();
        }
        let before = holds();
        let mut batch = page.batch(ModelChange::SetSheetHidden { sheet: away, hidden: hide });
        batch.changes.insert(0, Change::Model(name(NameChange::Remove { name: "Flights".into() })));
        page.port.commit(batch).unwrap();
        let after = holds();
        assert_eq!(after.0, 0);
        page.port.run(Operation::Undo).unwrap();
        assert_eq!(holds(), before);
        page.port.run(Operation::Redo).unwrap();
        assert_eq!(holds(), after);
        page.port.run(Operation::Undo).unwrap();
    }
    page.port.run(Operation::Undo).unwrap();
    assert_eq!(holds(), hidden);
}
