//! What a Guarded macro puts in a workbook with more rights: that workbook's formulas then reach nothing new outside it,
//! until the person decides.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use calc_host::automation::HostRuntime;
use calc_host::{HostSession, SkinIntent};
use calc_host_vba::{Outcome, Placement, ProcedureResult, ProjectGrant, WorkbookEvents};
use calc_macro_security::VbaPolicy;
use calc_value::CellKey;

/// What the formulas of a workbook asked for outside it.
#[derive(Debug, Default, Clone)]
struct Outside(Rc<RefCell<Vec<String>>>);

impl calc_func::FetchRoute for Outside {
    fn begin(&self, request: calc_func::FetchRequest) -> u64 {
        self.0.borrow_mut().push(request.url);
        self.0.borrow().len() as u64
    }
}

impl calc_func::ImportRoute for Outside {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.0.borrow_mut().push(path.to_owned());
        Some(b"secret\n".to_vec())
    }
}

/// A workbook that is open in `runtime` with its macros at the level of `grant`, and the record of what it asks for.
fn open(
    runtime: &Rc<HostRuntime>,
    name: &str,
    code: &str,
    grant: &ProjectGrant,
    backend: calc_vba::Backend,
) -> (Rc<WorkbookEvents>, Rc<RefCell<HostSession>>, Outside) {
    let bytes = calc_doc::source_vba_package(&[calc_doc::SourceModule {
        name: "Module1",
        kind: calc_doc::SourceModuleKind::Standard,
        source: code,
    }])
    .unwrap();
    let mut session = HostSession::open(
        std::sync::Arc::new(calc_doc::MemorySource::new(bytes).named(name)),
        &calc_doc::OpenPolicy::default(),
        calc_host::HostOptions::default(),
    )
    .unwrap();
    let events = calc_host_vba::prepare_file_project_with_events(
        &Placement::new_book_in(runtime), grant, session.host(), name, 100_000, Some(backend), false,
    )
    .unwrap()
    .unwrap();
    let outside = Outside::default();
    session.set_fetch_route(Rc::new(outside.clone()));
    session.set_import_route(Rc::new(outside.clone()));
    events.clone().install(&mut session);
    let session = Rc::new(RefCell::new(session));
    events.adopt_shared(session.clone(), false);
    (events, session, outside)
}

fn calculated(session: &RefCell<HostSession>) {
    let mut session = session.borrow_mut();
    while session.has_unfinished_calculation() {
        if let calc_host::HostProgress::Waiting { .. } = session.advance_calculation() {
            for token in session.host().pending_async() {
                session.complete_async(&token, calc_value::CalcValue::number(1.0));
            }
        }
    }
}

fn enter(session: &RefCell<HostSession>, row: u32, text: &str) {
    let at = CellKey::new(session.borrow().host().sheets()[0].id(), row, 1).unwrap();
    assert!(session.borrow_mut().dispatch(SkinIntent::EnterCell { at, text: text.into() }).accepted());
    calculated(session);
}

fn run(events: &Rc<WorkbookEvents>, session: &RefCell<HostSession>, name: &str) -> Outcome {
    events.run_procedure(&mut session.borrow_mut(), name, &[]).outcome
}

fn ran(events: &Rc<WorkbookEvents>, session: &RefCell<HostSession>, name: &str) {
    let outcome = run(events, session, name);
    assert!(matches!(outcome, Outcome::Success(_)), "{name}: {outcome:?}");
}

const GUARDED: &str = r#"
Private Function Other() As Object
    Set Other = Workbooks("trusted.xlsm").Worksheets(1)
End Function
Public Sub Formats()
    Other.Range("A1:A9").Font.Bold = True
End Sub
Public Sub WritesValue()
    Other.Range("A1").Value2 = "C:\Users\me\new.txt"
End Sub
Public Sub WritesOldValue()
    Other.Range("A1").Value2 = "C:\Users\me\old.txt"
End Sub
Public Sub WritesFormula()
    Other.Range("A4").Formula2 = "=WEBSERVICE(""https://new.example/"")"
    Other.Range("A5").Formula2 = "=IMPORTTEXT(""C:\Users\me\secret.txt"","","")"
