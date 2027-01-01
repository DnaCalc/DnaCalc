//! dc-snz.3: use the application's controller, also compiled and run in the browsers.
use calc_func::value::{CalcValue, WorksheetErrorCode};
use dna_onecalc::port::{LocalPort, Reply, Request, SessionPort};
use dna_onecalc::{InputValue, Session};

#[derive(Debug)]
struct ProviderValue(f64);

impl calc_func::UserFunction for ProviderValue {
    fn call(&self, _: &[CalcValue]) -> Result<CalcValue, String> {
        Ok(CalcValue::number(self.0))
    }
}

fn session() -> Session {
    let mut session = Session::new("Sheet1").unwrap();
    session.set_formula_cell("H1").unwrap();
    session
        .set_input("A1", InputValue::number(40.0).unwrap())
        .unwrap();
    session
}

fn result(session: &mut Session, formula: &str) -> CalcValue {
    session.set_formula(formula);
    let calculation = session.calculate();
    calculation
        .result
        .unwrap_or_else(|| panic!("{formula}: {:?}", calculation.diagnostics))
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn typed_vba_load_and_unload_preserve_other_callable_providers() {
    let provider = |number| {
        let mut functions = calc_fml::CallableTable::new();
        functions
            .register("ProviderValue", std::rc::Rc::new(ProviderValue(number)))
            .unwrap();
        functions
    };
    let mut port = LocalPort::new(session());
    port.session_mut().set_user_functions(provider(7.0));
    assert!(matches!(
        port.send(Request::LoadVba {
            name: "Math".into(),
            source: calc_vba::EXAMPLE_MODULE.into(),
        }),
        Reply::Functions { .. }
    ));
    let combined = "=ProviderValue()+Math.Add2(A1,2)";
    assert_eq!(result(port.session_mut(), combined), CalcValue::number(49.0));
    port.session_mut().set_user_functions(provider(8.0));
    assert_eq!(result(port.session_mut(), combined), CalcValue::number(50.0));
    assert!(matches!(port.send(Request::UnloadVba), Reply::Accepted));
    assert_eq!(
        result(port.session_mut(), "=ProviderValue()"),
        CalcValue::number(8.0)
    );
    assert_eq!(
        result(port.session_mut(), "=Math.Add2(A1,2)"),
        CalcValue::error(WorksheetErrorCode::Name)
    );

    assert!(matches!(
        port.send(Request::LoadVba {
            name: "Math".into(),
            source: calc_vba::EXAMPLE_MODULE.into(),
        }),
        Reply::Functions { .. }
    ));
    assert!(matches!(port.send(Request::New), Reply::Opened(_)));
    assert_eq!(
        result(port.session_mut(), "=ProviderValue()"),
        CalcValue::number(8.0)
    );
    assert!(!port.session().has_vba_module());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn vba_add2_reads_the_grid_and_reload_uses_new_code() {
    let mut s = session();
    s.load_vba_module("Math", calc_vba::EXAMPLE_MODULE, 1000)
        .unwrap();
    // ADD2 is a grid address; qualifying the procedure selects the module.
    assert_eq!(
        result(&mut s, "=Add2(A1,2)"),
        CalcValue::error(WorksheetErrorCode::Ref)
    );
    assert_eq!(result(&mut s, "=Math.Add2(A1,2)"), CalcValue::number(42.0));
    let calculation = s.calculate();
    assert_eq!(calculation.reads.len(), 1);
    assert!(calculation.diagnostics.is_empty());
    assert_eq!(result(&mut s, "=mAtH.aDd2(A1,2)"), CalcValue::number(42.0));
    assert_eq!(
        result(&mut s, "=SUM(Math.Add2(A1,2),1)"),
        CalcValue::number(43.0)
    );

    s.load_vba_module(
        "Math",
        &calc_vba::EXAMPLE_MODULE.replace("a + b", "a + b + 10"),
        1000,
    )
    .unwrap();
    assert_eq!(result(&mut s, "=Math.Add2(A1,2)"), CalcValue::number(52.0));
    assert!(
        s.load_vba_module("Math", "Function Broken(\n", 1000)
            .is_err()
    );
    assert_eq!(result(&mut s, "=Math.Add2(A1,2)"), CalcValue::number(52.0));
    s.clear_user_functions();
    assert_eq!(
        result(&mut s, "=Math.Add2(A1,2)"),
        CalcValue::error(WorksheetErrorCode::Name)
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn vba_errors_and_runaway_code_return_worksheet_errors() {
    let mut s = session();
    let source = format!(
        "{}\nPublic Function Spin()\n On Error Resume Next\n Do\n Loop\nEnd Function\nPublic Function Fail()\n Err.Raise 5\nEnd Function\nPublic Function SheetError()\n SheetError = CVErr(2042)\nEnd Function\n",
        calc_vba::EXAMPLE_MODULE
    );
    s.load_vba_module("Math", &source, 1000).unwrap();
    assert_eq!(
        result(&mut s, "=IF(FALSE,Spin(),Math.Add2(A1,2))"),
        CalcValue::number(42.0)
    );
    for (formula, diagnostic) in [
        ("=Spin()", "budget"),
        ("=Fail()", "VBA error 5"),
        ("=Math.Add2(1)", "arguments"),
    ] {
        assert_eq!(
            result(&mut s, formula),
            CalcValue::error(WorksheetErrorCode::Value)
        );
        assert!(format!("{:?}", s.calculate().diagnostics).contains(diagnostic));
    }
    assert_eq!(
        result(&mut s, "=SheetError()"),
        CalcValue::error(WorksheetErrorCode::NA)
    );
    assert!(s.calculate().diagnostics.is_empty());
    assert_eq!(result(&mut s, "=IFERROR(Spin(),7)"), CalcValue::number(7.0));
    // The budget starts again for the next call, even after an exhausted call.
    assert_eq!(result(&mut s, "=Math.Add2(A1,2)"), CalcValue::number(42.0));
    // A later evaluation fault does not erase an earlier UDF failure's diagnostic.
    s.set_formula("=LET(t,Fail(),Z9)");
    let failed = s.calculate();
    assert!(failed.result.is_none());
    assert_eq!(failed.diagnostics.len(), 2);
    assert!(format!("{:?}", failed.diagnostics[0]).contains("VBA error 5"));
    assert!(matches!(
        failed.diagnostics[1],
        dna_onecalc::Diagnostic::Eval(_)
    ));
    s.load_vba_module("Math", calc_vba::EXAMPLE_MODULE, 0)
        .unwrap();
    assert_eq!(
        result(&mut s, "=Math.Add2(A1,2)"),
        CalcValue::error(WorksheetErrorCode::Value)
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn vba_preserves_values_rectangles_and_private_byref_inputs() {
    let mut s = session();
    s.load_vba_module("Values", "Public Function Echo(a)\n Echo = a\nEnd Function\nPublic Function Mutate(a)\n a = 99\n Mutate = a\nEnd Function\n", 1000).unwrap();
    s.set_input("B1", InputValue::text("λ\0🙂").unwrap())
        .unwrap();
    s.set_input("A2", InputValue::logical(true)).unwrap();
    s.set_input("B2", InputValue::error(WorksheetErrorCode::NA))
        .unwrap();
    let value = result(&mut s, "=Echo(A1:B2)");
    let array = value.as_array().expect("a rectangular result");
    assert_eq!((array.shape().rows, array.shape().cols), (2, 2));
    for (row, col, address) in [(0, 0, "A1"), (0, 1, "B1"), (1, 0, "A2"), (1, 1, "B2")] {
        assert_eq!(
            array.get(row, col).unwrap(),
            s.input(s.cell(address).unwrap()).unwrap().value()
        );
    }
    s.set_input("C1", InputValue::blank()).unwrap();
    assert_eq!(result(&mut s, "=Echo(C1)"), CalcValue::number(0.0));
    assert_eq!(result(&mut s, "=Mutate(A1)"), CalcValue::number(99.0));
    assert_eq!(
        s.input(s.cell("A1").unwrap()).unwrap().value(),
        &CalcValue::number(40.0)
    );
    assert_eq!(
        result(&mut s, "=Echo(NA())"),
        CalcValue::error(WorksheetErrorCode::NA)
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn vba_optional_paramarray_and_project_storage_use_the_controller_session() {
    let mut s = session();
    let source = "Private n As Long\nPublic Function Counter() As Long\n n = n + 1\n Counter = n\nEnd Function\nPublic Function Peek() As Long\n Peek = n\nEnd Function\nPublic Function Defaults(Optional x As Long = 7, Optional y As Long = 2) As Long\n Defaults = x + y\nEnd Function\nPublic Function MissingArg(Optional x) As Boolean\n MissingArg = IsMissing(x)\nEnd Function\nPublic Function PackSize(ParamArray x() As Variant) As Long\n PackSize = UBound(x) - LBound(x) + 1\nEnd Function\n";
    s.load_vba_module("State", source, 1000).unwrap();
    assert_eq!(result(&mut s, "=Counter()"), CalcValue::number(1.0));
    assert_eq!(result(&mut s, "=Counter()"), CalcValue::number(2.0));
    assert_eq!(result(&mut s, "=Peek()"), CalcValue::number(2.0));
    assert_eq!(result(&mut s, "=Defaults()"), CalcValue::number(9.0));
    assert_eq!(
        result(&mut s, "=Defaults(,3)"),
        CalcValue::number(10.0),
        "{:?}",
        s.calculate().diagnostics
    );
    assert_eq!(result(&mut s, "=MissingArg()"), CalcValue::logical(true));
    assert_eq!(result(&mut s, "=MissingArg(0)"), CalcValue::logical(false));
    assert_eq!(result(&mut s, "=PackSize()"), CalcValue::number(0.0));
    assert_eq!(result(&mut s, "=PackSize(1,2,3)"), CalcValue::number(3.0));
    s.load_vba_module("State", source, 1000).unwrap();
    assert_eq!(result(&mut s, "=Counter()"), CalcValue::number(1.0));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn vba_worksheet_callbacks_and_variant_arguments_use_the_values_only_profile() {
    let mut s = session();
    s.set_input("A2", InputValue::number(2.0).unwrap()).unwrap();
    let source = r#"Public Function CatchWorksheetError()
 On Error GoTo Failed
 CatchWorksheetError = Application.WorksheetFunction.Match("missing", Array(1, 2), 0)
 Exit Function
Failed:
 CatchWorksheetError = Err.Number
End Function
Public Function ArgType(a)
 ArgType = TypeName(a)
End Function
Public Function ArgVarType(a)
 ArgVarType = VarType(a)
End Function
Public Function CatchVarType(a)
 On Error Resume Next
 CatchVarType = VarType(a)
 CatchVarType = 7
End Function
Public Function TypedLong(x As Long)
 TypedLong = x
End Function
"#;
    // A load that names no engine uses the JIT where DNA Calc has one (dc-irxz8).
    let registrations = calc_vba::load_module("Grid", source, 1000).unwrap();
    let usual = if cfg!(any(target_arch = "x86_64", all(target_os = "macos", target_arch = "aarch64"))) { "backend: Jit" } else { "backend: Interpreter" };
    assert!(format!("{registrations:?}").contains(usual), "{registrations:?}");
    s.load_vba_module("Grid", source, 1000).unwrap();
    assert_eq!(
        result(&mut s, "=CatchWorksheetError()"),
        CalcValue::number(1004.0)
    );
    assert_eq!(
        result(&mut s, "=ArgType(A1)"),
        CalcValue::text(calc_func::value::ExcelText::from_utf16_code_units(
            "Range".encode_utf16().collect()
        ))
    );
    assert_eq!(result(&mut s, "=ArgVarType(A1)"), CalcValue::number(5.0));
    assert_eq!(
        result(&mut s, "=ArgVarType(A1:A2)"),
        CalcValue::number(8204.0)
    );
    s.set_input("A3", InputValue::blank()).unwrap();
    assert_eq!(result(&mut s, "=ArgVarType(A3)"), CalcValue::number(0.0));
    s.set_input("A1", InputValue::text("typed").unwrap())
        .unwrap();
    assert_eq!(result(&mut s, "=ArgVarType(A1)"), CalcValue::number(8.0));
    s.set_input("A1", InputValue::number(41.0).unwrap())
        .unwrap();
    assert_eq!(result(&mut s, "=TypedLong(3.5)"), CalcValue::number(4.0));
    assert_eq!(
        result(&mut s, "=TypedLong(NA())"),
        CalcValue::error(WorksheetErrorCode::Value)
    );
    s.set_formula("=IFERROR(CatchVarType(Z9),7)");
    let missing = s.calculate();
    assert!(missing.result.is_none());
    assert!(format!("{:?}", missing.diagnostics).contains("MissingInput"));
}

/// dc-svqh: OneCalc hosts functions, DNA Calc hosts workbooks. A function with an `As Range`
/// parameter is refused at registration, and `Application.Caller` is refused when it runs, both
/// with "needs a workbook: open in DNA Calc"; the module's other functions load and run.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn the_values_only_profile_refuses_range_parameters_and_caller() {
    let mut s = session();
    s.load_vba_module(
        "Needs",
        "Public Function RangeCount(r As Range)
 RangeCount = r.Count
End Function
Public Function CallerAddress()
 CallerAddress = Application.Caller.Address
End Function
Public Function Plain(x As Double) As Double
 Plain = x + 1
End Function
",
        1000,
    )
    .unwrap();
    s.set_formula("=Plain(1)");
    let plain = s.calculate();
    assert_eq!(
        plain.result,
        Some(CalcValue::number(2.0)),
        "{:?}",
        plain.diagnostics
    );
    for formula in ["=RangeCount(A1:A2)", "=CallerAddress()"] {
        s.set_formula(formula);
        let outcome = s.calculate();
        assert!(outcome.result.is_none(), "{formula}: {outcome:?}");
        assert!(
            format!("{:?}", outcome.diagnostics).contains("needs a workbook: open in DNA Calc"),
            "{formula}: {:?}",
            outcome.diagnostics
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn vba_warm_code_reloads_fresh_state_and_cache_clear_keeps_live_calls_valid() {
    calc_vba::clear_code_cache();
    let before = calc_vba::code_cache_stats();
    let mut s = session();
    let source = "Private n As Long\nPublic Function WarmCounter() As Long\n n = n + 1\n WarmCounter = n\nEnd Function\n";
    s.load_vba_module("Warm", source, 1000).unwrap();
    assert_eq!(result(&mut s, "=WarmCounter()"), CalcValue::number(1.0));
    s.load_vba_module("Warm", source, 1000).unwrap();
    assert_eq!(result(&mut s, "=WarmCounter()"), CalcValue::number(1.0));
    let warm = calc_vba::code_cache_stats();
    assert_eq!(warm.hits, before.hits + 1);
    assert_eq!(warm.misses, before.misses + 1);
    // Only the JIT compiles, and the second load takes the first one's code.
    let compiled = u64::from(cfg!(any(target_arch = "x86_64", all(target_os = "macos", target_arch = "aarch64"))));
    assert_eq!(warm.compilations, before.compilations + compiled);
    calc_vba::clear_code_cache();
    assert_eq!(result(&mut s, "=WarmCounter()"), CalcValue::number(2.0));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn vba_callbacks_use_measured_methods_without_formula_lifting_or_swallowed_refusals() {
    let mut s = session();
    s.set_input("A2", InputValue::number(2.0).unwrap()).unwrap();
    let source = r#"Public Function FindValue(x)
 FindValue = Application.WorksheetFunction.Match(x, Array(2, 40), 0)
End Function
Public Function UnsupportedCallback()
 On Error Resume Next
 UnsupportedCallback = Application.WorksheetFunction.Round(1.5, 0)
 UnsupportedCallback = 7
End Function
"#;
    s.load_vba_module("Callbacks", source, 1000).unwrap();
    assert_eq!(result(&mut s, "=FindValue(A1)"), CalcValue::number(2.0));
    for formula in [
        "=IFERROR(UnsupportedCallback(),9)",
        "=IFERROR(FindValue(A1:A2),9)",
        "=IFERROR(FindValue({2,40}),9)",
    ] {
        s.set_formula(formula);
        let outcome = s.calculate();
        assert!(outcome.result.is_none(), "{formula}: {outcome:?}");
        assert!(
            format!("{:?}", outcome.diagnostics).contains("NotModelled")
                || format!("{:?}", outcome.diagnostics).contains("AreaAsValue")
        );
    }
}

/// A class the machine does not have is Excel's error 429: `On Error` catches it, whether the
/// source names the class or computes its name, and the usual test for a running program (try
/// `GetObject`, then `CreateObject`) goes on past it (OBJECT_MODEL.md 8a).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_missing_com_class_is_an_ordinary_error_429() {
    let mut s = session();
    let source = r#"Public Function Caught()
 On Error Resume Next
 Dim d As Object
 Set d = GetObject(, "No.Such.Class")
 Caught = Err.Number
 Err.Clear
 If d Is Nothing Then Set d = CreateObject("No.Such.Class")
 Caught = Caught & "," & Err.Number
 Err.Clear
 Dim name As String
 name = "No.Such"
 Set d = CreateObject(name & ".Class")
 Caught = Caught & "," & Err.Number & "," & (d Is Nothing)
End Function
Public Function Uncaught()
 Dim d As Object
 Set d = CreateObject("No.Such.Class")
 Uncaught = 7
End Function
"#;
    s.load_vba_module("Late", source, 1000).unwrap();
    s.set_formula("=Caught()");
    let outcome = s.calculate();
    assert_eq!(outcome.result, Some(CalcValue::text(calc_func::value::ExcelText::from_interop_assignment("429,429,429,True"))), "{outcome:?}");
    s.set_formula("=IFERROR(Uncaught(),9)");
    let outcome = s.calculate();
    assert_eq!(outcome.result, Some(CalcValue::number(9.)), "{outcome:?}");
}

/// Native Dictionary executes through the application in Guarded without a COM activation.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn native_dictionary_is_available_in_guarded_without_a_policy_request() {
    // CalcVBA keeps `PolicyMode::Safe` for DNA Calc's Guarded until the post-vx1 rename (dc-8ovd).
    let context = calc_vba::LoadContext::default().with_policy(calc_vba::policy::PolicyMode::Safe);
    let mut s = session();
    s.load_vba_module_in(&context, "NativeDictionary", "Public Function DictionaryValue() As Long\n Dim d As Object\n Set d = CreateObject(\"Scripting.Dictionary\")\n d.Add \"x\", 7\n DictionaryValue = d(\"x\")\nEnd Function\n", 100_000).unwrap();
    s.set_formula("=DictionaryValue()");
    assert_eq!(s.calculate().result, Some(CalcValue::number(7.)));
    assert_eq!(context.audit().unwrap().drain().total, 0);
}

/// dc-0f1k.4: Excel's default for macro files. An .xlsm with the Mark of the Web (zone 3 or 4)
/// never runs its project here and cannot be enabled; any other opens disabled and can be
/// enabled for that file. Either way the project part is held and a save writes it back.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_macro_file_opens_disabled_and_the_mark_of_the_web_blocks_it() {
    use dna_onecalc::port::{LocalPort, MacrosView, Reply, Request, SessionPort};
    for (input_bytes, can_compile) in example_contract_inputs() {
        for (origin, expected) in [
            (dna_onecalc::FileOrigin::Zone(3), MacrosView::Blocked),
            (dna_onecalc::FileOrigin::Zone(4), MacrosView::Blocked),
            (dna_onecalc::FileOrigin::Zone(2), MacrosView::Disabled),
            (dna_onecalc::FileOrigin::Zone(0), MacrosView::Disabled),
            (dna_onecalc::FileOrigin::Local, MacrosView::Disabled),
            (dna_onecalc::FileOrigin::Network, MacrosView::Blocked),
            (dna_onecalc::FileOrigin::Unknown, MacrosView::Blocked),
        ] {
            let mut port = LocalPort::new(Session::new("Sheet1").unwrap());
            let Reply::Opened(opened) = port.send(Request::Open {
                name: "DnaExamples.xlsm".into(),
                bytes: input_bytes.clone(),
                origin,
            }) else {
                panic!("opened")
            };
            let view = opened.project.expect("the file's project");
            assert_eq!(view.macros, expected, "{origin:?}");
            // The Blocked bar names the real reason, not always "the internet".
            match origin {
                dna_onecalc::FileOrigin::Unknown => {
                    assert_eq!(view.block_reason, "The file origin could not be verified");
                }
                dna_onecalc::FileOrigin::Network => {
                    assert_eq!(view.block_reason, "This file was opened from the network");
                }
                dna_onecalc::FileOrigin::Zone(3 | 4) => {
                    assert!(view.block_reason.contains("internet or another computer"), "{view:?}");
                }
                _ => assert!(view.block_reason.is_empty(), "{view:?}"),
            }
            assert!(
                view.functions.is_empty() && !view.notes.is_empty(),
                "{view:?}"
            );
            assert_eq!(
                port.session().project().map(|p| p.is_running()),
                Some(false)
            );
            let reply = port.send(Request::EnableMacros);
            if expected == MacrosView::Blocked {
                assert!(
                    matches!(&reply, Reply::Refused { message } if message == &origin.block().unwrap().to_string()),
                    "{reply:?}"
                );
                assert_eq!(
                    port.session().project().map(|p| p.macros),
                    Some(dna_onecalc::MacroState::Blocked(origin.block().unwrap()))
                );
            } else if can_compile {
                assert!(matches!(reply, Reply::Opened(_)), "{origin:?}: {reply:?}");
            } else {
                assert!(
                    matches!(&reply, Reply::Refused { message } if message.contains("Scripting") && message.contains("cannot be resolved on this platform") && message.contains("dc-0f1k.4")),
                    "{origin:?}: {reply:?}"
                );
                assert_eq!(
                    port.session().project().map(|p| p.macros),
                    Some(dna_onecalc::MacroState::Disabled)
                );
                assert_eq!(
                    port.session().project().map(|p| p.is_running()),
                    Some(false)
                );
            }
            let Reply::File { bytes, .. } = port.send(Request::Save) else {
                panic!("saved")
            };
            let saved = calc_doc::read_session(bytes, dna_onecalc::file::NAMESPACE).unwrap();
            let original = calc_doc::read_vba_file(input_bytes.clone())
                .unwrap()
                .unwrap();
            assert_eq!(saved.vba.map(|v| v.project), Some(original.project));
        }
    }
}

// dc-0f1k.4: an .xlsm session's own VBA project, through the port the page uses. The project is
// DNA Calc's example add-in project as Excel saved it; its cases hold Excel's answers
// (crates/calc-xll-reference/fixture/vba, measured in an owned Excel session).
const EXAMPLES_XLSM: &[u8] =
    include_bytes!("../../../crates/calc-xll-reference/fixture/vba/DnaExamples.xlsm");
const EXAMPLE_CASES: &str =
    include_str!("../../../crates/calc-xll-reference/fixture/vba/x9-vba-cases.json");

// Run the complete original project and the existing minimal source-editing control.
// Scripting.Dictionary is native, so both compile on every platform.
fn examples_for_portable_contract() -> Vec<u8> {
    if cfg!(windows) {
        return EXAMPLES_XLSM.to_vec();
    }
    examples_with_module(
        "Public DnaOpened As Long\r\nPublic DnaInstalled As Boolean\r\nPublic Function DnaAdd(ByVal a As Double, ByVal b As Double) As Double\r\n    DnaAdd = a + b\r\nEnd Function\r\n",
    )
}

fn example_contract_inputs() -> Vec<(Vec<u8>, bool)> {
    let mut inputs = vec![(EXAMPLES_XLSM.to_vec(), true)];
    if !cfg!(windows) {
        inputs.push((examples_for_portable_contract(), true));
    }
    inputs
}

fn opened_examples() -> (dna_onecalc::port::LocalPort, dna_onecalc::port::Opened) {
    opened_example_bytes(EXAMPLES_XLSM.to_vec())
}

fn opened_example_bytes(
    bytes: Vec<u8>,
) -> (dna_onecalc::port::LocalPort, dna_onecalc::port::Opened) {
    use dna_onecalc::port::{LocalPort, Reply, Request, SessionPort};
    let mut port = LocalPort::new(Session::new("Sheet1").unwrap());
    let reply = port.send(Request::Open {
        name: "DnaExamples.xlsm".into(),
        bytes,
        origin: dna_onecalc::FileOrigin::Local,
    });
    let Reply::Opened(opened) = reply else {
        panic!("{reply:?}")
    };
    (port, *opened)
}

/// What the page shows for `formula` in H1: its value text, or why there is none.
fn shown(port: &mut dna_onecalc::port::LocalPort, formula: &str) -> String {
    use dna_onecalc::port::{Reply, Request, SessionPort};
    port.send(Request::SetFormulaCell {
        address: "H1".into(),
    });
    port.send(Request::SetFormula {
        text: formula.into(),
    });
    match port.send(Request::Calculate) {
        Reply::Calculated(view) => view
            .value
            .unwrap_or_else(|| format!("not calculated: {}", view.diagnostics.join(" | "))),
        other => panic!("{formula}: {other:?}"),
    }
}

/// Excel's answer for a case in the typed form the session's view gives (`number 42`,
/// `text "a"`, `logical TRUE`, `error #N/A`).
fn excel_text(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::Number(n) => format!("number {}", n.as_f64().unwrap()),
        serde_json::Value::String(s) => format!("text \"{}\"", s.replace('"', "\"\"")),
        serde_json::Value::Bool(b) => if *b { "logical TRUE" } else { "logical FALSE" }.into(),
        serde_json::Value::Object(o) => format!("error {}", o["error"].as_str().unwrap()),
        other => panic!("{other}"),
    }
}

// The engine supplies Scripting.Dictionary on every platform. OneCalc's values-only
// profile refuses the four `As Range` functions; DNA Calc's worker test covers them.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_xlsm_session_compiles_its_project_and_answers_its_cases_as_excel_did() {
    use dna_onecalc::port::{MacrosView, Reply, Request, SessionPort};
    let (mut port, opened) = opened_examples();
    // Excel's default: a macro file opens with macros disabled, nothing compiled or run.
    let held = opened.project.expect("the file's project");
    assert_eq!(held.macros, MacrosView::Disabled);
    assert!(held.functions.is_empty(), "{held:?}");
    assert_ne!(shown(&mut port, "=DnaAdd(40,2)"), "number 42");
    let Reply::Opened(enabled) = port.send(Request::EnableMacros) else {
        panic!("enabling macros answers the file as opened")
    };
    let project = enabled.project.expect("the file's project");
    assert_eq!(project.macros, MacrosView::Enabled);
    assert!(
        project
            .functions
            .iter()
            .any(|f| f.eq_ignore_ascii_case("DnaDistinct")),
        "{project:?}"
    );
    assert!(project.notes.is_empty(), "{project:?}");
    let cases: Vec<serde_json::Value> = serde_json::from_str(EXAMPLE_CASES).unwrap();
    let mut differences = Vec::new();
    let mut workbook_refusals = Vec::new();
    let mut matched = 0;
    for case in &cases {
        let formula = case["formula"].as_str().unwrap();
        let ours = shown(&mut port, formula);
        if [
            "=DnaCells(A1:B3)",
            "=DnaWhere(A1:B3)",
            "=DnaTryWriteArg(Z99)",
            "=DnaWriteArg(Z99)",
        ]
        .contains(&formula)
        {
            assert!(
                ours.starts_with("not calculated:")
                    && ours.contains("needs a workbook: open in DNA Calc"),
                "{formula}: {ours}"
            );
            workbook_refusals.push(formula);
            continue;
        }
        let excel = excel_text(case.get("xlsm_value").unwrap_or(&case["value"]));
        if ours != excel {
            differences.push(format!("{formula}: OneCalc {ours:?}, Excel {excel:?}"));
        } else {
            matched += 1;
        }
    }
    println!(
        "OneCalc file route: matched {matched}, mismatched {}, refused {}, cases {}",
        differences.len(),
        workbook_refusals.len(),
        cases.len()
    );
    assert_eq!(workbook_refusals.len(), 4);
    // Refusals remain failures against Excel; these four are the reviewed OneCalc
    // profile boundary (dc-svqh). Every supported function must match Excel.
    assert!(differences.is_empty(), "{differences:#?}");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_xlsm_session_saves_its_project_part_unchanged_and_an_edit_changes_it() {
    use dna_onecalc::port::{Reply, Request, SessionPort};
    for (input_bytes, can_compile) in example_contract_inputs() {
        let (mut port, opened) = opened_example_bytes(input_bytes.clone());
        let held = opened.project.expect("the file's project");
        assert_eq!(held.macros, dna_onecalc::port::MacrosView::Disabled);
        let original = calc_doc::read_vba_file(input_bytes).unwrap().unwrap();
        port.send(Request::SetFormula {
            text: "=1+1".into(),
        });
        let Reply::File { name, bytes } = port.send(Request::Save) else {
            panic!("saved")
        };
        assert_eq!(name, "DnaExamples.xlsm");
        let saved = calc_doc::read_session(bytes, dna_onecalc::file::NAMESPACE).unwrap();
        assert_eq!(
            saved.vba.as_ref().map(|v| &v.project),
            Some(&original.project)
        );
        assert_eq!(
            saved
                .vba
                .as_ref()
                .and_then(|v| v.sheet_code_name.as_deref()),
            Some("Sheet1")
        );
        let reply = port.send(Request::EnableMacros);
        if !can_compile {
            assert!(
                matches!(&reply, Reply::Refused { message } if message.contains("Scripting") && message.contains("cannot be resolved on this platform") && message.contains("dc-0f1k.4")),
                "{reply:?}"
            );
            assert_eq!(
                port.session().project().map(|p| p.macros),
                Some(dna_onecalc::MacroState::Disabled)
            );
            assert_eq!(
                port.session().project().map(|p| p.is_running()),
                Some(false)
            );
        } else {
            let Reply::Opened(enabled_view) = reply else {
                panic!("enabled: {reply:?}")
            };
            assert!(
                enabled_view
                    .project
                    .is_some_and(|p| !p.functions.is_empty())
            );
            assert_eq!(shown(&mut port, "=DnaAdd(40,2)"), "number 42");
        }
        let Reply::File { name, bytes } = port.send(Request::Save) else {
            panic!("saved after activation")
        };
        assert_eq!(name, "DnaExamples.xlsm");
        let saved = calc_doc::read_session(bytes, dna_onecalc::file::NAMESPACE).unwrap();
        assert_eq!(
            saved.vba.as_ref().map(|v| &v.project),
            Some(&original.project)
        );
        assert_eq!(
            saved
                .vba
                .as_ref()
                .and_then(|v| v.sheet_code_name.as_deref()),
            Some("Sheet1")
        );
        if can_compile {
            let reply = port.send(Request::LoadVba {
                name: "Extra".into(),
                source: "Public Function DnaTwice(ByVal x As Double) As Double\r\n    DnaTwice = 2 * x\r\nEnd Function\r\n".into(),
            });
            assert!(
                matches!(&reply, Reply::Functions { names } if names.iter().any(|n| n.eq_ignore_ascii_case("DnaTwice"))),
                "{reply:?}"
            );
            assert_eq!(shown(&mut port, "=DnaTwice(21)"), "number 42");
            assert_eq!(shown(&mut port, "=DnaAdd(40,2)"), "number 42");
            let Reply::File { bytes, .. } = port.send(Request::Save) else {
                panic!("saved")
            };
            let edited = calc_doc::read_session(bytes, dna_onecalc::file::NAMESPACE).unwrap();
            let blob = edited.vba.unwrap().project;
            assert_ne!(blob, original.project);
            let project = calc_vba::read_office_project(&blob).unwrap();
            assert!(
                project
                    .modules()
                    .iter()
                    .any(|m| m.name == "Extra" && m.source.contains("DnaTwice = 2 * x"))
            );
            // ThisWorkbook, Sheet1, DnaExamples, DnaSimple, DnaCounter and the edit's Extra.
            assert_eq!(project.modules().len(), 6);
        }
    }
}

/// Native-only: activation reaches the system's COM. `New Scripting.Dictionary` (early bound, a
/// referenced class), `CreateObject` of another class of that library and of one no reference
/// names, and calls on each, as in Excel.
#[cfg(windows)]
#[test]
fn outside_classes_are_made_and_called_early_and_late() {
    use dna_onecalc::port::{Reply, Request, SessionPort};
    let (mut port, _) = opened_examples();
    port.send(Request::EnableMacros);
    let reply = port.send(Request::LoadVba {
        name: "Late".into(),
        source: "Public Function EarlyCount() As Long\r\n    Dim d As New Scripting.Dictionary\r\n    d.Add \"a\", 1\r\n    EarlyCount = d.Count\r\nEnd Function\r\nPublic Function LateName() As String\r\n    Dim d As Object\r\n    Set d = CreateObject(\"Scripting.FileSystemObject\")\r\n    LateName = d.GetFileName(\"C:\\a\\b.txt\")\r\nEnd Function\r\nPublic Function LateVariant() As String\r\n    Dim d As Variant, id As String\r\n    id = \"MSXML2.\" & \"DOMDocument.6.0\"\r\n    Set d = CreateObject(id)\r\n    d.loadXML \"<a><b/></a>\"\r\n    LateVariant = d.documentElement.nodeName\r\nEnd Function\r\n".into(),
    });
    assert!(matches!(&reply, Reply::Functions { .. }), "{reply:?}");
    assert_eq!(shown(&mut port, "=EarlyCount()"), "number 1");
    assert_eq!(shown(&mut port, "=LateName()"), "text \"b.txt\"");
    assert_eq!(shown(&mut port, "=LateVariant()"), "text \"a\"");
}

/// dc-0f1k.4: after an edit, a module's reported source offset is the one the written blob has.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_edited_project_reports_the_source_offsets_it_writes() {
    let part = calc_doc::read_vba_file(EXAMPLES_XLSM.to_vec())
        .unwrap()
        .unwrap();
    let read = calc_vba::read_office_project(&part.project).unwrap();
    assert!(
        read.modules().iter().any(|m| m.source_offset > 0),
        "the fixture keeps its compiled cache"
    );
    let kind = read.modules()[0].kind;
    let name = read.modules()[0].name.clone();
    let edited = read
        .with_module(&name, kind, "Public Function Edited()\r\nEnd Function\r\n")
        .unwrap();
    let written = calc_vba::read_office_project(&edited.to_blob().unwrap()).unwrap();
    let reported: Vec<_> = edited
        .modules()
        .iter()
        .map(|m| (&m.name, m.source_offset))
        .collect();
    let on_disk: Vec<_> = written
        .modules()
        .iter()
        .map(|m| (&m.name, m.source_offset))
        .collect();
    assert_eq!(reported, on_disk);
}

/// Replays the ww1 and ww2 normal and Cancel controls through the Formula Explorer port.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn workbook_before_save_runs_first_and_cancel_stops_the_save() {
    use dna_onecalc::port::{Reply, Request, SessionPort};
    let (mut port, _) = opened_example_bytes(examples_for_portable_contract());
    port.send(Request::EnableMacros);
    let load = |port: &mut dna_onecalc::port::LocalPort, cancel: &str| {
        port.send(Request::LoadVba {
            name: "ThisWorkbook".into(),
            source: format!("Private Sub Workbook_BeforeSave(ByVal SaveAsUI As Boolean, Cancel As Boolean)\r\n    Cancel = {cancel}\r\nEnd Sub\r\n"),
        })
    };
    let reply = load(&mut port, "True");
    assert!(matches!(reply, Reply::Functions { .. }), "{reply:?}");
    let reply = port.send(Request::Save);
    assert!(
        matches!(&reply, Reply::Refused { message } if message.contains("Cancel")),
        "{reply:?}"
    );
    let reply = load(&mut port, "False");
    assert!(matches!(reply, Reply::Functions { .. }), "{reply:?}");
    let Reply::File { name, bytes } = port.send(Request::Save) else {
        panic!("the normal BeforeSave control must return a workbook");
    };
    assert!(name.ends_with(".xlsm"));
    let file = calc_doc::read_session(bytes, dna_onecalc::file::NAMESPACE).unwrap();
    assert!(file.vba.is_some());
}

/// dc-0f1k.12: a worksheet function sees the user's active sheet and selection
/// (Excel: not its caller's; fixture/vba/active-objects-measured.json). OneCalc's user has one
/// sheet and has selected the cell the formula is entered in, which is Excel's measured scenario
/// "selection-is-the-caller"; the others (a selection elsewhere) are not a state OneCalc can be in.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn active_sheet_and_selection_are_the_users_as_excel_measured() {
    let measured: serde_json::Value = serde_json::from_str(include_str!(
        "../../../crates/calc-xll-reference/fixture/vba/active-objects-measured.json"
    ))
    .unwrap();
    let scenario = measured["scenarios"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["scenario"] == "selection-is-the-caller")
        .unwrap();
    let answers = scenario["answers"].as_object().unwrap();
    let mut s = session();
    s.set_input("B2", InputValue::number(11.0).unwrap())
        .unwrap();
    s.load_vba_module(
        "Probe",
        "Public Function ActName() As String\n ActName = ActiveSheet.Name\nEnd Function\n\
         Public Function ActType() As String\n ActType = TypeName(ActiveSheet)\nEnd Function\n\
         Public Function SelType() As String\n SelType = TypeName(Selection)\nEnd Function\n\
         Public Function SelAddr() As String\n SelAddr = Selection.Address\nEnd Function\n\
         Public Function ActRead() As Variant\n ActRead = ActiveSheet.Range(\"B2\").Value2\nEnd Function\n\
         Public Function CallerAddr() As String\n CallerAddr = Application.Caller.Address\nEnd Function\n\
         Public Function TryActiveWrite() As Long\n On Error Resume Next\n ActiveSheet.Range(\"Z99\").Value = 1\n TryActiveWrite = Err.Number\nEnd Function\n",
        1000,
    )
    .unwrap();
    let mut differences = Vec::new();
    for name in [
        "ActName",
        "ActType",
        "SelType",
        "SelAddr",
        "ActRead",
        "CallerAddr",
        "TryActiveWrite",
    ] {
        s.set_formula(&format!("=Probe.{name}()"));
        let ours = s.calculate();
        if name == "CallerAddr" {
            // Excel answers "$H$1"; the values-only profile refuses Caller (dc-svqh).
            assert!(
                ours.result.is_none()
                    && format!("{:?}", ours.diagnostics).contains("needs a workbook"),
                "{:?}",
                ours.diagnostics
            );
            continue;
        }
        let excel = &answers[&format!("={name}()")];
        let ours_text = match ours.result.as_ref() {
            Some(value) => format!("{value:?}"),
            None => format!("not calculated {:?}", ours.diagnostics),
        };
        let expected = match excel {
            serde_json::Value::String(text) if name == "ActName" => text.replace("First", "Sheet1"),
            other => other.to_string(),
        };
        let matched = match (&ours.result, excel) {
            (Some(value), serde_json::Value::String(text)) => {
                let want = if name == "ActName" {
                    "Sheet1"
                } else {
                    text.as_str()
                };
                value
                    == &CalcValue::text(calc_func::value::ExcelText::from_interop_assignment(want))
            }
            (Some(value), serde_json::Value::Number(n)) => {
                value == &CalcValue::number(n.as_f64().unwrap())
            }
            _ => false,
        };
        if !matched {
            differences.push(format!("{name}: OneCalc {ours_text}, Excel {expected}"));
        }
    }
    assert!(differences.is_empty(), "{differences:#?}");
}

/// dc-15dk: the macro security level. Off offers Unblock and enable for a marked file (the plain
/// Enable still refuses it); Unguarded runs every file on open, a marked one with a notice;
/// Guarded runs it on open too, under CalcVBA's capability policy; a pinned level cannot be changed; the
/// level survives a new session and another file. (A project that cannot compile on this platform
/// stays held and says why; the level's decisions are checked either way.)
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn the_macro_security_level_decides_what_runs_and_what_the_buttons_do() {
    use dna_onecalc::port::{LocalPort, MacrosView, Reply, Request, SessionPort};
    use dna_onecalc::{MacroPolicy, MacroSecurity};
    for (bytes, can_compile) in example_contract_inputs() {
        let open = |port: &mut LocalPort, zone: Option<u32>| {
            let Reply::Opened(opened) = port.send(Request::Open {
                name: "DnaExamples.xlsm".into(),
                bytes: bytes.clone(),
                origin: zone
                    .map(dna_onecalc::FileOrigin::Zone)
                    .unwrap_or(dna_onecalc::FileOrigin::Local),
            }) else {
                panic!("opened")
            };
            opened
        };
        // Off: the default, shown with the file; a marked file offers Unblock and enable.
        let mut port = LocalPort::new(Session::new("Sheet1").unwrap());
        assert!(matches!(
            port.send(Request::MacroPolicy),
            Reply::MacroPolicy(policy) if policy.level() == MacroSecurity::Off && policy.pinned().is_none()
        ));
        let marked = open(&mut port, Some(3));
        assert_eq!(marked.macro_policy.level(), MacroSecurity::Off);
        assert_eq!(marked.project.as_ref().unwrap().macros, MacrosView::Blocked);
        assert!(matches!(
            port.send(Request::EnableMacros),
            Reply::Refused { .. }
        ));
        let unblocked = port.send(Request::UnblockMacros);
        if can_compile {
            let Reply::Opened(unblocked) = unblocked else {
                panic!("{unblocked:?}")
            };
            let view = unblocked.project.unwrap();
            assert_eq!(view.macros, MacrosView::Enabled);
            assert!(view.notice.contains("you unblocked it"), "{view:?}");
        } else {
            assert!(matches!(unblocked, Reply::Refused { .. }), "{unblocked:?}");
        }

        // Unguarded, chosen through the wire: every file runs on open, a marked one with a notice.
        assert!(matches!(
            port.send(Request::SetMacroSecurity { level: MacroSecurity::Unguarded }),
            Reply::MacroPolicy(policy) if policy.level() == MacroSecurity::Unguarded
        ));
        let local = open(&mut port, None);
        assert_eq!(local.macro_policy.level(), MacroSecurity::Unguarded);
        let local = local.project.unwrap();
        let marked = open(&mut port, Some(4)).project.unwrap();
        if can_compile {
            assert_eq!(local.macros, MacrosView::Enabled);
            assert!(local.notice.is_empty(), "{local:?}");
            assert_eq!(marked.macros, MacrosView::Enabled);
            assert!(
                marked.notice.contains("Windows marks this file")
                    && marked.notice.contains("macro security level"),
                "{marked:?}"
            );
        } else {
            assert_eq!(marked.macros, MacrosView::Blocked, "{marked:?}");
        }

        // The level belongs to the person, not the file: a new session keeps it.
        let Reply::Opened(fresh) = port.send(Request::New) else {
            panic!("new")
        };
        assert_eq!(fresh.macro_policy.level(), MacroSecurity::Unguarded);

        // Guarded (dc-10un, dc-8ovd): the project runs on open under the Guarded policy, a marked file too.
        port.send(Request::SetMacroSecurity {
            level: MacroSecurity::Guarded,
        });
        let guarded = open(&mut port, None).project.unwrap();
        let guarded_marked = open(&mut port, Some(3)).project.unwrap();
        if can_compile {
            assert_eq!(guarded.macros, MacrosView::Enabled, "{guarded:?}");
            assert_eq!(guarded_marked.macros, MacrosView::Enabled, "{guarded_marked:?}");
            assert_eq!(port.session().project().map(|p| p.is_running()), Some(true));
        } else {
            assert_ne!(guarded.macros, MacrosView::Enabled, "{guarded:?}");
        }

        // Pinned by the flag or the variable: Unguarded, and the page cannot choose another.
        let mut pinned = LocalPort::new(Session::new("Sheet1").unwrap());
        pinned.session_mut().set_macro_policy(MacroPolicy::resolve(
            MacroSecurity::Guarded,
            false,
            Some("1"),
            None,
        ));
        let marked = open(&mut pinned, Some(3));
        assert_eq!(marked.macro_policy.level(), MacroSecurity::Unguarded);
        assert!(marked.macro_policy.pinned().is_some());
        if can_compile {
            assert_eq!(marked.project.unwrap().macros, MacrosView::Enabled);
        }
        assert!(matches!(
            pinned.send(Request::SetMacroSecurity { level: MacroSecurity::Off }),
            Reply::Refused { message } if message.contains("pinned")
        ));
    }
}

/// The examples project with its module replaced by `source`, as an .xlsm the page opens.
fn examples_with_module(source: &str) -> Vec<u8> {
    let mut file =
        calc_doc::read_session(EXAMPLES_XLSM.to_vec(), dna_onecalc::file::NAMESPACE).unwrap();
    let vba = file.vba.as_mut().unwrap();
    let project = calc_vba::read_office_project(&vba.project).unwrap();
    let module = project
        .modules()
        .iter()
        .find(|m| m.name == "DnaExamples")
        .unwrap();
    vba.project = project
        .with_module(&module.name, module.kind, source)
        .unwrap()
        .to_blob()
        .unwrap();
    calc_doc::write_session(&file).unwrap()
}

// dc-8svfs.1: the VBA panel shows the opened project's portability on this host, read from its
// source as DNA Calc's workbook badge reads it, before anything is enabled or run. A Declare into
// user32 that no other host emulates stops that one procedure everywhere but Windows.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_opened_project_shows_its_portability_on_this_host() {
    let source = "Public DnaOpened As Long\r\nPublic DnaInstalled As Boolean\r\nPrivate Declare PtrSafe Function MessageBeep Lib \"user32\" (ByVal kind As Long) As Long\r\nPublic Function DnaAdd(ByVal a As Double, ByVal b As Double) As Double\r\n    DnaAdd = a + b\r\nEnd Function\r\nPublic Function DnaBeep() As Long\r\n    DnaBeep = MessageBeep(0)\r\nEnd Function\r\n";
    let (_, opened) = opened_example_bytes(examples_with_module(source));
    let held = opened.project.expect("the file's project");
    let view = held.portability.expect("a portability view");
    let host = calc_vba::office::PortabilityHostKind::local().key();
    assert_eq!(view.host, host, "{view:?}");
    assert!(view.error.is_empty(), "{view:?}");
    let total = view.runs + view.may_stop + view.cannot_run;
    if cfg!(target_arch = "wasm32") {
        // The browser build binds no effects, so its report is partial.
        assert_eq!(view.review, "partial_report", "{view:?}");
        assert_eq!(view.badge(), "VBA portability · partial report");
    } else if cfg!(windows) {
        // The Declare is native on Windows: no procedure is stopped.
        assert_eq!(view.cannot_run, 0, "{view:?}");
        assert!(
            matches!(view.review.as_str(), "runs" | "runs_with_emulation"),
            "{view:?}"
        );
    } else {
        assert_eq!(
            (view.review.as_str(), view.cannot_run),
            ("some_cannot_run", 1),
            "{view:?}"
        );
        assert_eq!(
            view.badge(),
            format!("VBA portability · some macros cannot run here (1 of {total})")
        );
    }
}
