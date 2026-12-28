//! Workbook-level sheet events (`Workbook_SheetChange`, `Workbook_SheetCalculate`) run through the
//! same composition as the sheet events (dc-d7cgp).
use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, SkinIntent};
use calc_host_vba::{ModuleSource, ModuleTarget};
use std::sync::Arc;

const API: &str = "Public History As String\nPublic Function Trace() As String\n Trace = History\nEnd Function\n";
const BOOK: &str = "Private Sub Workbook_SheetChange(ByVal Sh As Object, ByVal Target As Range)\n History = History & \"change:\" & Sh.Name & \":\" & Target.Address(False, False) & \";\"\nEnd Sub\nPrivate Sub Workbook_SheetCalculate(ByVal Sh As Object)\n History = History & \"calc:\" & Sh.Name & \";\"\nEnd Sub\n";
const SHEET: &str = "Private Sub Worksheet_Change(ByVal Target As Excel.Range)\n History = History & \"sheet;\"\nEnd Sub\n";

fn session() -> HostSession {
    HostSession::open(
        Arc::new(MemorySource::new(calc_host::blank_package()).named("book.xlsx")),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap()
}

fn drain(session: &mut HostSession) {
    for _ in 0..1000 {
        if !session.has_pending_calculation() {
            return;
        }
        let progress = session.advance_calculation();
        assert!(!matches!(
            progress,
            calc_host::HostProgress::Failed(_) | calc_host::HostProgress::Waiting { .. }
        ));
    }
    panic!("calculation did not complete");
}

fn trace(project: &calc_host_vba::WorkbookEvents) -> String {
    project.functions().call("Trace", &[]).unwrap().as_text().unwrap().to_string_lossy()
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn workbook_sheet_change_and_calculate_follow_the_sheet_event() {
    let mut session = session();
    let sheet = session.host().sheets()[0].id();
    let project = calc_host_vba::prepare(&calc_host_vba::Placement::thread_default(), 
        session.host(),
        "book.xlsm",
        &[
            ModuleSource { name: "Api".into(), source: API.into(), target: ModuleTarget::Standard },
            ModuleSource { name: "Sheet1".into(), source: SHEET.into(), target: ModuleTarget::Worksheet(sheet) },
            ModuleSource { name: "ThisWorkbook".into(), source: BOOK.into(), target: ModuleTarget::Workbook },
        ],
        10000,
        None,
    )
    .unwrap();
    project.clone().install(&mut session);
    let at = calc_host::value::CellKey::new(sheet, 1, 1).unwrap();
    assert!(session.dispatch(SkinIntent::EnterCell { at, text: "5".into() }).accepted());
    let b1 = calc_host::value::CellKey::new(sheet, 1, 2).unwrap();
    assert!(session.dispatch(SkinIntent::EnterCell { at: b1, text: "=A1+1".into() }).accepted());
    drain(&mut session);
    assert!(session.workbook_event_failures().failures.is_empty(), "{:?}", session.workbook_event_failures());
    let history = trace(&project);
    assert!(history.starts_with("sheet;change:Sheet1:A1;"), "{history}");
    assert!(history.contains("change:Sheet1:B1;"), "{history}");
    assert!(history.contains("calc:Sheet1;"), "{history}");
}

const BOOK2: &str = "Private Sub Workbook_SheetActivate(ByVal Sh As Object)\n History = History & \"wbAct:\" & Sh.Name & \";\"\nEnd Sub\nPrivate Sub Workbook_SheetDeactivate(ByVal Sh As Object)\n History = History & \"wbDeact:\" & Sh.Name & \";\"\nEnd Sub\nPrivate Sub Workbook_NewSheet(ByVal Sh As Object)\n History = History & \"new:\" & Sh.Name & \";\"\nEnd Sub\nPrivate Sub Workbook_AfterSave(ByVal Success As Boolean)\n History = History & \"after:\" & CStr(Success) & \";\"\nEnd Sub\nPrivate Sub Workbook_BeforeClose(Cancel As Boolean)\n History = History & \"close;\"\n Cancel = True\nEnd Sub\n";
const SHEET2: &str = "Private Sub Worksheet_Activate()\n History = History & \"act;\"\nEnd Sub\nPrivate Sub Worksheet_Deactivate()\n History = History & \"deact;\"\nEnd Sub\nPrivate Sub Worksheet_SelectionChange(ByVal Target As Range)\n History = History & \"sel:\" & Target.Address(False, False) & \";\"\nEnd Sub\n";

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_oxh8w_27_activation_new_sheet_after_save_and_before_close_events_fire() {
    use calc_host::value::CellKey;
    let mut session = session();
    let sheet = session.host().sheets()[0].id();
    let project = calc_host_vba::prepare(&calc_host_vba::Placement::thread_default(), 
        session.host(),
        "book.xlsm",
        &[
            ModuleSource { name: "Api".into(), source: API.into(), target: ModuleTarget::Standard },
            ModuleSource { name: "Sheet1".into(), source: SHEET2.into(), target: ModuleTarget::Worksheet(sheet) },
            ModuleSource { name: "ThisWorkbook".into(), source: BOOK2.into(), target: ModuleTarget::Workbook },
        ],
        10000,
        None,
    )
    .unwrap();
    project.clone().install(&mut session);
    // Moving to another sheet: the left sheet's Deactivate (sheet, then workbook), then the entered one's.
    let add = session.dispatch(SkinIntent::Command(calc_host::WorkbookCommand::Sheet {
        sheet: None,
        change: calc_host::SheetChange::Add { name: "S2".into() },
    }));
    assert!(add.accepted(), "{add:?}");
    let s2 = session.host().sheets()[1].id();
    let at = CellKey::new(s2, 1, 1).unwrap();
    let a1 = CellKey::new(sheet, 1, 1).unwrap();
    assert!(session.dispatch(SkinIntent::Select(calc_host::Selection::cell(a1))).accepted());
    assert!(session.dispatch(SkinIntent::Select(calc_host::Selection::cell(at))).accepted());
    assert!(session.dispatch(SkinIntent::Select(calc_host::Selection::cell(a1))).accepted());
    session.notify_after_save(true);
    assert!(session.notify_before_close(), "handler set Cancel");
    assert!(session.workbook_event_failures().failures.is_empty(), "{:?}", session.workbook_event_failures());
    let history = trace(&project);
    // Sheet1 is current; leaving it for S2 deactivates it (sheet, then workbook), then S2 activates.
    let first = history.find("deact;wbDeact:Sheet1;wbAct:S2;").unwrap_or_else(|| panic!("{history}"));
    // Coming back: S2 has no module, so only the workbook's events; Sheet1's own Activate follows.
    assert!(history[first..].contains("wbDeact:S2;act;wbAct:Sheet1;"), "{history}");
    assert!(history.contains("sel:A1;"), "{history}");
    assert!(history.ends_with("after:True;close;"), "{history}");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_oxh8w_27_sheets_add_from_a_macro_raises_new_sheet_then_the_activation_events() {
    let mut session = session();
    let sheet = session.host().sheets()[0].id();
    let own = "Private Sub Worksheet_Change(ByVal Target As Range)\n ThisWorkbook.Worksheets.Add\nEnd Sub\n";
    let project = calc_host_vba::prepare(&calc_host_vba::Placement::thread_default(), 
        session.host(),
        "book.xlsm",
        &[
            ModuleSource { name: "Api".into(), source: API.into(), target: ModuleTarget::Standard },
            ModuleSource { name: "Sheet1".into(), source: own.into(), target: ModuleTarget::Worksheet(sheet) },
            ModuleSource { name: "ThisWorkbook".into(), source: BOOK2.into(), target: ModuleTarget::Workbook },
        ],
        10000,
        None,
    )
    .unwrap();
    project.clone().install(&mut session);
    let a1 = calc_host::value::CellKey::new(sheet, 1, 1).unwrap();
    assert!(session.dispatch(SkinIntent::Select(calc_host::Selection::cell(a1))).accepted());
    assert!(session.dispatch(SkinIntent::EnterCell { at: a1, text: "1".into() }).accepted());
    assert!(session.workbook_event_failures().failures.is_empty(), "{:?}", session.workbook_event_failures());
    assert_eq!(session.host().sheets().len(), 2);
    let history = trace(&project);
    assert!(history.starts_with("new:Sheet2;wbDeact:Sheet1;wbAct:Sheet2;"), "{history}");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_qrnem_after_save_false_on_failure_and_sheet_switch_no_selection_change() {
    use calc_host::value::CellKey;

    struct FailingWriter;
    impl calc_host::PackageWrite for FailingWriter {
        fn write_all(&mut self, _bytes: &[u8]) -> Result<(), calc_doc::SinkError> {
            Err(calc_doc::SinkError::new("disk full"))
        }
    }

    const BOOK_EVENTS: &str = "Private Sub Workbook_SheetActivate(ByVal Sh As Object)\n History = History & \"wbAct:\" & Sh.Name & \";\"\nEnd Sub\nPrivate Sub Workbook_SheetDeactivate(ByVal Sh As Object)\n History = History & \"wbDeact:\" & Sh.Name & \";\"\nEnd Sub\nPrivate Sub Workbook_SheetSelectionChange(ByVal Sh As Object, ByVal Target As Range)\n History = History & \"wbSel:\" & Sh.Name & \":\" & Target.Address(False, False) & \";\"\nEnd Sub\nPrivate Sub Workbook_AfterSave(ByVal Success As Boolean)\n History = History & \"after:\" & CStr(Success) & \";\"\nEnd Sub\n";
    let mut session = session();
    let sheet = session.host().sheets()[0].id();
    let project = calc_host_vba::prepare(&calc_host_vba::Placement::thread_default(), 
        session.host(),
        "book.xlsm",
        &[
            ModuleSource { name: "Api".into(), source: API.into(), target: ModuleTarget::Standard },
            ModuleSource { name: "Sheet1".into(), source: SHEET2.into(), target: ModuleTarget::Worksheet(sheet) },
            ModuleSource { name: "ThisWorkbook".into(), source: BOOK_EVENTS.into(), target: ModuleTarget::Workbook },
        ],
        10000,
        None,
    )
    .unwrap();
    project.clone().install(&mut session);

    // 1. Failing save must raise Workbook_AfterSave(False).
    let failed = session.save(&calc_host::SavePolicy::default(), &mut FailingWriter);
    assert!(failed.is_err(), "FailingWriter must fail save");
    let mut ok_bytes = Vec::new();
    session.save(&calc_host::SavePolicy::default(), &mut ok_bytes).unwrap();
    assert!(trace(&project).contains("after:False;after:True;"), "{}", trace(&project));

    // 2. Sheet switches must fire Deactivate/Activate and MUST NOT fire SelectionChange.
    assert!(
        session
            .dispatch(SkinIntent::Command(calc_host::WorkbookCommand::Sheet {
                sheet: None,
                change: calc_host::SheetChange::Add { name: "S2".into() },
            }))
            .accepted()
    );
    let s2 = session.host().sheets()[1].id();
    let a1 = CellKey::new(sheet, 1, 1).unwrap();
    let b2 = CellKey::new(sheet, 2, 2).unwrap();
    let s2_a1 = CellKey::new(s2, 1, 1).unwrap();
    assert!(session.dispatch(SkinIntent::Select(calc_host::Selection::cell(a1))).accepted());
    let before_switch = trace(&project);
    assert!(session.dispatch(SkinIntent::Select(calc_host::Selection::cell(s2_a1))).accepted());
    assert!(session.dispatch(SkinIntent::Select(calc_host::Selection::cell(a1))).accepted());
    let after_switches = &trace(&project)[before_switch.len()..];
    assert_eq!(
        after_switches,
        "deact;wbDeact:Sheet1;wbAct:S2;wbDeact:S2;act;wbAct:Sheet1;",
        "sheet switches must not fire SelectionChange"
    );
    // Same-sheet selection move still fires SelectionChange.
    assert!(session.dispatch(SkinIntent::Select(calc_host::Selection::cell(b2))).accepted());
    let after_move = trace(&project);
    assert!(after_move.ends_with("sel:B2;wbSel:Sheet1:B2;"), "{after_move}");
    assert!(session.workbook_event_failures().failures.is_empty(), "{:?}", session.workbook_event_failures());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_qrnem_enable_events_false_in_sheet_handler_suppresses_workbook_event() {
    use calc_host::value::CellKey;

    const SHEET_SUPPRESS: &str = "Private Sub Worksheet_SelectionChange(ByVal Target As Range)\n History = History & \"sSel;\"\n Application.EnableEvents = False\nEnd Sub\nPrivate Sub Worksheet_Activate()\n History = History & \"sAct;\"\n Application.EnableEvents = False\nEnd Sub\nPrivate Sub Worksheet_Change(ByVal Target As Range)\n History = History & \"sChg;\"\n Application.EnableEvents = False\nEnd Sub\n";
    const BOOK_WATCH: &str = "Private Sub Workbook_SheetSelectionChange(ByVal Sh As Object, ByVal Target As Range)\n History = History & \"wSel;\"\nEnd Sub\nPrivate Sub Workbook_SheetActivate(ByVal Sh As Object)\n History = History & \"wAct;\"\nEnd Sub\nPrivate Sub Workbook_SheetChange(ByVal Sh As Object, ByVal Target As Range)\n History = History & \"wChg;\"\nEnd Sub\n";

    let mut session = session();
    let sheet = session.host().sheets()[0].id();
    let project = calc_host_vba::prepare(&calc_host_vba::Placement::thread_default(), 
        session.host(),
        "book.xlsm",
        &[
            ModuleSource { name: "Api".into(), source: API.into(), target: ModuleTarget::Standard },
            ModuleSource { name: "Sheet1".into(), source: SHEET_SUPPRESS.into(), target: ModuleTarget::Worksheet(sheet) },
            ModuleSource { name: "ThisWorkbook".into(), source: BOOK_WATCH.into(), target: ModuleTarget::Workbook },
        ],
        10000,
        None,
    )
    .unwrap();
    project.clone().install(&mut session);
    assert!(
        session
            .dispatch(SkinIntent::Command(calc_host::WorkbookCommand::Sheet {
                sheet: None,
                change: calc_host::SheetChange::Add { name: "S2".into() },
            }))
            .accepted()
    );
    let s2 = session.host().sheets()[1].id();
    let a1 = CellKey::new(sheet, 1, 1).unwrap();
    let s2_a1 = CellKey::new(s2, 1, 1).unwrap();

    // 1. Worksheet_SelectionChange disables events -> Workbook_SheetSelectionChange must NOT fire.
    assert!(session.dispatch(SkinIntent::Select(calc_host::Selection::cell(a1))).accepted());
    assert_eq!(trace(&project), "sSel;");
    // 2. Worksheet_Change disables events -> Workbook_SheetChange must NOT fire.
    session.set_workbook_events_enabled(true);
    assert!(session.dispatch(SkinIntent::EnterCell { at: a1, text: "42".into() }).accepted());
    assert_eq!(trace(&project), "sSel;sChg;");
    // 3. Worksheet_Activate disables events -> Workbook_SheetActivate must NOT fire.
    assert!(session.dispatch(SkinIntent::Select(calc_host::Selection::cell(s2_a1))).accepted());
    session.set_workbook_events_enabled(true);
    assert!(session.dispatch(SkinIntent::Select(calc_host::Selection::cell(a1))).accepted());
    assert_eq!(trace(&project), "sSel;sChg;sAct;");
    assert!(session.workbook_event_failures().failures.is_empty(), "{:?}", session.workbook_event_failures());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_qrnem_chart_sheet_events_pass_chart_object() {
    const BOOK_CHART: &str = "Private Sub Workbook_NewSheet(ByVal Sh As Object)\n History = History & \"new:\" & TypeName(Sh) & \":\" & Sh.Name & \";\"\nEnd Sub\nPrivate Sub Workbook_SheetActivate(ByVal Sh As Object)\n History = History & \"act:\" & TypeName(Sh) & \":\" & Sh.Name & \";\"\nEnd Sub\nPrivate Sub Workbook_SheetDeactivate(ByVal Sh As Object)\n History = History & \"deact:\" & TypeName(Sh) & \":\" & Sh.Name & \";\"\nEnd Sub\n";
    const TRIGGER: &str = "Private Sub Worksheet_Change(ByVal Target As Range)\n ThisWorkbook.Charts.Add\n ThisWorkbook.Worksheets(1).Activate\nEnd Sub\n";
    let mut session = session();
    let sheet1 = session.host().sheets()[0].id();
    let project = calc_host_vba::prepare(&calc_host_vba::Placement::thread_default(), 
        session.host(),
        "book.xlsm",
        &[
            ModuleSource { name: "Api".into(), source: API.into(), target: ModuleTarget::Standard },
            ModuleSource { name: "Sheet1".into(), source: TRIGGER.into(), target: ModuleTarget::Worksheet(sheet1) },
            ModuleSource { name: "ThisWorkbook".into(), source: BOOK_CHART.into(), target: ModuleTarget::Workbook },
        ],
        100_000,
        None,
    )
    .unwrap();
    project.clone().install(&mut session);
    let a1 = calc_host::value::CellKey::new(sheet1, 1, 1).unwrap();
    assert!(session.dispatch(SkinIntent::Select(calc_host::Selection::cell(a1))).accepted());
    assert!(session.dispatch(SkinIntent::EnterCell { at: a1, text: "1".into() }).accepted());
    assert!(session.workbook_event_failures().failures.is_empty(), "{:?}", session.workbook_event_failures());
    let history = trace(&project);
    assert_eq!(
        history,
        "new:Chart:Chart1;deact:Worksheet:Sheet1;act:Chart:Chart1;deact:Chart:Chart1;act:Worksheet:Sheet1;"
    );
}

const WATCH: &str = "Public WithEvents Sheet As Worksheet\nPublic WithEvents Book As Workbook\nPrivate Sub Sheet_Change(ByVal Target As Range)\n History = History & \"sheet:\" & Target.Address(False, False) & \";\"\nEnd Sub\nPrivate Sub Book_SheetChange(ByVal Sh As Object, ByVal Target As Range)\n History = History & \"book:\" & Sh.Name & \":\" & Target.Address(False, False) & \";\"\nEnd Sub\n";
const LISTEN: &str = "Public Sub Listen()\n Set Watching = New Watch\n Set Watching.Sheet = ThisWorkbook.Worksheets(\"Sheet1\")\n Set Watching.Book = ThisWorkbook.Worksheets(1).Parent\n ThisWorkbook.Worksheets(1).Range(\"A1\").Value2 = 1\n History = History & \"end;\"\nEnd Sub\nPublic Sub Forget()\n Set Watching.Sheet = Nothing\n Worksheets(1).Range(\"A2\").Value2 = 1\nEnd Sub\nPublic Sub Drop()\n Set Watching = Nothing\n Worksheets(1).Range(\"A3\").Value2 = 1\nEnd Sub\nPublic Sub Named()\n Set Watching = New Watch\n Set Watching.Book = ThisWorkbook\n Set Watching.Sheet = Sheet1\n Worksheets(1).Range(\"A4\").Value2 = 1\nEnd Sub\n";

/// A `WithEvents` variable takes any reference to a workbook or worksheet of the project's own
/// workbook, however the program came by it, on both engines (dc-dls0z).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn withevents_variables_hear_a_workbook_and_a_worksheet_reached_through_the_model() {
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let mut session = session();
        let sheet = session.host().sheets()[0].id();
        let project = calc_host_vba::prepare(
            &calc_host_vba::Placement::thread_default(),
            session.host(),
            "book.xlsm",
            &[
                ModuleSource { name: "Api".into(), source: format!("Private Watching As Watch\n{API}{LISTEN}"), target: ModuleTarget::Standard },
                ModuleSource { name: "Watch".into(), source: WATCH.into(), target: ModuleTarget::Class },
                ModuleSource { name: "Sheet1".into(), source: String::new(), target: ModuleTarget::Worksheet(sheet) },
                ModuleSource { name: "ThisWorkbook".into(), source: String::new(), target: ModuleTarget::Workbook },
            ],
            100_000,
            Some(backend),
        )
        .unwrap();
        project.clone().install(&mut session);
        let mut run = |name: &str| {
            let receipt = project.run_procedure(&mut session, name, &[]);
            assert!(matches!(receipt.outcome, calc_host_vba::Outcome::Success(_)), "{backend:?} {name}: {receipt:?}");
        };
        run("Api.Listen");
        assert_eq!(trace(&project), "sheet:A1;book:Sheet1:A1;end;", "{backend:?}");
        run("Api.Forget");
        assert_eq!(trace(&project), "sheet:A1;book:Sheet1:A1;end;book:Sheet1:A2;", "{backend:?}");
        run("Api.Drop");
        assert_eq!(trace(&project), "sheet:A1;book:Sheet1:A1;end;book:Sheet1:A2;", "{backend:?}");
        // The document modules' own names are references like any other.
        run("Api.Named");
        assert!(trace(&project).ends_with("sheet:A4;book:Sheet1:A4;"), "{backend:?} {}", trace(&project));
        // The person's edit between runs reaches a variable the project keeps.
        run("Api.Listen");
        let b1 = calc_host::value::CellKey::new(sheet, 1, 2).unwrap();
        assert!(session.dispatch(SkinIntent::EnterCell { at: b1, text: "5".into() }).accepted());
        assert!(trace(&project).ends_with("end;sheet:B1;book:Sheet1:B1;"), "{backend:?} {}", trace(&project));
    }
}

/// Excel 16.0.20625 (dc-dls0z): the `WithEvents` variable's handler runs before the sheet module's,
/// though the module listened first.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_withevents_variable_hears_an_event_before_the_sheets_own_module() {
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let mut session = session();
        let sheet = session.host().sheets()[0].id();
        let listen = "Private Held As Watch\nPublic Sub Listen()\n Set Held = New Watch\n Set Held.Sheet = Worksheets(1)\n Worksheets(1).Range(\"B1\").Value = 1\nEnd Sub\n";
        let project = calc_host_vba::prepare(
            &calc_host_vba::Placement::thread_default(),
            session.host(),
            "book.xlsm",
            &[
                ModuleSource { name: "Api".into(), source: format!("{API}{listen}"), target: ModuleTarget::Standard },
                ModuleSource { name: "Watch".into(), source: WATCH.into(), target: ModuleTarget::Class },
                ModuleSource { name: "Sheet1".into(), source: SHEET.into(), target: ModuleTarget::Worksheet(sheet) },
                ModuleSource { name: "ThisWorkbook".into(), source: String::new(), target: ModuleTarget::Workbook },
            ],
            100_000,
            Some(backend),
        )
        .unwrap();
        project.clone().install(&mut session);
        let receipt = project.run_procedure(&mut session, "Api.Listen", &[]);
        assert!(matches!(receipt.outcome, calc_host_vba::Outcome::Success(_)), "{backend:?}: {receipt:?}");
        assert_eq!(trace(&project), "sheet:B1;sheet;", "{backend:?}");
    }
}

fn run_book(backend: calc_vba::Backend, api: &str, watch: &str, procedure: &str) -> String {
    run_book_with_sheet(backend, api, watch, "", procedure)
}

fn run_book_with_sheet(backend: calc_vba::Backend, api: &str, watch: &str, sheet_code: &str, procedure: &str) -> String {
    let mut session = session();
    let sheet = session.host().sheets()[0].id();
    assert!(
        session
            .dispatch(SkinIntent::Command(calc_host::WorkbookCommand::Sheet {
                sheet: None,
                change: calc_host::SheetChange::Add { name: "Sheet2".into() },
            }))
            .accepted()
    );
    let project = calc_host_vba::prepare(
        &calc_host_vba::Placement::thread_default(),
        session.host(),
        "book.xlsm",
        &[
            ModuleSource { name: "Api".into(), source: format!("{API}{api}"), target: ModuleTarget::Standard },
            ModuleSource { name: "Watch".into(), source: watch.into(), target: ModuleTarget::Class },
            ModuleSource { name: "Sheet1".into(), source: sheet_code.into(), target: ModuleTarget::Worksheet(sheet) },
            ModuleSource { name: "ThisWorkbook".into(), source: String::new(), target: ModuleTarget::Workbook },
        ],
        1_000_000,
        Some(backend),
    )
    .unwrap();
    project.clone().install(&mut session);
    let receipt = project.run_procedure(&mut session, procedure, &[]);
    assert!(matches!(receipt.outcome, calc_host_vba::Outcome::Success(_)), "{backend:?}: {receipt:?}");
    trace(&project)
}

/// Excel 16.0.20625 (dc-23dqm): a workbook, a sheet and the Application are one object each; a
/// range, a font, a collection and a window are made anew at each call.
const IDENTITY: &[(&str, bool)] = &[
    ("Workbooks(ThisWorkbook.Name) Is ActiveWorkbook", true),
    ("Workbooks(ThisWorkbook.Name) Is Workbooks(ThisWorkbook.Name)", true),
    ("b Is ThisWorkbook", true),
    ("ActiveWorkbook Is ThisWorkbook", true),
    ("Worksheets(1) Is Sheet1", true),
    ("Worksheets(1) Is Worksheets(1)", true),
    ("Worksheets(1) Is Sheets(1)", true),
    ("s Is Sheet1", true),
    ("o1 Is o2", true),
    ("s.Parent Is ThisWorkbook", true),
    ("Range(\"A1\").Worksheet Is Worksheets(1)", true),
    ("Application Is Application", true),
    ("Application Is ThisWorkbook.Application", true),
    ("r Is o", true),
    ("Worksheets(1) Is Worksheets(2)", false),
    ("Range(\"A1\") Is Range(\"A1\")", false),
    ("Range(\"A1\").Font Is Range(\"A1\").Font", false),
    ("Workbooks Is Workbooks", false),
    ("Worksheets Is Worksheets", false),
    ("ActiveWindow Is Windows(1)", false),
];

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn is_gives_excels_answer_for_every_measured_pair() {
    let mut api = String::from(
        "Public Sub Compare()\n Dim b As Workbook, s As Worksheet, o1 As Object, o2 As Object, r As Range, o As Object\n Set b = ThisWorkbook\n Set s = Worksheets(1)\n Set o1 = Worksheets(1)\n Set o2 = Sheet1\n Set r = Range(\"A1\")\n Set o = r\n",
    );
    for (expression, _) in IDENTITY {
        api.push_str(&format!(" History = History & CStr({expression}) & \";\"\n"));
    }
    api.push_str("End Sub\n");
    let mut wrong = Vec::new();
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let answers = run_book(backend, &api, "", "Api.Compare");
        let answers = answers.split_terminator(';').collect::<Vec<_>>();
        assert_eq!(answers.len(), IDENTITY.len(), "{backend:?} {answers:?}");
        for ((expression, excel), ours) in IDENTITY.iter().zip(answers) {
            if (ours == "True") != *excel {
                wrong.push(format!("{backend:?}: {expression} gives {ours}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// What rests on identity: an object kept in a Collection or an array is still that object when it is
/// compared later, and a sheet as a Dictionary key is found by any reference to it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_sheet_kept_in_a_collection_or_as_a_key_is_still_that_sheet() {
    let api = "Private Sub Note(ByVal what As Boolean)\n History = History & CStr(what) & \";\"\nEnd Sub\nPublic Sub Keep()\n Dim c As New Collection, d As Object, a(1) As Object, sh As Variant, found As Long\n Set d = CreateObject(\"Scripting.Dictionary\")\n c.Add Worksheets(1)\n c.Add Range(\"A1\")\n Set a(0) = ThisWorkbook\n d.Add Worksheets(1), \"first\"\n d.Add Range(\"A1\"), \"cell\"\n Note c(1) Is Sheet1\n Note c(2) Is Range(\"A1\")\n Note a(0) Is ActiveWorkbook\n Note d.Exists(Sheet1)\n Note d.Exists(Worksheets(2))\n Note d.Exists(Range(\"A1\"))\n For Each sh In Worksheets\n  If sh Is Sheet1 Then found = found + 1\n Next\n Note found = 1\nEnd Sub\n";
    let answers = [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit]
        .map(|backend| run_book(backend, api, "", "Api.Keep"));
    assert_eq!(answers, ["True;False;True;True;False;False;True;"; 2]);
}

/// `ThisWorkbook` and a sheet's code name in an `Object` variable, or passed as one, have the workbook's and the
/// sheet's members, read and written (dc-so7zp).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_code_name_held_as_an_object_has_the_objects_members() {
    let api = "Private Sub Note(ByVal o As Object)\n History = History & o.Name & \";\" & o.Parent.Name & \";\"\nEnd Sub\nPublic Sub Late()\n Dim o As Object\n Set o = Sheet1\n o.Range(\"A1\").Value = 5\n o.Name = \"First\"\n History = History & o.Range(\"A1\").Value & \";\"\n Note Sheet1\n Note Worksheets(1)\n Set o = ThisWorkbook\n History = History & o.Worksheets.Count & \";\"\nEnd Sub\n";
    let answers = [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit]
        .map(|backend| run_book(backend, api, "", "Api.Late"));
    assert_eq!(answers, ["5;First;book.xlsx;First;book.xlsx;2;"; 2]);
}

/// `Application.Run` finds a Private Sub of a sheet by name, as it does one of a module.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_sheets_private_macro_runs_by_name() {
    let api = "Public Sub Outside()\n Application.Run \"Sheet1.Hidden\"\nEnd Sub\n";
    let sheet = "Private Sub Hidden()\n History = History & Me.Name & \";\"\nEnd Sub\n";
    for procedure in ["Api.Outside", "Sheet1.Hidden"] {
        let answers = [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit]
            .map(|backend| run_book_with_sheet(backend, api, "", sheet, procedure));
        assert_eq!(answers, ["Sheet1;"; 2], "{procedure}");
    }
}

/// `Set ThisWorkbook = Nothing` does not compile (Excel 16.0.20625, dc-hu4zt): the procedure does not start.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_code_name_cannot_be_set() {
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let mut session = session();
        let code = "Public Sub Clear()\n Worksheets(1).Range(\"B1\").Value = 1\n Set ThisWorkbook = Nothing\nEnd Sub\n";
        let project = calc_host_vba::prepare(
            &calc_host_vba::Placement::thread_default(),
            session.host(),
            "book.xlsm",
            &[
                ModuleSource { name: "Api".into(), source: code.into(), target: ModuleTarget::Standard },
                ModuleSource { name: "ThisWorkbook".into(), source: String::new(), target: ModuleTarget::Workbook },
            ],
            100_000,
            Some(backend),
        )
        .unwrap();
        project.clone().install(&mut session);
        let receipt = project.run_procedure(&mut session, "Api.Clear", &[]);
        let calc_host_vba::Outcome::Failed(why) = &receipt.outcome else { panic!("{backend:?}: {receipt:?}") };
        assert!(why.contains("Invalid use of property"), "{backend:?}: {why}");
        let sheet = session.host().sheets()[0].id();
        assert!(session.host().model().cell(calc_value::CellKey::new(sheet, 1, 2).unwrap()).is_none(), "{backend:?}");
    }
}

/// Excel 16.0.20625 (dc-2b973): of two `WithEvents` variables on one sheet the one set last runs
/// first, and setting a variable again puts it first again.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn of_two_withevents_variables_the_one_set_last_runs_first() {
    let watch = "Public WithEvents Sheet As Worksheet\nPublic Tag As String\nPrivate Sub Sheet_Change(ByVal Target As Range)\n History = History & Tag & \";\"\nEnd Sub\n";
    let api = "Private One As Watch\nPrivate Two As Watch\nPublic Sub Orders()\n Set One = New Watch\n One.Tag = \"one\"\n Set Two = New Watch\n Two.Tag = \"two\"\n Set One.Sheet = Worksheets(1)\n Set Two.Sheet = Worksheets(1)\n Worksheets(1).Range(\"A1\").Value = 1\n History = History & \"|\"\n Set One.Sheet = Worksheets(1)\n Worksheets(1).Range(\"A1\").Value = 2\n History = History & \"|\"\n Set Two.Sheet = Worksheets(1)\n Set One.Sheet = Nothing\n Set One.Sheet = Worksheets(1)\n Worksheets(1).Range(\"A1\").Value = 3\nEnd Sub\n";
    let orders = [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit]
        .map(|backend| run_book(backend, api, watch, "Api.Orders"));
    assert_eq!(orders, ["two;one;|one;two;|one;two;"; 2]);
}