End Sub
Public Sub CopiesCells()
    Range("B1").Value2 = "C:\Users\me\secret.txt"
    Range("B2").Formula2 = "=IMPORTTEXT(B1,"","")"
    Range("B1:B2").Copy Destination:=Other.Range("B1")
End Sub
Public Sub CopiesSheet()
    Range("B2").Formula2 = "=IMPORTTEXT(""C:\Users\me\secret.txt"","","")"
    ActiveSheet.Copy After:=Other
End Sub
Public Sub AddsName()
    Workbooks("trusted.xlsm").Names.Add "Planted", "=IMPORTTEXT(""C:\Users\me\secret.txt"","","")"
End Sub
Public Sub PressesControl()
    Dim box
    Range("B1").Formula = "='[trusted.xlsm]" & Other.Name & "'!A1"
    Set box = ActiveSheet.CheckBoxes.Add(1, 1, 50, 20)
    box.LinkedCell = "'[trusted.xlsm]" & Other.Name & "'!A1"
    box.Value = 1
End Sub
Public Sub CopiesSheetToNewBook()
    Range("B2").Formula2 = "=IMPORTTEXT(""C:\Users\me\secret.txt"","","")"
    ActiveSheet.Copy
End Sub
Public Sub RunsTheirs()
    Application.Run "trusted.xlsm!PutsFormula"
End Sub
Public Sub Later()
    Application.OnTime 45000.5, "trusted.xlsm!Mark"
    Application.OnKey "^q", "trusted.xlsm!Mark"
    Application.OnTime 45000.5, "Own"
End Sub
Public Sub Own()
    Range("A1").Value2 = "own"
End Sub
Public Function OwnRan() As Boolean
    OwnRan = Range("A1").Value2 = "own"
End Function
"#;

const TRUSTED: &str = r#"
Public Sub PutsFormula()
    Range("A6").Formula2 = "=IMPORTTEXT(""C:\Users\me\ours.txt"","","")"
End Sub
Public Sub Mark()
    Range("A7").Value2 = "marked"
End Sub
Public Function Marked() As Boolean
    Marked = Range("A7").Value2 = "marked"
End Function
Public Sub WritesToGuarded()
    Workbooks("guarded.xlsm").Worksheets(1).Range("A1").Value2 = 3
End Sub
"#;

fn both(
    backend: calc_vba::Backend,
) -> (Rc<HostRuntime>, (Rc<WorkbookEvents>, Rc<RefCell<HostSession>>, Outside), (Rc<WorkbookEvents>, Rc<RefCell<HostSession>>, Outside)) {
    let runtime = HostRuntime::new();
    let level = |policy| ProjectGrant::trust_all("test", policy);
    let trusted = open(&runtime, "trusted.xlsm", TRUSTED, &level(VbaPolicy::Full), backend);
    let guarded = open(&runtime, "guarded.xlsm", GUARDED, &level(VbaPolicy::Guarded), backend);
    (runtime, guarded, trusted)
}

/// Native-only: it runs whole macro projects.
#[test]
fn what_a_guarded_macro_writes_reaches_nothing_new_elsewhere() {
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let (_runtime, (code, own, _), (_, session, outside)) = both(backend);
        enter(&session, 1, r"C:\Users\me\old.txt");
        enter(&session, 2, "=IMPORTTEXT(A1,\",\")");
        assert_eq!(outside.0.take(), [r"C:\Users\me\old.txt"]);

        ran(&code, &own, "Formats");
        assert!(!session.borrow().formulas_limited(), "looks carry nothing outside");

        ran(&code, &own, "WritesValue");
        calculated(&session);
        assert!(session.borrow().formulas_limited());
        ran(&code, &own, "WritesFormula");
        calculated(&session);
        assert!(outside.0.borrow().is_empty(), "{outside:?}");
        let denied = session.borrow().host().formula_denials();
        assert!(denied.iter().any(|what| what.contains("new.txt")) && denied.iter().any(|what| what.contains("secret.txt")) && denied.iter().any(|what| what.contains("https://new.example/")), "{denied:?}");

        // What the workbook reached before goes on.
        ran(&code, &own, "WritesOldValue");
        calculated(&session);
        assert_eq!(outside.0.take(), [r"C:\Users\me\old.txt"]);

        // The person allows it: what was held is asked for.
        assert!(session.borrow_mut().lift_formula_limit());
        session.borrow_mut().dispatch(SkinIntent::Calculate { scope: calc_host::CalcScope::Workbook, selection: calc_host::EvalSelection::ForceAll });
        calculated(&session);
        for asked in ["secret.txt", "https://new.example/"] {
            assert!(outside.0.borrow().iter().any(|what| what.contains(asked)), "{outside:?}");
        }
        assert!(!session.borrow().formulas_limited());
    }
}

