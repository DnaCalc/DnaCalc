//! Protecting a worksheet and the workbook's structure from a page (UI_PLAN U0.11, dc-7z17s): a password travels once
//! and is gone after the operation that names it, a refusal changes nothing, and people meet the rules macros meet.

use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, SavePolicy, blank_package};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::query::{self, Query};
use calc_skin::*;
use calc_skin_host::{Connection, SkinHost};
use std::cell::Cell;
use std::sync::Arc;

const BUDGET: Budget = Budget { cells: 1024, nodes: 1024, edges: 1024, bytes: 1024 * 1024, millis: 10_000 };

struct Page {
    host: SkinHost,
    port: Connection,
    next: Cell<u64>,
}

impl Page {
    fn open(bytes: Vec<u8>) -> Self {
        let source = Arc::new(MemorySource::new(bytes));
        let book = HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap();
        let host = SkinHost::new(book);
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        port.handle(Packet { envelope: Envelope::hello(1), bytes: None });
        Self { host, port, next: Cell::new(0) }
    }

    /// B2 and D4 are unlocked, and A1 to A3 hold 3, 1 and 2.
    fn with_cells() -> Self {
        let page = Self::open(blank_package());
        let sheet = page.sheet();
        for (row, text) in [(1, "3"), (2, "1"), (3, "2")] {
            page.commit(ModelChange::Enter { at: key(sheet, row, 1), text: text.into(), over: false }).unwrap();
        }
        page.commit(ModelChange::FormatCells {
            areas: vec![one(sheet, 2, 2), one(sheet, 4, 4)],
            format: Box::new(CellFormatting { locked: Some(false), ..Default::default() }),
        }).unwrap();
        page
    }

    fn book(&self) -> Answer<WorkbookSummary> {
        query::Summary::decode(self.port.ask(query::Summary.request(), BUDGET).unwrap()).unwrap()
    }

    fn sheet(&self) -> Sheet {
        self.book().body.sheets[0].sheet
    }

    fn protection(&self) -> Option<SheetProtection> {
        self.book().body.sheets[0].protection
    }

    fn request(&self, request: WorkbookRequest, bytes: Option<Vec<u8>>) -> (Message, Option<Vec<u8>>) {
        let reply = self.port.handle(Packet { envelope: Envelope::new(9, Message::WorkbookRequest(request)), bytes });
        (reply.envelope.message, reply.bytes)
    }

    fn hold(&self, password: &str) -> SecretHandle {
        match self.request(WorkbookRequest::HoldSecret, Some(password.as_bytes().to_vec())).0 {
            Message::WorkbookReply(WorkbookReply::SecretHeld(handle)) => handle,
            other => panic!("{other:?}"),
        }
    }

    fn protect(&self, target: ProtectionTarget, allowed: SheetAllowance, password: Option<&str>) -> Result<Stamp, Refusal> {
        let credential = password.map(|password| self.hold(password));
        self.port.run(Operation::Protect { workbook: self.book().stamp.workbook, target, allowed, credential })
    }

    fn unprotect(&self, target: ProtectionTarget, password: Option<&str>) -> Result<Stamp, Refusal> {
        let credential = password.map(|password| self.hold(password));
        self.port.run(Operation::Unprotect { workbook: self.book().stamp.workbook, target, credential })
    }

    fn commit(&self, change: ModelChange) -> Result<Stamp, Refusal> {
        let stamp = self.book().stamp;
        self.next.set(self.next.get() + 1);
        self.port.commit(Batch {
            id: self.next.get().to_string(),
            workbook: Some(stamp.workbook),
            base: Some(stamp.model),
            expects: Vec::new(),
            selection_seq: None,
            label: None,
            changes: vec![Change::Model(change)],
        })
    }

    fn input(&self, row: u32, column: u32) -> String {
        let entry = query::Formula { at: key(self.sheet(), row, column) };
        query::Formula::decode(self.port.ask(entry.request(), BUDGET).unwrap()).unwrap().body.input
    }

    fn history(&self) -> (usize, usize) {
        self.host.with_session(SelectionCause::History, |book| book.history_depth())
    }

    fn reopened(&self) -> Self {
        Self::open(self.host.with_session(SelectionCause::History, |book| {
            let mut bytes = Vec::new();
            book.save(&SavePolicy::default(), &mut bytes).unwrap();
            bytes
        }))
    }
}

fn key(sheet: Sheet, row: u32, column: u32) -> Key {
    Key(sheet.0, sheet.1, row, column)
}

fn one(sheet: Sheet, row: u32, column: u32) -> Area {
    Area(key(sheet, row, column), key(sheet, row, column))
}

