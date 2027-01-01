//! Workbook event positions through the application host route. P22's broader Excel
//! event/reentry matrix remains unrecorded; these controls establish the DNA route.
use calc_host::value::{CellKey, GridArea, SheetId};
use calc_host::{
    BeforeSaveOutcome, CalcMode, CellEdit, CellInput, ExcelSaveContext, FiniteNumber, HostOptions,
    HostProgress, HostSession, HostState, Interest, MemorySource, OpenPolicy, ProjectedValue,
    ProjectionRequest, SaveFailed, SaveOperation, SavePolicy, SkinIntent, WorkBudget,
    WorkbookEventHandler, project,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
};
#[path = "../../calc-engine/tests/fixtures/seven_cell_async.rs"]
mod async_provider;

fn book() -> HostSession {
    HostSession::open(
        Arc::new(MemorySource::new(calc_host::blank_package())),
        &OpenPolicy::default(),
        HostOptions {
            calc_mode: Some(CalcMode::Manual),
            ..Default::default()
        },
    )
    .unwrap()
}
fn cell(book: &HostSession, column: u32) -> CellKey {
    CellKey::new(book.host().sheets()[0].id(), 1, column).unwrap()
}
fn enter(book: &mut HostSession, column: u32, text: &str) {
    let at = cell(book, column);
    let r = book.dispatch(SkinIntent::EnterCell {
        at,
        text: text.into(),
    });
    assert!(r.accepted(), "{:?}", r.error);
}
fn number(host: &HostState, at: CellKey) -> Option<f64> {
    match project(host, &ProjectionRequest { cells: vec![at] })
        .unwrap()
        .cells()[0]
        .value()
    {
        ProjectedValue::Literal(v) | ProjectedValue::Calculated { value: v, .. } => v.as_number(),
        ProjectedValue::Stale(v) => v.last_value().and_then(|v| v.as_number()),
        _ => None,
    }
}