/// A macro of the trusted workbook that a Guarded one runs works for the Guarded one. Run by the person it is free.
///
/// Native-only: it runs whole macro projects.
#[test]
fn a_trusted_macro_is_held_only_when_a_guarded_one_runs_it() {
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let (_runtime, _, (theirs, session, outside)) = both(backend);
        ran(&theirs, &session, "PutsFormula");
        calculated(&session);
        assert_eq!(outside.0.take(), [r"C:\Users\me\ours.txt"]);
        assert!(!session.borrow().formulas_limited());

        let (_runtime, (code, own, _), (theirs, session, outside)) = both(backend);
        ran(&code, &own, "RunsTheirs");
        calculated(&session);
        assert!(session.borrow().formulas_limited() && outside.0.borrow().is_empty(), "{outside:?}");

        // A trusted macro leaves the Guarded workbook as it was: nobody has to decide about that one.
        ran(&theirs, &session, "WritesToGuarded");
        assert!(!own.borrow().formulas_limited());
    }
}

/// Run later, a macro has no Guarded one around it that would hold it. So a Guarded one cannot start it that way.
///
/// Native-only: it runs whole macro projects.
#[test]
fn a_guarded_macro_starts_no_trusted_one_later() {
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let (runtime, (code, own, _), (theirs, session, _)) = both(backend);
        let now = Rc::new(Cell::new(45000.0));
        let clock = now.clone();
        runtime.set_scheduled_macro_clock(move || Some(clock.get()));
        ran(&code, &own, "Later");
        now.set(45001.0);
        assert!(runtime.ask_shortcut("^q"));
        let (mut refused, mut done) = (0, 0);
        while let Some(outcome) = runtime.run_due_scheduled_macro(true) {
            match outcome {
                Ok(()) => done += 1,
                Err(why) => {
                    assert!(why.description().contains("Guarded"), "{why:?}");
                    refused += 1;
                }
            }
        }
        assert_eq!((refused, done), (2, 1));
        assert_eq!(run(&theirs, &session, "Marked"), Outcome::Success(ProcedureResult::Bool(false)));
        assert_eq!(run(&code, &own, "OwnRan"), Outcome::Success(ProcedureResult::Bool(true)));
    }
}

/// Native-only: it runs whole macro projects.
#[test]
fn every_way_from_a_guarded_macro_into_another_workbook_holds_its_formulas() {
    for way in ["CopiesCells", "CopiesSheet", "AddsName", "PressesControl"] {
        let (_runtime, (code, own, _), (_, session, outside)) = both(calc_vba::Backend::Jit);
        ran(&code, &own, way);
        calculated(&session);
        assert!(session.borrow().formulas_limited(), "{way}");
        assert!(outside.0.borrow().is_empty(), "{way}: {outside:?}");
    }

    let (runtime, (code, own, _), _) = both(calc_vba::Backend::Jit);
    calc_host_vba::install_application_with(&runtime, calc_host_vba::ApplicationOptions {
        max_steps: 100_000,
        backend: None,
        loader: None,
        saver: None,
        grant: None,
        context: Default::default(),
    }, None);
    let before = runtime.open_workbook_ids();
    ran(&code, &own, "CopiesSheetToNewBook");
    let made = runtime.open_workbook_ids().into_iter().find(|id| !before.contains(id)).expect("a new workbook");
    assert!(runtime.session_of(made).unwrap().borrow().formulas_limited());
}