const WRONG: Refusal = Refusal::WrongPassword;

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_7z17s__a_protected_sheet_refuses_locked_cells_reopens_and_unlocks_with_its_password() {
    let page = Page::with_cells();
    let target = ProtectionTarget::Sheet(page.sheet());
    assert_eq!(page.protection(), None);
    page.protect(target, SheetAllowance::default(), Some("Sesame")).unwrap();
    assert_eq!(page.protection(), Some(SheetProtection { password: true, allowed: SheetAllowance::default() }));
    assert_eq!(page.history(), (0, 0), "as in Excel, protecting a sheet empties Undo and Redo");
    assert!(page.protect(target, SheetAllowance::default(), None).is_err(), "it is protected already");

    for page in [&page, &page.reopened()] {
        let sheet = page.sheet();
        let target = ProtectionTarget::Sheet(sheet);
        assert!(matches!(
            page.commit(ModelChange::Enter { at: key(sheet, 1, 1), text: "9".into(), over: false }),
            Err(Refusal::Protected(_))
        ));
        assert!(page.commit(ModelChange::ClearContents { areas: vec![one(sheet, 1, 1)] }).is_err());
        page.commit(ModelChange::Enter { at: key(sheet, 2, 2), text: "7".into(), over: false }).unwrap();
        page.commit(ModelChange::ClearContents { areas: vec![one(sheet, 2, 2)] }).unwrap();
        assert_eq!((page.input(1, 1), page.input(2, 2)), ("3".into(), String::new()));

        // No password, a wrong one and one in the wrong case leave it as it is, and the entry in the history too.
        let before = (page.book(), page.history());
        assert_eq!(page.unprotect(target, None), Err(Refusal::PasswordNeeded));
        assert_eq!(page.unprotect(target, Some("open")), Err(WRONG));
        assert_eq!(page.unprotect(target, Some("sesame")), Err(WRONG));
        assert_eq!((page.book(), page.history()), before);
        page.unprotect(target, Some("Sesame")).unwrap();
        assert_eq!(page.protection(), None);
        page.commit(ModelChange::Enter { at: key(sheet, 1, 1), text: "9".into(), over: false }).unwrap();
        page.commit(ModelChange::Enter { at: key(sheet, 1, 1), text: "3".into(), over: false }).unwrap();
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_7z17s__a_password_serves_one_operation_and_is_never_told() {
    let page = Page::with_cells();
    let workbook = page.book().stamp.workbook;
    let target = ProtectionTarget::Sheet(page.sheet());
    let protect = |credential| Operation::Protect { workbook, target, allowed: SheetAllowance::default(), credential };
    let unprotect = |credential| Operation::Unprotect { workbook, target, credential };

    // The next password takes the place of one that waits.
    let first = page.hold("one");
    let second = page.hold("two");
    assert!(page.port.run(protect(Some(first))).is_err());
    assert!(page.port.run(protect(Some(second))).is_err(), "the refused operation used it up");
    assert_eq!(page.protection(), None);
    let used = page.hold("two");
    page.port.run(protect(Some(used))).unwrap();
    assert!(matches!(page.port.run(unprotect(Some(used))), Err(Refusal::Invalid { .. })));
    // Another connection cannot use this one's.
    let held = page.hold("two");
    let other = page.host.connect(Origin::User { view: ViewId("other".into()) }, WritePolicy::Commit);
    assert!(matches!(other.run(unprotect(Some(held))), Err(Refusal::Invalid { .. })));
    page.port.run(unprotect(Some(held))).unwrap();

    // A password needs its bytes, is text and is no longer than Excel takes.
    assert!(matches!(page.request(WorkbookRequest::HoldSecret, None).0, Message::Failure(_)));
    for bytes in [vec![0xff], vec![b'a'; 256]] {
        assert!(matches!(page.request(WorkbookRequest::HoldSecret, Some(bytes)).0, Message::Failure(_)));
    }
    page.hold(&"a".repeat(255));

    // One who may only look cannot protect.
    let looking = page.host.connect(Origin::User { view: ViewId("look".into()) }, WritePolicy::Look);
    assert_eq!(looking.run(protect(None)), Err(Refusal::PolicyRefused));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_7z17s__what_the_list_allows_succeeds_and_the_rest_is_refused() {
    let page = Page::with_cells();
    let sheet = page.sheet();
    let target = ProtectionTarget::Sheet(sheet);
    let rows = Area(key(sheet, 1, 1), key(sheet, 3, 1));
    let bold = || ModelChange::FormatCells {
        areas: vec![one(sheet, 1, 1)],
        format: Box::new(CellFormatting { bold: Some(true), ..Default::default() }),
    };
    let sort = || ModelChange::SortRows {
        selected: rows,
        keys: vec![RowSort { column: 0, descending: false }],
        header: false,
        case_sensitive: false,
        orders: Vec::new(),
    };
    let insert = |shift| ModelChange::InsertCells { selected: one(sheet, 6, 6), shift };
    let delete = |shift| ModelChange::DeleteCells { selected: one(sheet, 6, 6), shift };
    let hide_rows = || ModelChange::SetRowsHidden { sheet, bands: vec![(8, 8)], hidden: true };
    let hide_columns = || ModelChange::SetColumnsHidden { sheet, bands: vec![(8, 8)], hidden: true };
    let base = SheetAllowance::default();
    let cases: Vec<(&str, SheetAllowance, Box<dyn Fn() -> ModelChange>)> = vec![
        ("format cells", SheetAllowance { format_cells: true, ..base }, Box::new(bold)),
        ("format rows", SheetAllowance { format_rows: true, ..base }, Box::new(hide_rows)),
        ("format columns", SheetAllowance { format_columns: true, ..base }, Box::new(hide_columns)),
        ("insert rows", SheetAllowance { insert_rows: true, ..base }, Box::new(move || insert(InsertShift::EntireRow))),
        ("insert columns", SheetAllowance { insert_columns: true, ..base }, Box::new(move || insert(InsertShift::EntireColumn))),
    ];
    for (name, allowed, change) in &cases {
        page.protect(target, base, None).unwrap();
        assert!(page.commit(change()).is_err(), "{name} on a protected sheet");
        page.unprotect(target, None).unwrap();
        page.protect(target, *allowed, None).unwrap();
        assert_eq!(page.protection().unwrap().allowed, *allowed);
        page.commit(change()).unwrap_or_else(|reason| panic!("{name}: {reason:?}"));
        page.port.run(Operation::Undo).unwrap();
        page.unprotect(target, None).unwrap();
    }
    // Shifted cells move locked ones, so no item allows them; deleting and sorting take unlocked cells only.
    let all = SheetAllowance { insert_rows: true, insert_columns: true, delete_rows: true, delete_columns: true, sort: true, format_cells: true, ..base };
    page.protect(target, all, None).unwrap();
    for change in [insert(InsertShift::Down), delete(DeleteShift::Up), delete(DeleteShift::EntireRow), sort()] {
        assert!(page.commit(change.clone()).is_err(), "{change:?}");
    }
    page.unprotect(target, None).unwrap();
    let unlock = |areas| ModelChange::FormatCells {
        areas,
        format: Box::new(CellFormatting { locked: Some(false), ..Default::default() }),
    };
    page.commit(unlock(vec![rows, Area(key(sheet, 6, 1), key(sheet, 6, 16_384))])).unwrap();
    page.protect(target, all, None).unwrap();
    page.commit(sort()).unwrap();
    assert_eq!((page.input(1, 1), page.input(3, 1)), ("1".into(), "3".into()));
    page.commit(delete(DeleteShift::EntireRow)).unwrap();
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_7z17s__a_protected_structure_blocks_the_sheets_and_keeps_the_history() {
    let page = Page::with_cells();
    let depth = page.history();
    page.protect(ProtectionTarget::Structure, SheetAllowance::default(), Some("Book")).unwrap();
    assert_eq!(page.history(), depth);
    for page in [&page, &page.reopened()] {
        let sheet = page.sheet();
        assert_eq!(page.book().body.structure, Some(StructureProtection { password: true }));
        assert_eq!(page.protection(), None);
        for change in [
            ModelChange::CopySheet { sheet, before: None },
            ModelChange::MoveSheet { sheet, position: 1 },
            ModelChange::DeleteSheet { sheet, confirmed: true },
            ModelChange::RenameSheet { sheet, name: "Other".into() },
        ] {
            assert!(page.commit(change.clone()).is_err(), "{change:?}");
        }
        page.commit(ModelChange::Enter { at: key(sheet, 1, 1), text: "8".into(), over: false }).unwrap();
        let depth = page.history();
        assert_eq!(page.unprotect(ProtectionTarget::Structure, Some("book")), Err(WRONG));
        page.unprotect(ProtectionTarget::Structure, Some("Book")).unwrap();
        assert_eq!((page.history(), page.book().body.structure), (depth, None));
        page.commit(ModelChange::CopySheet { sheet, before: None }).unwrap();
    }
}

/// B2 and D4 are unlocked, as in the recording (docs/research/protection-2026-12-22, "Selecting on a protected sheet").
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_7z17s__selecting_stays_where_the_protection_lets_it() {
    use LimitedKey as K;
    let page = Page::with_cells();
    let sheet = page.sheet();
    let target = ProtectionTarget::Sheet(sheet);
    let seq = Cell::new(0);
    let click = |row, column| {
        seq.set(seq.get() + 1);
        let at = key(sheet, row, column);
        let target = SourceRef::Cells { sheet, areas: vec![Area(at, at)] };
        page.port.select(Selection { seq: 0, target, active: Some(at), grouped: Vec::new(), item: None }, seq.get())
    };
    let active = || page.host.with_session(SelectionCause::History, |book| {
        let at = book.selection().active.unwrap();
        (at.row(), at.column())
    });
    let press = |key| {
        page.port.navigate(Target::LimitedKey(key)).unwrap();
        active()
    };
    let refused = |result| assert!(matches!(result, Err(Refusal::Protected(_))), "{result:?}");

    click(7, 1).unwrap();
    page.protect(target, SheetAllowance::default(), None).unwrap();
    click(8, 1).unwrap();
    assert_eq!(active(), (8, 1), "both items on: any cell");
    page.unprotect(target, None).unwrap();

    // Select locked cells off: the selection leaves A8 for the first unlocked cell.
    page.protect(target, SheetAllowance { select_locked: false, ..Default::default() }, None).unwrap();
    assert_eq!(active(), (2, 2));
    refused(click(1, 1));
    refused(page.port.navigate(Target::Source(SourceRef::Cells { sheet, areas: vec![one(sheet, 1, 1)] })));
    assert_eq!(active(), (2, 2));
    click(4, 4).unwrap();
    click(2, 2).unwrap();
    for (forward, back) in [(K::Right, K::Left), (K::Down, K::Up), (K::Tab, K::BackTab), (K::Enter, K::BackEnter)] {
        assert_eq!((press(forward), press(back)), ((4, 4), (2, 2)), "{forward:?}");
    }
    assert_eq!((press(K::Tab), press(K::Tab)), ((4, 4), (2, 2)), "Tab goes round");
    page.unprotect(target, None).unwrap();

    // B2, D4, B6 and F2 unlocked: across the rows for Right and Tab, down the columns for Down and Enter.
    page.commit(ModelChange::FormatCells {
        areas: vec![one(sheet, 6, 2), one(sheet, 2, 6)],
        format: Box::new(CellFormatting { locked: Some(false), ..Default::default() }),
    }).unwrap();
    page.protect(target, SheetAllowance { select_locked: false, ..Default::default() }, None).unwrap();
    click(2, 2).unwrap();
    let keys = [K::Right, K::Tab, K::Up, K::BackEnter, K::Down, K::Enter, K::Left, K::BackTab];
    assert_eq!(keys.map(press), [(2, 6), (4, 4), (6, 2), (2, 2), (6, 2), (4, 4), (2, 6), (2, 2)]);
    page.unprotect(target, None).unwrap();

    // Both off: the selection stays on a locked cell, clicks and arrows do nothing.
    click(7, 1).unwrap();
    page.protect(target, SheetAllowance { select_locked: false, select_unlocked: false, ..Default::default() }, None).unwrap();
    assert_eq!(active(), (7, 1));
    refused(click(1, 1));
    refused(click(2, 2));
    for arrow in [K::Left, K::Right, K::Up, K::Down] {
        assert_eq!(press(arrow), (7, 1));
    }
    assert_eq!(press(K::Enter), (8, 1), "a locked cell too");
    assert_eq!(press(K::Tab), (2, 2));

    // The Name Box goes anywhere, whatever may be selected (dc-5m6h8, Excel 16.0.20625).
    for (row, column) in [(1, 1), (2, 2)] {
        page.port.navigate(Target::Typed(SourceRef::Cells { sheet, areas: vec![one(sheet, row, column)] })).unwrap();
        assert_eq!(active(), (row, column));
    }
}

/// With "Use AutoFilter" a person changes the choices of a filter and, by Filter by Selected Cell's Value, switches one
/// on; Data > Filter stays refused (docs/research/protection-2026-12-22). Links, notes and scenarios as in docs/plan/windows-evidence/mvf1.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_5m6h8__a_person_filters_links_and_annotates_where_the_list_allows_it() {
    let page = Page::with_cells();
    let sheet = page.sheet();
    let target = ProtectionTarget::Sheet(sheet);
    let list = Area(key(sheet, 1, 1), key(sheet, 3, 1));
    let toggle = || ModelChange::ToggleAutoFilter { selected: list };
    let only_two = || ModelChange::SetColumnFilter { at: key(sheet, 1, 1), values: vec!["2".into()], blank: false, clear: false };
    let clear = || ModelChange::ClearFilter { at: key(sheet, 1, 1) };
    let link = |row, column| ModelChange::SetCellHyperlink {
        at: key(sheet, row, column),
        target: HyperlinkTarget::External { address: "https://example.org".into(), location: None },
        display: None,
        tooltip: None,
    };
    let unlink = |row, column| ModelChange::Clear { areas: vec![one(sheet, row, column)], what: ClearWhat::Links };
    let note = || ModelChange::ReviewCell {
        at: key(sheet, 1, 1),
        change: ReviewChange::NewNote { author: "Reader".into(), text: "Look".into(), shown: false },
    };
    let rename = || ModelChange::EditScenario {
        scenario: ScenarioRef { sheet, name: "Low".into() },
        change: ScenarioChange::Rename { to: "High".into() },
    };
    let protected = |change: ModelChange| {
        let answer = page.commit(change.clone());
        assert!(matches!(answer, Err(Refusal::Protected(_))), "{change:?}: {answer:?}");
    };
    let choices = || {
        let entries = query::ColumnEntries { at: key(sheet, 1, 1), use_validation: true };
        page.port.ask(entries.request(), BUDGET)
    };
    page.commit(ModelChange::SaveScenarioCells {
        scenario: ScenarioRef { sheet, name: "Low".into() },
        areas: vec![one(sheet, 2, 1)],
    }).unwrap();

    let fixed = || {
        let answer = page.port.ask(query::Inventory { kinds: vec![InventoryKind::Scenarios] }.request(), BUDGET).unwrap();
        query::Inventory::decode(answer).unwrap().body.into_iter().map(|item| match item {
            InventoryItem::Scenario(scenario) => scenario.fixed,
            _ => panic!("a scenario"),
        }).collect::<Vec<_>>()
    };

    let base = SheetAllowance::default();
    let filter = SheetAllowance { filter: true, ..base };
    page.protect(target, filter, None).unwrap();
    protected(toggle());
    page.commit(ModelChange::FilterByCell { at: key(sheet, 2, 1), by: CellFilter::Value }).unwrap();
    page.unprotect(target, None).unwrap();
    page.commit(clear()).unwrap();

    page.protect(target, base, None).unwrap();
    let by_cell = || ModelChange::FilterByCell { at: key(sheet, 2, 1), by: CellFilter::Value };
    for change in [toggle(), only_two(), by_cell(), clear(), link(2, 2), note()] {
        protected(change);
    }
    assert!(matches!(choices(), Err(Refusal::Protected(_))));
    protected(rename());
    assert_eq!(fixed(), [true]);
    page.commit(ModelChange::Enter { at: key(sheet, 4, 4), text: "5".into(), over: false }).unwrap();
    page.commit(ModelChange::SaveScenarioCells {
        scenario: ScenarioRef { sheet, name: "Added".into() },
        areas: vec![one(sheet, 4, 4)],
    }).unwrap();
    page.unprotect(target, None).unwrap();

    page.protect(target, filter, None).unwrap();
    choices().unwrap();
    page.commit(only_two()).unwrap();
    let hidden = |row| page.host.with_session(SelectionCause::History, |book| {
        let filter = book.host().model().definitions().auto_filter(sheet.id()).unwrap();
        filter.filtered_rows.contains(&row)
    });
    assert!(hidden(2) && !hidden(3));
    protected(ModelChange::ReapplyFilter { at: key(sheet, 1, 1) });
    protected(clear());
    page.commit(ModelChange::FilterByCell { at: key(sheet, 2, 1), by: CellFilter::Value }).unwrap();
    assert!(!hidden(2) && hidden(3));
    protected(toggle());
    page.unprotect(target, None).unwrap();

    page.protect(target, SheetAllowance { insert_hyperlinks: true, objects: true, scenarios: true, ..base }, None).unwrap();
    page.commit(link(2, 2)).unwrap();
    page.commit(unlink(2, 2)).unwrap();
    protected(link(2, 1));
    protected(unlink(2, 1));
    page.commit(note()).unwrap();
    page.commit(ModelChange::Clear { areas: vec![one(sheet, 1, 1)], what: ClearWhat::Notes }).unwrap();
    assert_eq!(fixed(), [false, false]);
    page.commit(rename()).unwrap();
}

/// A person's paste and Clear All touch only the content of unlocked cells (commands.tsv in
/// docs/research/protection-2026-12-22). A macro's paste brings the format (mvf1).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_5m6h8__a_paste_or_clear_all_on_a_protected_sheet_leaves_the_format() {
    let page = Page::with_cells();
    let sheet = page.sheet();
    page.commit(ModelChange::FormatCells {
        areas: vec![one(sheet, 1, 1)],
        format: Box::new(CellFormatting { bold: Some(true), ..Default::default() }),
    }).unwrap();
    page.protect(ProtectionTarget::Sheet(sheet), SheetAllowance::default(), None).unwrap();
    let workbook = page.book().stamp.workbook;
    page.port.run(Operation::CopyCells { workbook, copy: 1, from: one(sheet, 1, 1) }).unwrap();
    let paste = |row, column, part| page.commit(ModelChange::PasteCopied {
        copy: 1,
        to: one(sheet, row, column),
        contents: PasteContents::Special { part, transpose: false, skip_blanks: false, arithmetic: None },
    });
    assert!(paste(2, 1, PastePart::All).is_err());
    paste(2, 2, PastePart::All).unwrap();
    paste(4, 4, PastePart::Formats).unwrap();
    assert!(paste(2, 1, PastePart::Formats).is_err());
    assert_eq!(page.input(2, 2), "3");
    page.commit(ModelChange::Clear { areas: vec![one(sheet, 2, 2)], what: ClearWhat::All }).unwrap();
    assert_eq!(page.input(2, 2), "");
    for (row, column, what) in [(2, 1, ClearWhat::All), (2, 2, ClearWhat::Formats)] {
        let refused = page.commit(ModelChange::Clear { areas: vec![one(sheet, row, column)], what });
        assert!(matches!(refused, Err(Refusal::Protected(_))), "{refused:?}");
    }
    page.host.with_session(SelectionCause::History, |book| {
        let host = book.host();
        for (row, column) in [(2, 2), (4, 4)] {
            let at = key(sheet, row, column);
            let at = calc_host::value::CellKey::new(sheet.id(), at.2, at.3).unwrap();
            assert_ne!(host.cell_style(at), host.cell_style(calc_host::value::CellKey::new(sheet.id(), 1, 1).unwrap()));
            assert!(!host.style_is_locked(host.cell_style(at)));
        }
    });
}

/// With "Format cells" ticked, a paste brings the format but not the lock, and Clear All, Clear Formats and Remove
/// Hyperlinks leave the cell locked (commands2.tsv in docs/research/protection-2026-12-22).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_5m6h8__a_paste_with_format_cells_ticked_keeps_the_cell_unlocked_and_a_clear_locks_it() {
    let page = Page::with_cells();
    let sheet = page.sheet();
    let format = |row, column, format| page.commit(ModelChange::FormatCells {
        areas: vec![one(sheet, row, column)],
        format: Box::new(format),
    }).unwrap();
    // The source is bold and locked. B2 and D4 are unlocked, and B2 is italic.
    format(6, 2, CellFormatting { locked: Some(false), ..Default::default() });
    format(1, 1, CellFormatting { bold: Some(true), ..Default::default() });
    format(2, 2, CellFormatting { italic: Some(true), ..Default::default() });
    let allow = SheetAllowance { format_cells: true, insert_hyperlinks: true, ..Default::default() };
    page.protect(ProtectionTarget::Sheet(sheet), allow, None).unwrap();
    let workbook = page.book().stamp.workbook;
    page.port.run(Operation::CopyCells { workbook, copy: 1, from: one(sheet, 1, 1) }).unwrap();
    // Whether the cell is locked, and whether its format is anything but the default one.
    let state = |row, column| {
        let mut read = None;
        page.host.with_session(SelectionCause::History, |book| {
            let (host, at) = (book.host(), calc_host::value::CellKey::new(sheet.id(), row, column).unwrap());
            let style = host.cell_style(at);
            read = Some((host.style_is_locked(style), host.styles().cell_formats[style as usize].font_id.unwrap_or(0) != 0));
        });
        read.unwrap()
    };
    let clear = |row, column, what| page.commit(ModelChange::Clear { areas: vec![one(sheet, row, column)], what }).unwrap();
    for (row, column, part) in [(2, 2, PastePart::All), (4, 4, PastePart::Formats)] {
        page.commit(ModelChange::PasteCopied {
            copy: 1,
            to: one(sheet, row, column),
            contents: PasteContents::Special { part, transpose: false, skip_blanks: false, arithmetic: None },
        }).unwrap();
        assert_eq!(state(row, column), (false, true));
    }
    // Format Painter, unlike Paste Formatting, brings the lock.
    let paint = |row, column| page.commit(ModelChange::PasteCopied {
        copy: 1,
        to: one(sheet, row, column),
        contents: PasteContents::Special { part: PastePart::Painted, transpose: false, skip_blanks: false, arithmetic: None },
    });
    paint(6, 2).unwrap();
    assert_eq!(state(6, 2), (true, true));
    assert!(paint(2, 1).is_err());
    assert_eq!(page.input(2, 2), "3");
    clear(2, 2, ClearWhat::All);
    assert_eq!((page.input(2, 2).as_str(), state(2, 2)), ("", (true, false)));
    page.commit(ModelChange::SetCellHyperlink {
        at: key(sheet, 4, 4),
        target: HyperlinkTarget::External { address: "https://example.org".into(), location: None },
        display: None,
        tooltip: None,
    }).unwrap();
    clear(4, 4, ClearWhat::LinksAndFormats);
    assert_eq!(state(4, 4), (true, false));
}

/// A PivotTable at M3 of the units by region, over A1:B4.
fn with_pivot() -> Page {
    let page = Page::open(blank_package());
    let sheet = page.sheet();
    for (row, region, units) in [(1, "Region", "Units"), (2, "West", "2"), (3, "East", "5"), (4, "West", "7")] {
        page.commit(ModelChange::Enter { at: key(sheet, row, 1), text: region.into(), over: false }).unwrap();
        page.commit(ModelChange::Enter { at: key(sheet, row, 2), text: units.into(), over: false }).unwrap();
    }
    page.host.with_session(SelectionCause::Open, |book| {
        let revision = book.host().revision().get();
        let source = Area(key(sheet, 1, 1), key(sheet, 4, 2)).area().unwrap();
        let receipt = book.dispatch(calc_host::SkinIntent::Command(calc_host::WorkbookCommand::PivotCreate {
            revision, source, destination: "M3".into(), row: 0, value: 1, subtotal: "sum".into(),
        }));
        assert!(receipt.accepted(), "{receipt:?}");
    });
    page
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_5m6h8__a_pivot_tables_arrow_works_on_a_protected_sheet_with_use_pivottable() {
    let page = with_pivot();
    let sheet = page.sheet();
    let geometry = query::Geometry { sheet };
    let arrows = query::Geometry::decode(page.port.ask(geometry.request(), BUDGET).unwrap()).unwrap().body.pivot_arrows;
    let [at] = arrows[..] else { panic!("{arrows:?}") };
    let list = || {
        let items = query::PivotItemsAt { at, field: None };
        page.port.ask(items.request(), BUDGET)
            .map(|answer| query::PivotItemsAt::decode(answer).unwrap().body)
    };
    let filter = |shown: &[u32]| page.commit(ModelChange::FilterPivot { at, field: 0, shown: shown.to_vec() });
    let items = list().unwrap();
    assert_eq!(items.fields, [(0, "Region".to_owned())]);
    assert_eq!(items.items.iter().map(|item| (item.1.as_str(), item.2)).collect::<Vec<_>>(), [("East", true), ("West", true)]);
    let (east, west) = (items.items[0].0, items.items[1].0);
    assert!(filter(&[]).is_err());

    // Without the option neither the list nor the choice; with it both, over locked cells.
    page.protect(ProtectionTarget::Sheet(sheet), SheetAllowance::default(), None).unwrap();
    assert!(matches!(list(), Err(Refusal::Protected(_))));
    assert!(matches!(filter(&[east]), Err(Refusal::Protected(_))));
    page.unprotect(ProtectionTarget::Sheet(sheet), None).unwrap();
    page.protect(ProtectionTarget::Sheet(sheet), SheetAllowance { pivot: true, ..Default::default() }, None).unwrap();
    filter(&[east]).unwrap();
    assert_eq!(list().unwrap().items.iter().map(|item| item.2).collect::<Vec<_>>(), [true, false]);
    let labels_of = |page: &Page| {
        let at = |row| Key(page.sheet().0, page.sheet().1, row, at.3);
        let cells = query::Cells { interest: Interest::Area(Area(at(4), at(9))) };
        let cells = query::Cells::decode(page.port.ask(cells.request(), BUDGET).unwrap()).unwrap().body.cells;
        cells.into_iter().map(|cell| cell.text).filter(|text| !text.is_empty()).collect::<Vec<_>>()
    };
    let labels = || labels_of(&page);
    assert_eq!(labels(), ["East", "Grand Total"]);
    assert_eq!((page.input(at.2 + 1, at.3), page.input(at.2 + 1, at.3 + 1)), ("East".into(), "5".into()), "the formula bar");
    // Refresh is grey in Excel with the option too.
    let refresh = ModelChange::RefreshPivot { at, expected: page.book().stamp };
    assert!(matches!(page.commit(refresh), Err(Refusal::Protected(_))));

    page.host.with_session(SelectionCause::History, |book| {
        assert!(book.dispatch(calc_host::SkinIntent::Undo).accepted());
    });
    assert_eq!(labels(), ["East", "West", "Grand Total"]);
    filter(&[west]).unwrap();
    assert_eq!(labels_of(&page.reopened()), ["West", "Grand Total"]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_b4k8c__a_double_click_on_a_pivot_tables_value_puts_its_rows_on_a_new_sheet() {
    let page = with_pivot();
    let sheet = page.sheet();
    let geometry = query::Geometry { sheet };
    let table = query::Geometry::decode(page.port.ask(geometry.request(), BUDGET).unwrap()).unwrap().body.pivot_tables;
    let [Area(corner, _)] = table[..] else { panic!("{table:?}") };
    let at = |row: u32, column: u32| key(sheet, corner.2 + row, corner.3 + column);
    let columns = |at: Key| {
        let detail = query::PivotDetailAt { at };
        page.port.ask(detail.request(), BUDGET).map(|answer| query::PivotDetailAt::decode(answer).unwrap().body)
    };
    let show = |at: Key| page.commit(ModelChange::ShowPivotDetail { at, widths: vec![9.0, 10.0] });
    let names = |page: &Page| page.book().body.sheets.iter().map(|sheet| sheet.name.clone()).collect::<Vec<_>>();
    let before = names(&page);

    // West: two rows. The corner does nothing, and a label asks for a field.
    let west = columns(at(2, 1)).unwrap().unwrap();
    let texts = |contents: &calc_skin::AutoFitContents| {
        contents.samples.iter().map(|sample| (sample.band, sample.text.clone())).collect::<Vec<_>>()
    };
    assert_eq!(texts(&west.headers), [(1, "Region".to_owned()), (2, "Units".to_owned())]);
    assert_eq!(texts(&west.rows), [(1, "West".to_owned()), (2, "2".to_owned()), (2, "7".to_owned())]);
    assert!(!west.empty);
    assert_eq!(columns(at(0, 0)).unwrap(), None);
    assert!(matches!(columns(at(2, 0)), Err(Refusal::NotModelled { .. })));

    // Without "Use PivotTable" nothing happens, and nothing is said.
    page.protect(ProtectionTarget::Sheet(sheet), SheetAllowance::default(), None).unwrap();
    assert_eq!(columns(at(2, 1)).unwrap(), None);
    assert!(matches!(show(at(2, 1)), Err(Refusal::Protected(_))));
    page.unprotect(ProtectionTarget::Sheet(sheet), None).unwrap();
    page.protect(ProtectionTarget::Sheet(sheet), SheetAllowance { pivot: true, ..Default::default() }, None).unwrap();
    show(at(2, 1)).unwrap();
    assert_eq!(names(&page), [vec!["Detail1".to_owned()], before.clone()].concat());

    let detail = page.sheet();
    let selected = page.host.with_session(SelectionCause::Open, |book| {
        let selection = book.selection();
        (selection.active.map(Key::of), selection.areas.iter().map(|area| Area::of(*area)).collect::<Vec<_>>())
    });
    assert_eq!(selected, (Some(key(detail, 3, 1)), vec![Area(key(detail, 3, 1), key(detail, 5, 2))]));
    assert_eq!([page.input(1, 1), page.input(3, 2), page.input(4, 2), page.input(5, 2)],
        ["Details for Sum of Units - Region: West", "Units", "2", "7"]);
    assert_eq!(page.reopened().input(5, 2), "7");
    page.host.with_session(SelectionCause::History, |book| {
        assert!(book.dispatch(calc_host::SkinIntent::Undo).accepted());
    });
    assert_eq!(names(&page), before);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_b4k8c__a_double_click_on_a_label_offers_the_other_fields_and_then_opens_and_closes_it() {
    let page = with_pivot();
    let sheet = page.sheet();
    let geometry = query::Geometry { sheet };
    let table = query::Geometry::decode(page.port.ask(geometry.request(), BUDGET).unwrap()).unwrap().body.pivot_tables;
    let corner = table[0].0;
    let at = |row: u32| key(sheet, corner.2 + row, corner.3);
    let label = |at: Key| {
        let label = query::PivotLabelAt { at };
        query::PivotLabelAt::decode(page.port.ask(label.request(), BUDGET).unwrap()).unwrap().body
    };
    let texts = || (1..=5).map(|row| page.input(corner.2 + row, corner.3)).collect::<Vec<_>>();
    assert_eq!(label(at(0)), None);
    assert_eq!(label(at(3)), None, "the grand total");
    let west = label(at(2)).unwrap();
    assert_eq!((west.expanded, west.fields), (None, vec![(1, "Units".to_owned())]));

    let add = ModelChange::AddPivotInnerField { at: at(2), field: 1 };
    page.protect(ProtectionTarget::Sheet(sheet), SheetAllowance::default(), None).unwrap();
    assert_eq!(label(at(2)), None);
    assert!(matches!(page.commit(add.clone()), Err(Refusal::Protected(_))));
    page.unprotect(ProtectionTarget::Sheet(sheet), None).unwrap();
    page.protect(ProtectionTarget::Sheet(sheet), SheetAllowance { pivot: true, ..Default::default() }, None).unwrap();
    page.commit(add).unwrap();
    assert_eq!(texts(), ["East", "West", "2", "7", "Grand Total"]);
    assert_eq!([label(at(1)), label(at(2))].map(|label| label.unwrap().expanded), [Some(false), Some(true)]);
    let cells = query::Cells { interest: Interest::Area(Area(at(1), at(5))) };
    let cells = query::Cells::decode(page.port.ask(cells.request(), BUDGET).unwrap()).unwrap().body.cells;
    let buttons: Vec<_> = cells.iter().map(|cell| cell.mark.as_ref().and_then(|mark| mark.expander)).collect();
    let room = Some(PivotExpander::Room);
    assert_eq!(buttons, [Some(PivotExpander::Collapsed), Some(PivotExpander::Expanded), room, room, None]);
    page.commit(ModelChange::ExpandPivotItem { at: at(1), expand: true }).unwrap();
    assert_eq!(texts(), ["East", "5", "West", "2", "7"]);
    page.commit(ModelChange::ExpandPivotItem { at: at(3), expand: false }).unwrap();
    assert_eq!(texts(), ["East", "5", "West", "Grand Total", ""]);
    page.host.with_session(SelectionCause::History, |book| {
        for _ in 0..3 {
            assert!(book.dispatch(calc_host::SkinIntent::Undo).accepted());
        }
    });
    assert_eq!(texts(), ["East", "West", "Grand Total", "", ""]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_x8cb5__ranges_of_a_protected_sheet_open_to_everyone_or_with_their_password() {
    let page = Page::with_cells();
    let sheet = page.sheet();
    let workbook = page.book().stamp.workbook;
    let area = |row: u32, column: u32, last_row: u32| Area(key(sheet, row, column), key(sheet, last_row, column));
    let change = |range: Option<&str>, to: Option<(&str, Vec<Area>, bool)>, password: Option<&str>| {
        let credential = password.map(|password| page.hold(password));
        let to = to.map(|(name, areas, keep_password)| EditRangeChange { name: name.into(), areas, keep_password });
        page.port.run(Operation::ChangeEditRange { workbook, sheet, range: range.map(Into::into), to, credential })
    };
    let ranges = |page: &Page| page.book().body.sheets[0].edit_ranges.clone();
    let enter = |page: &Page, row: u32, column: u32, text: &str| {
        page.commit(ModelChange::Enter { at: key(page.sheet(), row, column), text: text.into(), over: false })
    };
    let protect = |page: &Page| page.protect(ProtectionTarget::Sheet(page.sheet()), SheetAllowance::default(), None).unwrap();

    change(None, Some(("Totals", vec![area(5, 1, 8)], false)), None).unwrap();
    change(None, Some(("Prices", vec![area(5, 2, 8), area(5, 4, 6)], false)), Some("Sesame")).unwrap();
    for (name, areas) in [("prices", vec![area(1, 6, 1)]), ("1st", vec![area(1, 6, 1)]), ("", vec![area(1, 6, 1)]), ("None", vec![])] {
        assert!(change(None, Some((name, areas, false)), None).is_err(), "{name}");
    }
    assert!(change(Some("Nothing"), None, None).is_err());
    let expected = [
        EditRange { name: "Totals".into(), areas: vec![area(5, 1, 8)], password: false, open: true },
        EditRange { name: "Prices".into(), areas: vec![area(5, 2, 8), area(5, 4, 6)], password: true, open: false },
    ];
    assert_eq!(ranges(&page), expected);

    // The ranges follow rows put in above them and inside them.
    page.commit(ModelChange::InsertCells { selected: area(2, 1, 2), shift: InsertShift::EntireRow }).unwrap();
    assert_eq!(ranges(&page)[0].areas, [area(6, 1, 9)]);
    page.port.run(Operation::Undo).unwrap();
    assert_eq!(ranges(&page), expected);

    protect(&page);
    assert!(change(Some("Totals"), None, None).is_err(), "a protected sheet keeps its ranges");
    enter(&page, 5, 1, "11").unwrap();
    assert!(matches!(enter(&page, 5, 2, "12"), Err(Refusal::Protected(_))));
    assert!(matches!(enter(&page, 9, 1, "13"), Err(Refusal::Protected(_))));
    let unlock = |page: &Page, name: &str, password: &str| {
        let (workbook, sheet, credential) = (page.book().stamp.workbook, page.sheet(), page.hold(password));
        page.port.run(Operation::UnlockRange { workbook, sheet, range: name.into(), credential })
    };
    assert_eq!(unlock(&page, "Prices", "sesame"), Err(WRONG));
    assert!(unlock(&page, "Nothing", "Sesame").is_err());
    unlock(&page, "Prices", "Sesame").unwrap();
    assert!(ranges(&page)[1].open);
    enter(&page, 5, 2, "12").unwrap();
    // An edit over an open range and other locked cells is refused.
    let clear = |areas| page.commit(ModelChange::ClearContents { areas });
    assert!(clear(vec![area(5, 1, 9)]).is_err());
    clear(vec![area(5, 1, 6), area(5, 2, 6)]).unwrap();

    // The file keeps them, and asks for the password again.
    let again = page.reopened();
    assert_eq!(ranges(&again), ranges(&page).into_iter().map(|range| EditRange { open: !range.password, ..range }).map(|mut range| {
        let sheet = again.sheet();
        for Area(first, last) in &mut range.areas {
            (*first, *last) = (key(sheet, first.2, first.3), key(sheet, last.2, last.3));
        }
        range
    }).collect::<Vec<_>>());
    enter(&again, 5, 1, "14").unwrap();
    assert!(enter(&again, 5, 2, "15").is_err());
    unlock(&again, "prices", "Sesame").unwrap();
    enter(&again, 5, 2, "15").unwrap();

    // Protecting again closes them; a change can keep the password or take it away.
    let target = ProtectionTarget::Sheet(sheet);
    page.unprotect(target, None).unwrap();
    change(Some("Prices"), Some(("Costs", vec![area(5, 2, 5)], true)), None).unwrap();
    protect(&page);
    assert_eq!(ranges(&page)[1], EditRange { name: "Costs".into(), areas: vec![area(5, 2, 5)], password: true, open: false });
    page.unprotect(target, None).unwrap();
    change(Some("Costs"), Some(("Costs", vec![area(5, 2, 5)], false)), None).unwrap();
    change(Some("Totals"), None, None).unwrap();
    assert_eq!(ranges(&page), [EditRange { name: "Costs".into(), areas: vec![area(5, 2, 5)], password: false, open: true }]);
}

/// A file saved with a password to open: the host asks for the password, refuses another one, and opens with it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_file_with_a_password_opens_with_the_held_one() {
    const FILE: &[u8] = include_bytes!("../../calc-doc/tests/fixtures/encrypted/agile.xlsx");
    let page = Page::open(blank_package());
    let open = |password: Option<&str>| {
        if let Some(password) = password {
            page.request(WorkbookRequest::HoldSecret, Some(password.as_bytes().to_vec()));
        }
        page.request(WorkbookRequest::Open { name: "Secret.xlsx".into() }, Some(FILE.to_vec())).0
    };
    assert_eq!(open(None), Message::Failure(Refusal::PasswordNeeded));
    assert_eq!(open(Some("password")), Message::Failure(WRONG));
    // The refused password isn't kept for the next try.
    assert_eq!(open(None), Message::Failure(Refusal::PasswordNeeded));
    assert!(matches!(open(Some("p\u{e4}ssw\u{f6}rd")), Message::WorkbookReply(WorkbookReply::Stamp(_))));
    // The copy the page downloads needs the password too.
    let (_, copy) = page.request(WorkbookRequest::SaveCopy { workbook: page.book().stamp.workbook }, None);
    let copy = copy.expect("a copy");
    let source = std::sync::Arc::new(calc_host::MemorySource::new(copy));
    assert_eq!(
        calc_host::HostState::open(source, &calc_host::OpenPolicy::default(), calc_host::HostOptions::default()).err(),
        Some(calc_host::OpenFailure::Package(calc_host::OpenError::PasswordRequired))
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn the_password_of_the_structure_is_checked_and_the_protection_stays() {
    let page = Page::with_cells();
    let check = |password: Option<&str>| {
        let credential = password.map(|password| page.hold(password));
        page.port.run(Operation::CheckStructurePassword { workbook: page.book().stamp.workbook, credential })
    };
    check(None).unwrap();
    page.protect(ProtectionTarget::Structure, SheetAllowance::default(), Some("Open sesame")).unwrap();
    let before = (page.book().stamp, page.history());
    assert_eq!(check(Some("open sesame")), Err(WRONG));
    assert!(check(None).is_err());
    check(Some("Open sesame")).unwrap();
    assert_eq!((page.book().stamp, page.history()), before);
    assert!(page.book().body.structure.is_some_and(|held| held.password));
    assert_eq!(page.unprotect(ProtectionTarget::Structure, Some("open sesame")), Err(WRONG));
}