struct NativeProbe {
    log: Rc<RefCell<Vec<String>>>,
    targets: RefCell<Vec<Vec<GridArea>>>,
    switch: RefCell<Option<Rc<Cell<bool>>>>,
}
impl calc_host::WorkbookEventObserver for NativeProbe {
    fn context_changed(&self, session: &HostSession) {
        *self.switch.borrow_mut() = Some(session.workbook_events_switch());
    }
    fn worksheet_change(
        &self,
        _: &mut HostSession,
        _: SheetId,
        target: &[GridArea],
    ) -> Result<(), String> {
        self.log
            .borrow_mut()
            .push(format!("native {}", target[0].first().column()));
        self.targets.borrow_mut().push(target.to_vec());
        Ok(())
    }
    fn after_calculate(&self, _: &mut HostSession) -> Result<(), String> {
        self.log.borrow_mut().push("after".into());
        Ok(())
    }
}
struct NestedChange(Rc<RefCell<Vec<String>>>);
impl WorkbookEventHandler for NestedChange {
    fn worksheet_change(
        &self,
        session: &mut HostSession,
        _: SheetId,
        target: &[GridArea],
    ) -> Result<(), String> {
        let column = target[0].first().column();
        self.0.borrow_mut().push(format!("vba {column}"));
        if column == 1 {
            enter(session, 3, "7");
        }
        Ok(())
    }
    fn worksheet_calculate(&self, _: &mut HostSession, _: SheetId) -> Result<(), String> {
        Ok(())
    }
    fn before_save(
        &self,
        _: &mut HostSession,
        _: SaveOperation,
    ) -> Result<BeforeSaveOutcome, String> {
        Ok(BeforeSaveOutcome::default())
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn native_observer_follows_nested_vba_and_preserves_all_committed_areas() {
    let mut session = book();
    let log = Rc::new(RefCell::new(Vec::new()));
    let native = Rc::new(NativeProbe {
        log: log.clone(),
        targets: RefCell::default(),
        switch: RefCell::default(),
    });
    session.set_workbook_event_observer(Some(native.clone()));
    session.set_workbook_event_handler(Some(Rc::new(NestedChange(log.clone()))));
    enter(&mut session, 1, "4");
    assert_eq!(&*log.borrow(), &["vba 1", "vba 3", "native 3", "native 1"]);
    session.set_workbook_event_handler(None);
    native.targets.borrow_mut().clear();
    let sheet = cell(&session, 1).sheet();
    let edits = [(2, 2), (2, 3), (3, 2), (3, 3), (8, 6)]
        .into_iter()
        .map(|(row, column)| CellEdit::Set {
            at: CellKey::new(sheet, row, column).unwrap(),
            input: CellInput::Number(FiniteNumber::new(2.).unwrap()),
        })
        .collect();
    assert!(session.dispatch(SkinIntent::Edit { edits }).accepted());
    let targets = native.targets.borrow();
    assert_eq!(targets.len(), 1);
    assert_eq!(targets[0].len(), 2);
    assert_eq!(targets[0].iter().map(|a| a.cell_count()).sum::<u64>(), 5);
    drop(targets);
    native.switch.borrow().as_ref().unwrap().set(false);
    assert!(!session.workbook_events_enabled());
    enter(&mut session, 7, "9");
    assert_eq!(native.targets.borrow().len(), 1);
    session.set_workbook_events_enabled(true);
    assert!(native.switch.borrow().as_ref().unwrap().get());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn native_after_calculate_waits_for_completion_and_includes_clean_commands() {
    let mut session = book();
    enter(&mut session, 1, "=1");
    enter(&mut session, 2, "=A1+1");
    let log = Rc::new(RefCell::new(Vec::new()));
    session.set_workbook_event_observer(Some(Rc::new(NativeProbe {
        log: log.clone(),
        targets: RefCell::default(),
        switch: RefCell::default(),
    })));
    session.set_calculation_budget(WorkBudget::evaluations(1));
    session.dispatch(SkinIntent::Recalculate);
    while session.has_pending_calculation() {
        assert!(log.borrow().is_empty());
        session.advance_calculation();
    }
    assert_eq!(&*log.borrow(), &["after"]);
    session.dispatch(SkinIntent::Recalculate);
    while session.has_pending_calculation() {
        session.advance_calculation();
    }
    assert_eq!(&*log.borrow(), &["after", "after"]);
    session.set_workbook_events_enabled(false);
    session.dispatch(SkinIntent::Recalculate);
    while session.has_pending_calculation() {
        session.advance_calculation();
    }
    assert_eq!(log.borrow().len(), 2);
}

/// dc-1nbp.3.1: AfterCalculate follows a calculation that ran. A pass nobody asked for that calculated no
/// formula (what the desktop app's tick can start after an add-in loads) raises none; an edit and Calculate Now do.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn native_after_calculate_follows_only_a_calculation_that_ran() {
    let mut session = HostSession::open(
        Arc::new(MemorySource::new(calc_host::blank_package())),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    let log = Rc::new(RefCell::new(Vec::new()));
    session.set_workbook_event_observer(Some(Rc::new(NativeProbe {
        log: log.clone(),
        targets: RefCell::default(),
        switch: RefCell::default(),
    })));
    let settle = |session: &mut HostSession| {
        while session.has_pending_calculation() {
            session.advance_calculation();
        }
    };
    enter(&mut session, 1, "=1");
    settle(&mut session);
    let after =
        |log: &Rc<RefCell<Vec<String>>>| log.borrow().iter().filter(|e| *e == "after").count();
    let at_rest = after(&log);
    assert!(
        at_rest >= 1,
        "an edit that calculated a formula raises it: {:?}",
        log.borrow()
    );
    // Ticks with nothing to do raise nothing.
    for _ in 0..50 {
        session.advance_calculation();
        settle(&mut session);
    }
    assert_eq!(after(&log), at_rest);
    // A reload of the callables with no formula calling any: nothing calculated and no change since.
    session.set_user_functions(calc_host::CallableTable::new());
    for _ in 0..50 {
        session.advance_calculation();
        settle(&mut session);
    }
    assert!(after(&log) <= at_rest + 1, "{:?}", log.borrow());
    let before = after(&log);
    // Calculate Now with nothing to calculate was asked for: it raises one.
    session.dispatch(SkinIntent::Recalculate);
    settle(&mut session);
    assert_eq!(after(&log), before + 1);
}

/// dc-1nbp.3.1: Excel 16.0.20527's native grid entry of B3 `=X0.Hello("single")` raised
/// SheetCalculate, AfterCalculate, then SheetChange (ww8, appevents-native). A person's formula
/// entry in Automatic raises AfterCalculate before SheetChange, and so does a value entry once the
/// workbook holds a formula (the rule of the test below).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn native_entry_raises_after_calculate_before_its_sheet_change() {
    let mut session = HostSession::open(
        Arc::new(MemorySource::new(calc_host::blank_package())),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    let log = Rc::new(RefCell::new(Vec::new()));
    session.set_workbook_event_observer(Some(Rc::new(NativeProbe {
        log: log.clone(),
        targets: RefCell::default(),
        switch: RefCell::default(),
    })));
    enter(&mut session, 2, "=1+1");
    while session.has_pending_calculation() {
        session.advance_calculation();
    }
    assert_eq!(&*log.borrow(), &["after", "native 2"]);
    log.borrow_mut().clear();
    enter(&mut session, 5, "note");
    assert_eq!(&*log.borrow(), &["after", "native 5"]);
}

/// dc-1nbp.3.1 (b): the Excel-DNA X0 trace's first write (A1 = 7, a sheet with no formula) raises SheetChange and no
/// AfterCalculate; a write that recalculates a formula raises AfterCalculate; and once the workbook holds a formula a value
/// write with nothing dependent raises one too, before its SheetChange (the xlOil X4 reads 5, 8, 11, 12, 13, 16 and the
/// X0 trace's later value writes). A new revision in a workbook with no formula is not a calculation.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn native_automation_value_write_raises_after_calculate_once_the_workbook_has_a_formula() {
    let mut session = book();
    let log = Rc::new(RefCell::new(Vec::new()));
    session.set_workbook_event_observer(Some(Rc::new(NativeProbe {
        log: log.clone(),
        targets: RefCell::default(),
        switch: RefCell::default(),
    })));
    assert!(
        session
            .dispatch(SkinIntent::SetCalcMode(CalcMode::Automatic))
            .accepted()
    );
    let write = |session: &mut HostSession, column: u32, text: &str| {
        let at = cell(session, column);
        let receipt = session.dispatch_from(
            calc_host::CommandIngress::Automation,
            SkinIntent::EnterCell {
                at,
                text: text.into(),
            },
        );
        assert!(receipt.accepted());
        while session.has_pending_calculation() {
            session.advance_calculation();
        }
    };
    write(&mut session, 2, "7");
    assert_eq!(*log.borrow(), vec!["native 2".to_string()]);
    log.borrow_mut().clear();
    write(&mut session, 3, "=B1+1");
    assert_eq!(
        log.borrow().iter().filter(|e| *e == "after").count(),
        1,
        "{:?}",
        log.borrow()
    );
    log.borrow_mut().clear();
    write(&mut session, 5, "9");
    assert_eq!(
        *log.borrow(),
        vec!["after".to_string(), "native 5".to_string()]
    );
    // With events off (the controller's EnableEvents = False) the write raises nothing; switched on again the next one does.
    log.borrow_mut().clear();
    session.set_workbook_events_enabled(false);
    write(&mut session, 5, "10");
    assert!(log.borrow().is_empty(), "{:?}", log.borrow());
    session.set_workbook_events_enabled(true);
    write(&mut session, 5, "11");
    assert_eq!(
        *log.borrow(),
        vec!["after".to_string(), "native 5".to_string()]
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn native_file_identity_follows_save_as_without_becoming_cell_history() {
    let mut session = book();
    session.set_file_identity("Named.xlsx", false);
    session.set_file_location(r"C:\Models\Named.xlsx".into());
    enter(&mut session, 1, "7");
    session.set_workbook_events_enabled(false);
    session.set_file_identity("Saved.xlsx", false);
    assert_eq!(session.file_full_name(), "Saved.xlsx");
    session.set_file_location(r"D:\Other\Saved.xlsx".into());
    assert!(session.dispatch(SkinIntent::Undo).accepted());
    assert_eq!(session.file_full_name(), r"D:\Other\Saved.xlsx");
    assert_eq!(
        session.host().model().definitions().workbook_name(),
        Some("Saved.xlsx")
    );
    // A save of the same file keeps the native location, including when macros change.
    session.set_file_identity("Saved.xlsx", true);
    assert_eq!(session.file_full_name(), r"D:\Other\Saved.xlsx");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn native_reference_view_uses_the_workbook_tracker_and_rejects_a_replacement_book() {
    let mut session = book();
    enter(&mut session, 1, "7");
    let at = cell(&session, 1);
    let model = session.host().model().clone();
    assert_eq!(
        calc_host::resolve_reference_text(&model, at, "$A$1"),
        calc_host::ReferenceTarget::Area(GridArea::cell(at))
    );
    let handles = session.host().reference_view();
    let retained = handles
        .retain(&calc_host::value::ReferenceLike::cell(at))
        .unwrap();
    assert!(
        session
            .dispatch(SkinIntent::EditAxis(
                calc_host::AxisEdit::new(
                    at.sheet(),
                    calc_host::Axis::Rows,
                    calc_host::AxisChange::Insert,
                    1,
                    1
                )
                .unwrap()
            ))
            .accepted()
    );
    let current = session.host().reference_view();
    assert_eq!(
        current.resolve(&retained).unwrap().areas()[0].first().row(),
        2
    );
    let other = book();
    assert_eq!(
        other.host().reference_view().resolve(&retained),
        Err(calc_func::ReferenceHandleError::ForeignWorkbook)
    );
    drop(session);
    assert_eq!(
        current.resolve(&retained),
        Err(calc_func::ReferenceHandleError::ClosedWorkbook)
    );
}
struct Probe {
    a: CellKey,
    b: CellKey,
    c: CellKey,
    log: RefCell<Vec<String>>,
    fail: Cell<bool>,
    cancel: Cell<bool>,
    save_edit: Cell<bool>,
}

struct StopDelivery {
    calculation: bool,
    retire: bool,
    delivered: RefCell<Vec<SheetId>>,
}
impl StopDelivery {
    fn stop(&self, session: &mut HostSession, sheet: SheetId) {
        self.delivered.borrow_mut().push(sheet);
        if self.retire {
            session.set_workbook_event_handler(None);
        } else {
            session.set_workbook_events_enabled(false);
        }
    }
}
impl WorkbookEventHandler for StopDelivery {
    fn worksheet_change(
        &self,
        session: &mut HostSession,
        sheet: SheetId,
        _: &[GridArea],
    ) -> Result<(), String> {
        if !self.calculation {
            self.stop(session, sheet);
        }
        Ok(())
    }
    fn worksheet_calculate(&self, session: &mut HostSession, sheet: SheetId) -> Result<(), String> {
        if self.calculation {
            self.stop(session, sheet);
        }
        Ok(())
    }
    fn before_save(
        &self,
        _: &mut HostSession,
        _: SaveOperation,
    ) -> Result<BeforeSaveOutcome, String> {
        Ok(BeforeSaveOutcome::default())
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mutable_owner_stops_a_multi_sheet_batch_when_disabled_or_replaced() {
    for calculation in [false, true] {
        for retire in [false, true] {
            let mut session = book();
            assert!(
                session
                    .dispatch(SkinIntent::Command(calc_host::WorkbookCommand::Sheet {
                        sheet: None,
                        change: calc_host::SheetChange::Add {
                            name: "Other".into()
                        },
                    }))
                    .accepted()
            );
            let edits = session
                .host()
                .model()
                .sheets()
                .iter()
                .map(|sheet| CellEdit::Set {
                    at: CellKey::new(sheet.id(), 1, 1).unwrap(),
                    input: calc_host::interpret_entry(if calculation { "=1" } else { "1" })
                        .unwrap()
                        .unwrap(),
                })
                .collect();
            let owner = Rc::new(StopDelivery {
                calculation,
                retire,
                delivered: RefCell::default(),
            });
            if calculation {
                assert!(session.dispatch(SkinIntent::Edit { edits }).accepted());
                session.set_workbook_event_handler(Some(owner.clone()));
                assert!(
                    session
                        .dispatch(SkinIntent::Calculate {
                            scope: calc_host::CalcScope::Workbook,
                            selection: calc_host::EvalSelection::ForceAll,
                        })
                        .accepted()
                );
                while session.has_pending_calculation() {
                    session.advance_calculation();
                }
            } else {
                session.set_workbook_event_handler(Some(owner.clone()));
                assert!(session.dispatch(SkinIntent::Edit { edits }).accepted());
            }
            assert_eq!(
                owner.delivered.borrow().len(),
                1,
                "calculation={calculation}, retire={retire}"
            );
            assert!(session.workbook_event_failures().failures.is_empty());
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mutable_owner_automation_change_does_not_follow_a_parked_provider() {
    let mut session = book();
    let counts = Rc::new(RefCell::new(async_provider::Counts::default()));
    let mut functions = calc_host::CallableTable::new();
    functions
        .register("AsyncEcho", Rc::new(async_provider::Echo(counts.clone())))
        .unwrap();
    session.set_user_functions(functions);
    enter(&mut session, 1, "1");
    enter(&mut session, 2, "=AsyncEcho(A1)+2");
    session.set_workbook_events_enabled(false);
    session.dispatch(SkinIntent::SetCalcMode(CalcMode::Automatic));
    while session.has_pending_calculation() {
        session.advance_calculation();
    }
    assert!(session.has_unfinished_calculation());
    let probe = Probe::new(&session);
    session.set_workbook_event_handler(Some(probe.clone()));
    session.set_workbook_events_enabled(true);
    let at = cell(&session, 1);
    let receipt = session.dispatch_from(
        calc_host::CommandIngress::Automation,
        SkinIntent::EnterCell {
            at,
            text: "9".into(),
        },
    );
    assert!(receipt.accepted()); // The authored edit stands even though calculation cannot finish.
    assert!(!session.has_pending_calculation());
    assert!(session.has_unfinished_calculation());
    assert!(
        probe
            .log
            .borrow()
            .iter()
            .all(|entry| !entry.starts_with("change"))
    );
    let failures = session.workbook_event_failures();
    assert_eq!(failures.failures.len(), 1);
    assert!(
        failures.failures[0]
            .reason
            .contains("terminal successful calculation")
    );
    assert_eq!(counts.borrow().prefix, 2); // One invocation before, one after the authored edit.
    assert_eq!(counts.borrow().suffix, 0);
}
/// dc-1nbp.3.1: a person's Change waits for the calculation its entry starts; when that
/// calculation parks on a provider it is recorded as an event failure, as the Automation route
/// records its own (the order against a parked provider is not measured, dc-hsa5.12).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn person_entry_change_does_not_wait_on_a_parked_provider() {
    let mut session = book();
    let counts = Rc::new(RefCell::new(async_provider::Counts::default()));
    let mut functions = calc_host::CallableTable::new();
    functions
        .register("AsyncEcho", Rc::new(async_provider::Echo(counts.clone())))
        .unwrap();
    session.set_user_functions(functions);
    enter(&mut session, 1, "1");
    enter(&mut session, 2, "=AsyncEcho(A1)+2");
    session.set_workbook_events_enabled(false);
    session.dispatch(SkinIntent::SetCalcMode(CalcMode::Automatic));
    while session.has_pending_calculation() {
        session.advance_calculation();
    }
    assert!(session.has_unfinished_calculation());
    let probe = Probe::new(&session);
    session.set_workbook_event_handler(Some(probe.clone()));
    session.set_workbook_events_enabled(true);
    enter(&mut session, 1, "9");
    while session.has_pending_calculation() {
        session.advance_calculation();
    }
    assert!(session.has_unfinished_calculation());
    assert!(
        probe
            .log
            .borrow()
            .iter()
            .all(|entry| !entry.starts_with("change")),
        "{:?}",
        probe.log.borrow()
    );
    let failures = session.workbook_event_failures();
    assert_eq!(failures.failures.len(), 1, "{failures:?}");
    assert!(failures.failures[0].reason.contains("dc-hsa5.12"));
}
impl Probe {
    fn new(book: &HostSession) -> Rc<Self> {
        Rc::new(Self {
            a: cell(book, 1),
            b: cell(book, 2),
            c: cell(book, 3),
            log: RefCell::default(),
            fail: Cell::new(false),
            cancel: Cell::new(false),
            save_edit: Cell::new(false),
        })
    }
}
impl WorkbookEventHandler for Probe {
    fn worksheet_change(
        &self,
        session: &mut HostSession,
        sheet: SheetId,
        target: &[GridArea],
    ) -> Result<(), String> {
        let host = session.host();
        assert_eq!(sheet, self.a.sheet());
        assert!(target.iter().all(|area| area.sheet() == sheet));
        self.log.borrow_mut().push(format!(
            "change {:?}/{:?}/{:?}",
            number(host, self.a),
            number(host, self.b),
            number(host, self.c)
        ));
        if self.fail.get() {
            Err("event owner failure".into())
        } else {
            Ok(())
        }
    }
    fn worksheet_calculate(&self, session: &mut HostSession, _: SheetId) -> Result<(), String> {
        let host = session.host();
        self.log.borrow_mut().push(format!(
            "calculate {:?}/{:?}",
            number(host, self.b),
            number(host, self.c)
        ));
        Ok(())
    }
    fn before_save(
        &self,
        _: &mut HostSession,
        operation: SaveOperation,
    ) -> Result<BeforeSaveOutcome, String> {
        self.log.borrow_mut().push(format!("save {operation:?}"));
        Ok(BeforeSaveOutcome {
            edits: if self.save_edit.replace(false) {
                vec![CellEdit::Set {
                    at: self.a,
                    input: CellInput::Number(FiniteNumber::new(19.0).unwrap()),
                }]
            } else {
                vec![]
            },
            cancel: self.cancel.get(),
        })
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
/// dc-1nbp.3.1: a person's entry in Automatic calculation raises Change after the calculation it
/// starts, which the handler then sees: Excel 16.0.20527 committed B3 through its grid and raised
/// SheetCalculate, AfterCalculate, then SheetChange with the new Target value (ww8); a VBA A1
/// Change saw the recalculated value (ww13 E4). In Manual the Change follows the commit.
fn change_follows_automatic_calculation_and_calculate_waits_for_terminal_publication() {
    let mut book = book();
    enter(&mut book, 1, "1");
    enter(&mut book, 2, "=A1+1");
    enter(&mut book, 3, "=B1*2");
    enter(&mut book, 6, "=SUM(SEQUENCE(3000))+A1");
    assert!(book.dispatch(SkinIntent::Recalculate).accepted());
    assert!(
        book.dispatch(SkinIntent::SetCalcMode(CalcMode::Automatic))
            .accepted()
    );
    book.set_calculation_budget(WorkBudget::evaluations(1));
    book.subscribe(
        Interest::Area(GridArea::new(cell(&book, 2), cell(&book, 3)).unwrap()),
        Box::new(|_| {}),
    )
    .unwrap();
    let probe = Probe::new(&book);
    book.set_workbook_event_handler(Some(probe.clone()));
    enter(&mut book, 1, "10");
    assert!(
        probe.log.borrow().is_empty(),
        "the Change waits for the calculation: {:?}",
        probe.log.borrow()
    );
    let mut partial = false;
    for _ in 0..1000 {
        if !book.has_pending_calculation() {
            break;
        }
        let progress = book.advance_calculation();
        if let HostProgress::Published(delta) = &progress
            && delta.completion().is_none()
        {
            partial = true;
            assert!(
                probe.log.borrow().is_empty(),
                "a prefix publication is not Worksheet_Calculate, and the Change still waits"
            );
        }
        assert!(!matches!(progress, HostProgress::Failed(_)), "{progress:?}");
    }
    assert!(!book.has_pending_calculation());
    assert!(
        partial,
        "exercise the application's early-publication route"
    );
    assert_eq!(
        *probe.log.borrow(),
        [
            "calculate Some(11.0)/Some(22.0)",
            "change Some(10.0)/Some(11.0)/Some(22.0)"
        ]
    );
    assert!(book.take_workbook_event_failures().failures.is_empty());

    book.dispatch(SkinIntent::SetCalcMode(CalcMode::Manual));
    probe.log.borrow_mut().clear();
    enter(&mut book, 1, "10");
    assert_eq!(
        probe.log.borrow().len(),
        1,
        "same-value writes still deliver Change"
    );
    book.dispatch(SkinIntent::Edit {
        edits: vec![CellEdit::SetFormat {
            at: cell(&book, 1),
            format: None,
        }],
    });
    assert_eq!(probe.log.borrow().len(), 1, "formatting is not Change");
    book.set_workbook_events_enabled(false);
    enter(&mut book, 1, "11");
    book.dispatch(SkinIntent::Recalculate);
    while book.has_pending_calculation() {
        book.advance_calculation();
    }
    assert_eq!(probe.log.borrow().len(), 1);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn registered_before_save_uses_the_existing_batch_pin_cancel_and_copy_rules() {
    let mut book = book();
    enter(&mut book, 1, "1");
    let probe = Probe::new(&book);
    probe.cancel.set(true);
    probe.save_edit.set(true);
    book.set_workbook_event_handler(Some(probe.clone()));
    let mut bytes = Vec::new();
    assert!(matches!(
        book.save(&SavePolicy::default(), &mut bytes),
        Err(SaveFailed::Cancelled)
    ));
    assert!(bytes.is_empty());
    assert_eq!(
        number(book.host(), probe.a),
        Some(19.0),
        "admitted edits survive cancellation"
    );
    assert_eq!(probe.log.borrow()[0], "save Save");
    assert_eq!(
        probe.log.borrow().len(),
        2,
        "one handler plus its authored Change"
    );
    let context = ExcelSaveContext {
        operation: SaveOperation::SaveCopyAs,
        calculate_before_save: false,
        active_sheet: probe.a.sheet(),
        disabled_sheets: &[],
        before_save: None,
    };
    book.prepare_save_with_context(&SavePolicy::default(), context)
        .unwrap()
        .write(&mut bytes)
        .unwrap();
    assert!(!bytes.is_empty());
    assert_eq!(probe.log.borrow().len(), 2, "SaveCopyAs skips BeforeSave");
    book.set_workbook_events_enabled(false);
    assert!(book.save(&SavePolicy::default(), &mut Vec::new()).is_ok());
    assert_eq!(probe.log.borrow().len(), 2);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn failed_event_is_counted_once_without_rejecting_or_replaying_the_committed_edit() {
    let mut book = book();
    let probe = Probe::new(&book);
    probe.fail.set(true);
    book.set_workbook_event_handler(Some(probe.clone()));
    for value in 0..140 {
        enter(&mut book, 1, &value.to_string());
    }
    assert_eq!(number(book.host(), probe.a), Some(139.0));
    assert_eq!(probe.log.borrow().len(), 140);
    let failures = book.take_workbook_event_failures();
    assert_eq!(failures.failures.len() as u64 + failures.omitted, 140);
    assert!(
        failures
            .failures
            .iter()
            .all(|f| f.reason == "event owner failure")
    );
    assert!(book.take_workbook_event_failures().failures.is_empty());
}

/// P22 ordinary COM writes: entry order and observed values, separately from UI
/// edits. Each scenario has ten fresh-required Excel trials; no UI ordering is
/// inferred. Nested object writes remain outside the admitted handler surface.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn p22_recorded_com_change_observes_completed_automatic_values() {
    use calc_host::CommandIngress;
    let traces: [(&str, &[&str]); 3] = [
        (
            "manual-basic",
            &[
                include_str!(
                    "../../calc-engine/tests/fixtures/excel-calc-probes/P22/eng9-20261103/traces/manual-basic/01.tsv"
                ),
                include_str!(
                    "../../calc-engine/tests/fixtures/excel-calc-probes/P22/eng9-20261103/traces/manual-basic/02.tsv"
                ),
                include_str!(
                    "../../calc-engine/tests/fixtures/excel-calc-probes/P22/eng9-20261103/traces/manual-basic/03.tsv"
                ),
                include_str!(
                    "../../calc-engine/tests/fixtures/excel-calc-probes/P22/eng9-20261103/traces/manual-basic/04.tsv"
                ),
                include_str!(
                    "../../calc-engine/tests/fixtures/excel-calc-probes/P22/eng9-20261103/traces/manual-basic/05.tsv"
                ),
                include_str!(
                    "../../calc-engine/tests/fixtures/excel-calc-probes/P22/eng9-20261103/traces/manual-basic/06.tsv"
                ),
                include_str!(
                    "../../calc-engine/tests/fixtures/excel-calc-probes/P22/eng9-20261103/traces/manual-basic/07.tsv"
                ),
                include_str!(
                    "../../calc-engine/tests/fixtures/excel-calc-probes/P22/eng9-20261103/traces/manual-basic/08.tsv"
                ),
                include_str!(
                    "../../calc-engine/tests/fixtures/excel-calc-probes/P22/eng9-20261103/traces/manual-basic/09.tsv"
                ),
                include_str!(
                    "../../calc-engine/tests/fixtures/excel-calc-probes/P22/eng9-20261103/traces/manual-basic/10.tsv"
                ),
            ],
        ),
        (
            "automatic-basic",
            &[
                include_str!(
                    "../../calc-engine/tests/fixtures/excel-calc-probes/P22/eng9-20261103/traces/automatic-basic/01.tsv"
                ),
                include_str!(
                    "../../calc-engine/tests/fixtures/excel-calc-probes/P22/eng9-20261103/traces/automatic-basic/02.tsv"
                ),
                include_str!(
                    "../../calc-engine/tests/fixtures/excel-calc-probes/P22/eng9-20261103/traces/automatic-basic/03.tsv"
                ),
                include_str!(
                    "../../calc-engine/tests/fixtures/excel-calc-probes/P22/eng9-20261103/traces/automatic-basic/04.tsv"
                ),
                include_str!(
                    "../../calc-engine/tests/fixtures/excel-calc-probes/P22/eng9-20261103/traces/automatic-basic/05.tsv"
                ),
                include_str!(
                    "../../calc-engine/tests/fixtures/excel-calc-probes/P22/eng9-20261103/traces/automatic-basic/06.tsv"
                ),
                include_str!(
                    "../../calc-engine/tests/fixtures/excel-calc-probes/P22/eng9-20261103/traces/automatic-basic/07.tsv"
                ),
                include_str!(
                    "../../calc-engine/tests/fixtures/excel-calc-probes/P22/eng9-20261103/traces/automatic-basic/08.tsv"
                ),
                include_str!(
                    "../../calc-engine/tests/fixtures/excel-calc-probes/P22/eng9-20261103/traces/automatic-basic/09.tsv"
                ),
                include_str!(
                    "../../calc-engine/tests/fixtures/excel-calc-probes/P22/eng9-20261103/traces/automatic-basic/10.tsv"
                ),
            ],
        ),
        (
            "automatic-events-disabled",
            &[
                include_str!(
                    "../../calc-engine/tests/fixtures/excel-calc-probes/P22/eng9-20261103/traces/automatic-events-disabled/01.tsv"
                ),
                include_str!(
                    "../../calc-engine/tests/fixtures/excel-calc-probes/P22/eng9-20261103/traces/automatic-events-disabled/02.tsv"
                ),
                include_str!(
                    "../../calc-engine/tests/fixtures/excel-calc-probes/P22/eng9-20261103/traces/automatic-events-disabled/03.tsv"
                ),
                include_str!(
                    "../../calc-engine/tests/fixtures/excel-calc-probes/P22/eng9-20261103/traces/automatic-events-disabled/04.tsv"
                ),
                include_str!(
                    "../../calc-engine/tests/fixtures/excel-calc-probes/P22/eng9-20261103/traces/automatic-events-disabled/05.tsv"
                ),
                include_str!(
                    "../../calc-engine/tests/fixtures/excel-calc-probes/P22/eng9-20261103/traces/automatic-events-disabled/06.tsv"
                ),
                include_str!(
                    "../../calc-engine/tests/fixtures/excel-calc-probes/P22/eng9-20261103/traces/automatic-events-disabled/07.tsv"
                ),
                include_str!(
                    "../../calc-engine/tests/fixtures/excel-calc-probes/P22/eng9-20261103/traces/automatic-events-disabled/08.tsv"
                ),
                include_str!(
                    "../../calc-engine/tests/fixtures/excel-calc-probes/P22/eng9-20261103/traces/automatic-events-disabled/09.tsv"
                ),
                include_str!(
                    "../../calc-engine/tests/fixtures/excel-calc-probes/P22/eng9-20261103/traces/automatic-events-disabled/10.tsv"
                ),
            ],
        ),
    ];
    for (name, trials) in traces {
        let mut expected_trials = Vec::new();
        for raw in trials {
            let rows: Vec<_> = raw
                .lines()
                .map(|line| line.split('\t').collect::<Vec<_>>())
                .collect();
            let mut expected = Vec::new();
            for (i, row) in rows.iter().enumerate() {
                let [_, operation, event, ..] = row.as_slice() else {
                    continue;
                };
                if !matches!(
                    *operation,
                    "COM write A1=5" | "COM same-value rewrite" | "COM ClearContents A1"
                ) {
                    continue;
                }
                if !matches!(
                    *event,
                    "Worksheet_Change entry" | "Worksheet_Calculate entry"
                ) {
                    continue;
                }
                let values: Vec<Option<f64>> = rows[i + 1..]
                    .iter()
                    .take(3)
                    .map(|cell| {
                        assert_eq!(cell[2], "cell");
                        if let Some((_, bits)) = cell[3].split_once("bits=") {
                            Some(f64::from_bits(u64::from_str_radix(bits, 16).unwrap()))
                        } else {
                            assert!(cell[3].contains("type=Empty"));
                            None
                        }
                    })
                    .collect();
                expected.push(if *event == "Worksheet_Change entry" {
                    format!("change {:?}/{:?}/{:?}", values[0], values[1], values[2])
                } else {
                    format!("calculate {:?}/{:?}", values[1], values[2])
                });
            }
            expected_trials.push(expected);
        }
        for expected in &expected_trials {
            assert_eq!(
                expected, &expected_trials[0],
                "{name}: Excel trial disagreement"
            );
        }
        for budget in [usize::MAX, 1, 0] {
            let mut book = book();
            book.record_intents();
            enter(&mut book, 1, "1");
            enter(&mut book, 2, "=A1+1");
            enter(&mut book, 3, "=B1*2");
            assert!(book.dispatch(SkinIntent::Recalculate).accepted());
            if name.starts_with("automatic") {
                assert!(
                    book.dispatch(SkinIntent::SetCalcMode(CalcMode::Automatic))
                        .accepted()
                );
            }
            book.set_calculation_budget(WorkBudget::evaluations(budget));
            let probe = Probe::new(&book);
            book.set_workbook_event_handler(Some(probe.clone()));
            book.set_workbook_events_enabled(name != "automatic-events-disabled");
            for text in ["5", "5", "", "5"] {
                let receipt = book.dispatch_from(
                    CommandIngress::Automation,
                    SkinIntent::EnterCell {
                        at: probe.a,
                        text: text.into(),
                    },
                );
                assert!(receipt.accepted(), "{receipt:?}");
                assert!(!book.has_pending_calculation());
                assert_eq!(
                    book.intent_log().last().unwrap().ingress,
                    CommandIngress::Automation
                );
            }
            assert_eq!(
                *probe.log.borrow(),
                expected_trials[0],
                "{name}, budget {budget}"
            );
            assert!(book.workbook_event_failures().failures.is_empty());
        }
    }
}

/// dc-jvf75: a workbook with no selection starts on A1 of its first visible worksheet as the window record's
/// default, which raises no SelectionChange (Excel raises none when a workbook opens).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn the_default_selection_raises_no_selection_event() {
    use calc_host::{HostSession, WorkbookEventObserver};
    use std::cell::Cell;
    use std::rc::Rc;
    struct Count(Cell<u32>);
    impl WorkbookEventObserver for Count {
        fn selection_changed(
            &self,
            _session: &mut HostSession,
            _sheet: calc_host::value::SheetId,
            _target: &[calc_host::value::GridArea],
        ) -> Result<(), String> {
            self.0.set(self.0.get() + 1);
            Ok(())
        }
    }
    let mut session = book();
    let count = Rc::new(Count(Cell::new(0)));
    session.add_workbook_event_observer(count.clone());
    assert!(session.selection().active.is_none());
    session.select_default();
    assert_eq!(session.selection().active, Some(CellKey::new(session.host().sheets()[0].id(), 1, 1).unwrap()));
    assert_eq!(count.0.get(), 0);
    session.select_default(); // a selection already held stays
    assert_eq!(count.0.get(), 0);
    // A real selection still raises the event.
    let b2 = CellKey::new(session.host().sheets()[0].id(), 2, 2).unwrap();
    session.dispatch(SkinIntent::Select(calc_host::value::Selection::cell(b2)));
    assert_eq!(count.0.get(), 1);
}

/// dc-dkxbo: an entry made while VBA is stopped in the debugger outside a calculation (Excel's break
/// mode at a macro `Stop`) is committed, its calculation waits and its Change is dropped, not queued
/// (dba1's VBE answers D3 b and D4, Excel 16.0 build 20625): the dependent keeps its value until the
/// pending calculation runs, and that calculation raises no Change for the entry either.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_entry_in_break_mode_leaves_its_calculation_pending_and_drops_its_change() {
    let mut session = HostSession::open(
        Arc::new(MemorySource::new(calc_host::blank_package())),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    enter(&mut session, 1, "1");
    enter(&mut session, 2, "=A1*2");
    while session.has_pending_calculation() {
        session.advance_calculation();
    }
    let (a1, b1) = (cell(&session, 1), cell(&session, 2));
    assert_eq!(number(session.host(), b1), Some(2.0));
    let log = Rc::new(RefCell::new(Vec::new()));
    session.set_workbook_event_observer(Some(Rc::new(NativeProbe {
        log: log.clone(),
        targets: RefCell::default(),
        switch: RefCell::default(),
    })));
    let changes = || {
        log.borrow()
            .iter()
            .filter(|event| event.starts_with("native"))
            .cloned()
            .collect::<Vec<_>>()
    };

    let receipt = session.enter_in_break_mode(a1, "5".into());
    assert!(receipt.accepted(), "{:?}", receipt.error);
    assert!(receipt.committed.is_some());
    assert_eq!(receipt.recalc, None);
    assert_eq!(number(session.host(), a1), Some(5.0));
    assert_eq!(number(session.host(), b1), Some(2.0));
    assert!(session.has_pending_calculation());
    assert_eq!(changes(), Vec::<String>::new());

    while session.has_pending_calculation() {
        session.advance_calculation();
    }
    assert_eq!(number(session.host(), b1), Some(10.0));
    assert_eq!(changes(), Vec::<String>::new());
    // The next ordinary entry raises its Change as before.
    enter(&mut session, 3, "x");
    while session.has_pending_calculation() {
        session.advance_calculation();
    }
    assert_eq!(changes(), ["native 3"]);
}