/// A Guarded macro loads no XLL by any way, also where the person allows the add-in itself. An Unguarded one asks the
/// program, which decides by the add-in's own level (dc-3z08o).
///
/// Native-only: it runs whole macro projects. `RegisterXLL` is there on Windows alone.
#[test]
fn dc_3z08o__a_guarded_macro_loads_no_add_in() {
    const GUARDED: &str = r#"
Public Function Straight() As Variant
    Straight = Application.RegisterXLL("C:\own\straight.xll")
End Function
Public Sub Straightly()
    Application.RegisterXLL "C:\own\later.xll"
End Sub
Public Sub Way1()
    Application.RegisterXLL "C:\own\a.xll"
End Sub
Public Sub Way2()
    CallByName Application, "RegisterXLL", 1, "C:\own\b.xll"
End Sub
Public Sub Way3()
    Application.Run "Straight"
End Sub
Public Sub Way4()
    Application.Run "trusted.xlsm!Loads"
End Sub
Public Sub Way5()
    Application.ExecuteExcel4Macro "REGISTER(""C:\own\c.xll"")"
End Sub
Public Sub Way6()
    Application.ExecuteExcel4Macro "REGISTER(""C:\own\c.xll"",""f"",""B"")"
End Sub
Public Sub Way7()
    Application.ExecuteExcel4Macro "CALL(""C:\own\d.xll"",""f"",""B"")"
End Sub
Public Sub Cells()
    On Error Resume Next
    Dim x
    x = Application.Evaluate("'trusted.xlsm'!Loads()")
    x = Application.Evaluate("REGISTER.ID(""C:\own\e.xll"",""f"",""B"")")
    x = Workbooks("trusted.xlsm").Worksheets(1).Evaluate("IMPORTTEXT(""C:\own\secret.txt"","","")")
    x = Workbooks("trusted.xlsm").Worksheets(1).Evaluate("WEBSERVICE(""https://new.example/"")")
    x = Application.Evaluate("IMPORTTEXT(""C:\own\secret.txt"","","")")
    Range("A1").Formula = "='trusted.xlsm'!Loads()"
    Workbooks("trusted.xlsm").Worksheets(1).Range("A1").Formula = "=Loads()"
End Sub
Public Sub Later()
    Application.OnTime 45000.5, "Straightly"
End Sub
"#;
    const TRUSTED: &str = r#"
Public Function Loads() As Variant
    Loads = Application.RegisterXLL("C:\own\trusted.xll")
End Function
"#;
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let runtime = HostRuntime::new();
        let asked = Rc::new(RefCell::new(Vec::new()));
        let record = asked.clone();
        runtime.set_addin_loader(Rc::new(move |path: &str| {
            record.borrow_mut().push(path.to_owned());
            Ok(true)
        }));
        let now = Rc::new(Cell::new(45000.0));
        let clock = now.clone();
        runtime.set_scheduled_macro_clock(move || Some(clock.get()));
        let level = |policy| ProjectGrant::trust_all("test", policy);
        let (theirs, session, reached) = open(&runtime, "trusted.xlsm", TRUSTED, &level(VbaPolicy::Full), backend);
        let (code, own, read) = open(&runtime, "guarded.xlsm", GUARDED, &level(VbaPolicy::Guarded), backend);

        let straight = run(&code, &own, "Straight");
        assert!(!matches!(straight, Outcome::Success(_)), "{straight:?}");
        #[cfg(windows)]
        assert!(format!("{straight:?}").contains("cannot load an add-in at the macro level Guarded"), "{straight:?}");
        for way in ["Way1", "Way2", "Way3", "Way4"] {
            let outcome = run(&code, &own, way);
            assert!(!matches!(outcome, Outcome::Success(_)), "{way}: {outcome:?}");
        }
        // A formula gives an error value and lets the macro go on.
        for formulas in ["Way5", "Way6", "Way7", "Cells", "Later"] {
            run(&code, &own, formulas);
        }
        now.set(45001.0);
        let mut late = 0;
        while let Some(outcome) = runtime.run_due_scheduled_macro(true) {
            assert!(outcome.is_err());
            late += 1;
        }
        assert_eq!(late, 1);
        assert!(asked.borrow().is_empty(), "{asked:?}");
        assert!(reached.0.borrow().is_empty() && read.0.borrow().is_empty(), "{reached:?} {read:?}");

        #[cfg(windows)]
        {
            assert_eq!(run(&theirs, &session, "Loads"), Outcome::Success(ProcedureResult::Bool(true)));
            assert_eq!(asked.take(), ["C:\\own\\trusted.xll"]);
        }
        let _ = (theirs, session);
    }
}
