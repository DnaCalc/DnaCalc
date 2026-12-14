use super::*;
use calc_skin::{ConditionalRule, ProviderRequirement, TestCase, TestSuite, TestVerdict, Trial};

fn trial(formula: &str) -> Trial {
    Trial {
        formula: formula.into(),
        culture: "en-US".into(),
        number_format: "0.00".into(),
        now: None,
        inputs: vec![],
        caller: None,
        scratch: None,
        date_1904: false,
        legacy: false,
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn formatting_rules_read_raw_values_on_later_pages() {
    let mut host = FormulaHost::default();
    let FormulaAnswer::Evaluated(shown) = host
        .handle(FormulaQuery::Evaluate(trial(
            "=SEQUENCE(40,1,0.001,0.0001)",
        )))
        .unwrap()
    else {
        panic!("missing result")
    };
    let Provenance::Calculated { calc } = shown.provenance else {
        panic!("missing generation")
    };
    let FormulaAnswer::Conditional { result, notes } = host
        .handle(FormulaQuery::ConditionalFormat {
            calc,
            position: ArrayPosition { row: 32, column: 0 },
            rule: ConditionalRule::Expression("=A1>0.00415".into()),
        })
        .unwrap()
    else {
        panic!("missing conditional result")
    };
    let TrialValue::Array { cells, .. } = result.value else {
        panic!("expected array")
    };
    assert_eq!(cells[0][0].formatted, "0.00");
    assert!(cells[0][0].conditional_match);
    assert!(notes[0].contains("8 of 8"));
    let FormulaAnswer::Conditional { result, .. } = host
        .handle(FormulaQuery::ConditionalFormat {
            calc,
            position: ArrayPosition { row: 32, column: 0 },
            rule: ConditionalRule::Expression("=ROW()+COLUMN()=34".into()),
        })
        .unwrap()
    else {
        panic!("expected conditional result")
    };
    let TrialValue::Array { cells, .. } = result.value else {
        panic!("expected array")
    };
    assert!(cells[0][0].conditional_match);
    assert!(!cells[1][0].conditional_match);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn test_suite_distinguishes_errors_mismatches_and_missing_provider_requirements() {
    let mut host = FormulaHost::default();
    let suite = TestSuite {
        schema: TestSuite::SCHEMA.into(),
        cases: vec![
            TestCase {
                trial: trial("=1/0"),
                expected: "#DIV/0!".into(),
                formatted: None,
            },
            TestCase {
                trial: trial("=1/3"),
                expected: "0.33".into(),
                formatted: Some("0.33".into()),
            },
            TestCase {
                trial: trial("=ROW()"),
                expected: "1".into(),
                formatted: None,
            },
        ],
        providers: vec![],
    };
    let FormulaAnswer::TestResults(outcomes) =
        host.handle(FormulaQuery::RunSuite(suite.clone())).unwrap()
    else {
        panic!("missing suite results")
    };
    assert_eq!(outcomes[0].verdict, TestVerdict::Match);
    assert_eq!(outcomes[0].actual.as_deref(), Some("#DIV/0!"));
    assert_eq!(outcomes[1].verdict, TestVerdict::Mismatch);
    assert!(matches!(
        outcomes[2].verdict,
        TestVerdict::Refused(Refusal::RequiresWorkbook { .. })
    ));
    let mut without_provider = suite;
    without_provider.providers.push(ProviderRequirement {
        name: "Library".into(),
        sha256: "feed".into(),
    });
    assert!(matches!(
        host.handle(FormulaQuery::RunSuite(without_provider)),
        Err(Refusal::Invalid { .. })
    ));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn workbook_file_exports_formulas_and_named_cells_and_imports_the_authored_values() {
    let mut host = FormulaHost::default();
    let mut authored = trial("=SUM(Figures)+OffsetValue");
    authored.inputs = vec![
        TestInput {
            name: "Figures".into(),
            constant: "{1,2;3,4}".into(),
        },
        TestInput {
            name: "OffsetValue".into(),
            constant: "3".into(),
        },
    ];
    let FormulaAnswer::File(bytes) = host
        .handle(FormulaQuery::ExportWorkbook(authored.clone()))
        .unwrap()
    else {
        panic!("missing workbook")
    };
    let FormulaAnswer::Opened(opened) = host.handle(FormulaQuery::OpenWorkbook(bytes)).unwrap()
    else {
        panic!("missing import")
    };
    assert_eq!(opened.inputs, authored.inputs);
    let FormulaAnswer::Evaluated(shown) = host.handle(FormulaQuery::Evaluate(opened)).unwrap()
    else {
        panic!("missing reopened result")
    };
    let TrialValue::Scalar(cell) = shown.value else {
        panic!("expected scalar")
    };
    assert_eq!(
        cell.raw,
        RawValue::Number {
            bits: 13_f64.to_bits()
        }
    );
}
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn desktop_workbench_keeps_vba_with_an_empty_formula_or_scratch_cells() {
    for scratch in [
        None,
        Some(ScratchSheet {
            sheet: "My sheet".into(),
            cells: vec!["40".into()],
            ..Default::default()
        }),
    ] {
        let mut host = FormulaHost::default();
        let session = &mut host.session;
        let mut draft = trial("");
        if scratch.is_some() {
            draft.formula = "=Module1.Add2(A1,2)".into();
        }
        draft.scratch = scratch;
        let listed = vec![crate::AddinRef {
            kind: "xlam".into(),
            path: "Example.xlam".into(),
            hash: "sha256:example".into(),
        }];
        session.set_addins(listed.clone());
        session
            .load_vba_module("Module1", calc_vba::EXAMPLE_MODULE, 1000)
            .unwrap();
        let bytes = session
            .save_workbench(draft.clone(), |_| panic!("no handler"))
            .unwrap();
        assert!(crate::workbench_file::import(bytes.clone()).is_err());
        session.set_addins(Vec::new());
        let (opened, _) = session
            .open_workbench(bytes, "Draft.xlsm", crate::FileOrigin::Local)
            .unwrap();
        assert_eq!(opened.formula, draft.formula);
        assert_eq!(opened.number_format, draft.number_format);
        assert_eq!(session.addins(), listed);
        assert!(session.user_function_names().is_empty());
        let first = session.project().unwrap().vba.clone();
        let bytes = session
            .save_workbench(opened.clone(), |_| panic!("disabled"))
            .unwrap();
        session
            .open_workbench(bytes, "Copy.xlsm", crate::FileOrigin::Local)
            .unwrap();
        assert_eq!(session.project().unwrap().vba, first);
        session.enable_macros().unwrap();
        if let Some(scratch) = &opened.scratch {
            assert_eq!(scratch.sheet, "My sheet");
            assert_eq!(scratch.cells[0], "40");
            let FormulaAnswer::Evaluated(shown) =
                host.handle(FormulaQuery::Evaluate(opened)).unwrap()
            else {
                panic!("missing result")
            };
            let TrialValue::Scalar(cell) = shown.value else {
                panic!("expected a scalar")
            };
            assert_eq!(
                cell.raw,
                RawValue::Number {
                    bits: 42.0_f64.to_bits()
                }
            );
        }
    }
}

/// dc-yf9sc M3: save and open keep the 1904 and legacy toggles.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn divergence_m3_workbook_file_keeps_the_1904_and_legacy_toggles() {
    let mut host = FormulaHost::default();
    for (date_1904, legacy) in [(true, false), (false, true), (true, true), (false, false)] {
        let mut authored = trial("={7,8}");
        authored.date_1904 = date_1904;
        authored.legacy = legacy;
        let FormulaAnswer::File(bytes) =
            host.handle(FormulaQuery::ExportWorkbook(authored)).unwrap()
        else {
            panic!("missing workbook")
        };
        let FormulaAnswer::Opened(opened) = host.handle(FormulaQuery::OpenWorkbook(bytes)).unwrap()
        else {
            panic!("missing import")
        };
        assert_eq!((opened.date_1904, opened.legacy), (date_1904, legacy));
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn provider_commands_publish_to_the_trial_and_keep_link_previews_builtin_only() {
    use calc_skin::{Capability, FormulaOperation, ProviderOperation};
    let mut host = FormulaHost::default();
    let reply = host
        .operate(FormulaOperation::Provider(ProviderOperation::LoadVba {
            name: "Module1".into(),
            source:
                "Public Function Twice(ByVal x As Double) As Double\nTwice = x * 2\nEnd Function\n"
                    .into(),
        }))
        .unwrap();
    let FormulaAnswer::Providers(providers) = reply else {
        panic!("missing providers")
    };
    assert!(
        providers
            .functions
            .iter()
            .any(|function| function.name.eq_ignore_ascii_case("Twice"))
    );
    let input = trial("=Twice(3)");
    let FormulaAnswer::Evaluated(preview) =
        host.handle(FormulaQuery::Preview(input.clone())).unwrap()
    else {
        panic!("missing preview")
    };
    let TrialValue::Scalar(preview) = preview.value else {
        panic!("missing scalar")
    };
    assert_eq!(preview.raw.display(), "#NAME?");
    let FormulaAnswer::Evaluated(explicit) = host.handle(FormulaQuery::Evaluate(input)).unwrap()
    else {
        panic!("missing result")
    };
    let TrialValue::Scalar(explicit) = explicit.value else {
        panic!("missing scalar")
    };
    assert_eq!(explicit.raw.display(), "6");
    assert!(matches!(
        host.operate(FormulaOperation::Provider(ProviderOperation::ChooseNative)),
        Err(Refusal::NotAvailableHere {
            capability: Capability::NativeAddins,
            ..
        })
    ));
}

/// The answer and the steps of `formula` from one Traced request (fxi1 pick 7).
fn traced(host: &mut FormulaHost, formula: &str) -> (Shown<TrialValue>, calc_skin::parts::Trace) {
    match host.handle(FormulaQuery::Traced(trial(formula))).unwrap() {
        FormulaAnswer::Traced { result, trace } => (result, trace),
        other => panic!("not a traced answer: {other:?}"),
    }
}

fn raw(shown: &Shown<TrialValue>) -> RawValue {
    match &shown.value {
        TrialValue::Scalar(cell) => cell.raw.clone(),
        other => panic!("not a scalar: {other:?}"),
    }
}

/// fxi1 pick 7: the steps come from the evaluation that gave the answer. RAND in the branch IF
/// does not take is never run (RAND is refused in this host, so a second evaluation of each part
/// would show a refusal for it), and the answer is 1.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn traced_steps_come_from_the_pass_that_gave_the_answer() {
    let mut host = FormulaHost::default();
    let (result, trace) = traced(&mut host, "=IF(TRUE,1,RAND())");
    assert_eq!(raw(&result), RawValue::Number { bits: 1f64.to_bits() });
    let rand = trace.steps.iter().find(|step| step.text == "RAND()").expect("a RAND step");
    assert!(rand.skipped, "{rand:?}");
    assert_eq!(rand.value, "not evaluated");
    assert!(trace.note.contains("It is the evaluation that gave the result shown"), "{}", trace.note);
    assert!(trace.note.contains("DNA Calc's evaluator"), "{}", trace.note);
    // The traced result is pinned like Evaluate's, so paging and rules read it.
    let Provenance::Calculated { .. } = result.provenance else {
        panic!("not calculated: {:?}", result.provenance)
    };
}

/// fxi1 pick 8: the IFERROR cases. The trace lists what ran with the value it gave; nothing in it
/// says where an error came from, and the answers are Excel's.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn traced_iferror_cases_list_what_ran() {
    let mut host = FormulaHost::default();
    let (result, trace) = traced(&mut host, "=IFERROR(1/0,0)+NA()");
    assert_eq!(raw(&result), RawValue::Error("#N/A".into()));
    let step = |text: &str| trace.steps.iter().find(|s| s.text == text).cloned();
    assert_eq!(step("1/0").map(|s| s.value), Some("#DIV/0!".into()));
    assert_eq!(step("IFERROR(1/0,0)").map(|s| s.value), Some("0".into()));
    assert_eq!(step("NA()").map(|s| s.value), Some("#N/A".into()));
    let (result, trace) = traced(&mut host, "=IFERROR(1/0,7)");
    assert_eq!(raw(&result), RawValue::Number { bits: 7f64.to_bits() });
    assert!(trace.steps.iter().all(|s| !s.skipped), "{:?}", trace.steps);
    let (result, trace) = traced(&mut host, "=IFERROR(NA(),0)+NA()");
    assert_eq!(raw(&result), RawValue::Error("#N/A".into()));
    assert_eq!(trace.steps.iter().filter(|s| s.text == "NA()").count(), 2, "{:?}", trace.steps);
    // A refused formula is refused, with no steps to claim.
    assert!(host.handle(FormulaQuery::Traced(trial("=RAND()"))).is_err());
}
