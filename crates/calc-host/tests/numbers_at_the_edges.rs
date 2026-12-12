//! Numbers at the edges: worksheet host alignment against Excel 16.0.20625.20142
//! (AMD Ryzen 7 4800H). See docs/semantics/numbers-at-the-edges.md.

use calc_func::UserFunctionContext;
use calc_host::{
    automation::{AutomationHost, WorkbookAutomation, busy},
    *,
};
use calc_object_model::profile::ApplicationHost;
use calc_object_model::{
    AutoError, AutoValue, Call, Descriptor, InvokeKind, ObjectModel, ObjectRef,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
};

type Reply = Result<AutoValue, AutoError>;

struct TestHost {
    session: RefCell<HostSession>,
    enabled: Cell<bool>,
}

impl ApplicationHost for TestHost {
    fn write_file(&self, _path: &str, _bytes: &[u8]) -> Result<(), AutoError> {
        Ok(())
    }
    fn hwnd(&self) -> isize {
        1
    }
    fn run(&self, _name: &str, _args: &[AutoValue]) -> Reply {
        Err(AutoError::not_modelled("Run in test host", "dc-vs2xl.5"))
    }
    fn events_enabled(&self) -> bool {
        self.enabled.get()
    }
    fn set_events_enabled(&self, enabled: bool) {
        self.enabled.set(enabled);
    }
}

impl AutomationHost for TestHost {
    fn with_invocation(
        &self,
        _f: &mut dyn FnMut(&mut dyn UserFunctionContext) -> Reply,
    ) -> Option<Reply> {
        None
    }
    fn with_session(&self, f: &mut dyn FnMut(&HostSession) -> Reply) -> Reply {
        let session = self.session.try_borrow().map_err(|_| busy())?;
        f(&session)
    }
    fn with_session_mut(&self, f: &mut dyn FnMut(&mut HostSession) -> Reply) -> Reply {
        let mut session = self.session.try_borrow_mut().map_err(|_| busy())?;
        f(&mut session)
    }
}

fn new_automation() -> (Rc<TestHost>, Rc<WorkbookAutomation>) {
    let session = HostSession::open(
        Arc::new(MemorySource::new(calc_host::blank_package())),
        &OpenPolicy::default(),
        HostOptions {
            calc_mode: Some(CalcMode::Automatic),
            ..Default::default()
        },
    )
    .expect("blank workbook");
    let host = Rc::new(TestHost {
        session: RefCell::new(session),
        enabled: Cell::new(true),
    });
    let model = Rc::new(WorkbookAutomation::new(host.clone()));
    model.context_changed(&host.session.borrow());
    (host, model)
}

fn invoke_kind(
    model: &WorkbookAutomation,
    object: &ObjectRef,
    name: &str,
    kind: InvokeKind,
    args: Vec<AutoValue>,
) -> Reply {
    model.invoke(
        object,
        &Call {
            interface: object.interface,
            member: Descriptor::get()
                .member(object.interface, name, kind)
                .unwrap(),
            args,
            lcid: 0,
        },
    )
}

/// dc-0610x (NUM.SUBNORMAL.CELL-WRITE, NUM.NEGZERO.CELL): Range.Value2 writes flush every signed
/// subnormal and -0.0 to +0.0 while preserving normal binary64 bits.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_0610x_range_value2_flushes_subnormals_and_negzero_to_pos_zero() {
    let cases: &[(&str, u64, u64)] = &[
        ("+zero", 0x0000_0000_0000_0000, 0x0000_0000_0000_0000),
        ("-zero", 0x8000_0000_0000_0000, 0x0000_0000_0000_0000),
        ("+min_sub", 0x0000_0000_0000_0001, 0x0000_0000_0000_0000),
        ("-min_sub", 0x8000_0000_0000_0001, 0x0000_0000_0000_0000),
        ("+hi16_below", 0x0000_ffff_ffff_ffff, 0x0000_0000_0000_0000),
        ("-hi16_below", 0x8000_ffff_ffff_ffff, 0x0000_0000_0000_0000),
        ("+hi16_edge", 0x0001_0000_0000_0000, 0x0000_0000_0000_0000),
        ("-hi16_edge", 0x8001_0000_0000_0000, 0x0000_0000_0000_0000),
        ("+mid_sub", 0x0008_0000_0000_0000, 0x0000_0000_0000_0000),
        ("-mid_sub", 0x8008_0000_0000_0000, 0x0000_0000_0000_0000),
        ("+max_sub", 0x000f_ffff_ffff_ffff, 0x0000_0000_0000_0000),
        ("-max_sub", 0x800f_ffff_ffff_ffff, 0x0000_0000_0000_0000),
        ("+min_norm", 0x0010_0000_0000_0000, 0x0010_0000_0000_0000),
        ("-min_norm", 0x8010_0000_0000_0000, 0x8010_0000_0000_0000),
        ("+min_norm_next", 0x0010_0000_0000_0001, 0x0010_0000_0000_0001),
        ("-min_norm_next", 0x8010_0000_0000_0001, 0x8010_0000_0000_0001),
    ];

    let (_host, model) = new_automation();
    let app = model.application();
    let AutoValue::Object(a1) =
        invoke_kind(&model, &app, "Range", InvokeKind::Get, vec![AutoValue::text("A1")]).unwrap()
    else {
        panic!("Range(A1) did not return an object");
    };

    for &(label, in_bits, expected_bits) in cases {
        invoke_kind(
            &model,
            &a1,
            "Value2",
            InvokeKind::Put,
            vec![AutoValue::R8(f64::from_bits(in_bits))],
        )
        .unwrap_or_else(|e| panic!("{label}: Value2 put failed: {e:?}"));

        let readback = invoke_kind(&model, &a1, "Value2", InvokeKind::Get, vec![])
            .unwrap_or_else(|e| panic!("{label}: Value2 get failed: {e:?}"));
        let AutoValue::R8(got) = readback else {
            panic!("{label}: expected R8 readback, got {readback:?}");
        };
        assert_eq!(
            got.to_bits(),
            expected_bits,
            "{label}: Range.Value2(0x{in_bits:016x}) read back 0x{:016x}, expected 0x{expected_bits:016x}",
            got.to_bits()
        );
    }
}

fn new_session() -> HostSession {
    HostSession::open(
        Arc::new(MemorySource::new(calc_host::blank_package())),
        &OpenPolicy::default(),
        HostOptions {
            calc_mode: Some(CalcMode::Automatic),
            ..Default::default()
        },
    )
    .expect("blank workbook")
}

fn projected_calc(session: &HostSession, at: calc_host::value::CellKey) -> calc_value::CalcValue {
    let page = project(session.host(), &ProjectionRequest { cells: vec![at] }).unwrap();
    match page.cells()[0].value() {
        ProjectedValue::Calculated { value, .. } => value.clone(),
        other => panic!("expected Calculated at {at:?}, got {other:?}"),
    }
}

/// Formula2 and grid entry store the numeric spellings observed through FORMULATEXT.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_7xppb_worksheet_entry_stores_canonical_numeric_literals() {
    use calc_host::value::{CellKey, WorksheetErrorCode};

    let (host, model) = new_automation();
    let app = model.application();
    let AutoValue::Object(a1) = invoke_kind(
        &model,
        &app,
        "Range",
        InvokeKind::Get,
        vec![AutoValue::text("A1")],
    )
    .unwrap() else {
        panic!("Range(A1) did not return an object");
    };
    let sheet = host.session.borrow().host().sheets()[0].id();
    let source = CellKey::new(sheet, 1, 1).unwrap();
    let readback = CellKey::new(sheet, 1, 12).unwrap();
    let rows = std::str::from_utf8(include_bytes!("fixtures/dc_7xppb_formula_text.tsv")).unwrap();
    let mut differences = Vec::new();
    let mut count = 0;
    for row in rows.lines().filter(|row| !row.starts_with('#')) {
        let (formula, expectations) = row.split_once('\t').unwrap();
        let (excel, bits) = expectations.split_once('\t').unwrap();
        for mode in ["Formula2", "grid"] {
            host.session.borrow_mut().dispatch(SkinIntent::EnterCell {
                at: source,
                text: String::new(),
            });
            let accepted = if mode == "Formula2" {
                invoke_kind(
                    &model,
                    &a1,
                    mode,
                    InvokeKind::Put,
                    vec![AutoValue::text(formula)],
                )
                .is_ok()
            } else {
                host.session
                    .borrow_mut()
                    .dispatch(SkinIntent::EnterCell {
                        at: source,
                        text: formula.into(),
                    })
                    .accepted()
            };
            assert!(
                host.session
                    .borrow_mut()
                    .dispatch(SkinIntent::EnterCell {
                        at: readback,
                        text: "=FORMULATEXT(A1)".into(),
                    })
                    .accepted()
            );
            let session = host.session.borrow();
            let got = projected_calc(&session, readback);
            let excel = if excel.is_empty() {
                calc_value::CalcValue::error(WorksheetErrorCode::NA)
            } else {
                calc_value::CalcValue::text(calc_value::ExcelText::from_interop_assignment(excel))
            };
            let bits_match = bits == "-"
                || projected_calc(&session, source)
                    .as_number()
                    .is_some_and(|value| value.to_bits() == u64::from_str_radix(bits, 16).unwrap());
            count += 1;
            if got != excel || accepted != excel.as_text().is_some() || !bits_match {
                differences.push(format!("{mode} {formula}: got {got:?}, Excel {excel:?} (admission {accepted}, value bits match {bits_match})"));
            }
        }
    }
    println!("{}/{} matched Excel", count - differences.len(), count);
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

/// Excel accepts these compact formulas even when FORMULATEXT exceeds its length limit.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_7xppb_numeric_expansion_preserves_long_formula_admission() {
    use calc_host::value::{CellKey, CoreRef, WorksheetErrorCode};

    let mut session = new_session();
    let sheet = session.host().sheets()[0].id();
    // Touchstone Excel 16.0.20625: the FormulaText limit includes the initial '=' (dc-62krk).
    for (row, (terms, suffix, bits, displayed_length)) in [
        (372, "", 0x449f_8276_d367_cf88, Some(8184.0)),
        (372, "+1234567", 0x449f_8276_d367_cf88, Some(8192.0)),
        (372, "+12345678", 0x449f_8276_d367_cf8b, None),
        (373, "", 0x449f_9825_f0e0_8514, None),
        (400, "", 0x44a0_f0cf_064d_d56c, None),
    ]
    .into_iter()
    .enumerate()
    {
        let row = row as u32 + 1;
        let at = CellKey::new(sheet, row, 1).unwrap();
        let text = format!("={}1E20{suffix}", "1E20+".repeat(terms - 1));
        assert!(
            session
                .dispatch(SkinIntent::EnterCell { at, text })
                .accepted(),
            "{terms} terms"
        );
        assert_eq!(
            projected_calc(&session, at).as_number().map(f64::to_bits),
            Some(bits)
        );
        let readback = CellKey::new(sheet, row, 2).unwrap();
        assert!(session.dispatch(SkinIntent::EnterCell {
            at: readback,
            text: format!("=LEN(FORMULATEXT(A{row}))"),
        }).accepted());
        let actual = projected_calc(&session, readback);
        match displayed_length {
            Some(length) => assert_eq!(actual.as_number(), Some(length)),
            None => assert_eq!(actual.core_ref(), CoreRef::Error(WorksheetErrorCode::NA)),
        }
    }
}

/// Touchstone Excel 16.0.20625 shows worksheet spellings of saved parameters and functions.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_62krk_formulatext_shows_worksheet_formula_spelling() {
    use calc_host::value::CellKey;

    let mut session = new_session();
    let sheet = session.host().sheets()[0].id();
    let source = CellKey::new(sheet, 1, 1).unwrap();
    let readback = CellKey::new(sheet, 1, 8).unwrap();
    for text in [
        "=LET(x,3,LAMBDA(y,x+y))(4)",
        "=LAMBDA(x,[y],IF(ISOMITTED(y),x,x+y))(9)",
        "=GROUPBY({1;1;2},{2;3;4},SUM,0,0)",
        "=@A2:A3",
        "=\"_xlpm.x _xleta.SUM _xlop.x\"",
    ] {
        assert!(session.dispatch(SkinIntent::EnterCell { at: source, text: text.into() }).accepted());
        assert!(session.dispatch(SkinIntent::EnterCell { at: readback, text: "=FORMULATEXT(A1)".into() }).accepted());
        assert_eq!(projected_calc(&session, readback).as_text().unwrap().to_string_lossy(), text);
    }
}

/// dc-g6j42 (NUM.LITERAL.STORED-FORMULA): Excel 16.0.20625.20142 refuses formulas containing
/// numeric literals whose scale lies outside -308..=308 (`=1E-310`, `=1E308`, `=0E-309`, etc.)
/// at entry, leaving the target cell blank with ISBLANK=TRUE, ISFORMULA=FALSE, FORMULATEXT=#N/A.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_g6j42_unreadable_numeric_literals_rejected_before_storing() {
    use calc_host::value::{CellKey, CoreRef, WorksheetErrorCode};

    let mut session = new_session();
    let sheet = session.host().sheets()[0].id();
    let at = |row, col| CellKey::new(sheet, row, col).unwrap();

    let refused = [
        "=1E-310",
        "=0.01E-308",
        "=1+1E-310",
        "=0E-309",
        "=0E-310",
        "=0E-400",
        "=0E+400",
        "=0.0E-308",
        "=1E308",
        "=1.7976931348623157E308",
        "=1E309",
    ];
    for (idx, formula) in refused.iter().enumerate() {
        let row = (idx + 1) as u32;
        let receipt = session.dispatch(SkinIntent::EnterCell {
            at: at(row, 1),
            text: (*formula).into(),
        });
        assert!(
            !receipt.accepted(),
            "{formula} must be rejected at worksheet entry before storing"
        );
        assert!(
            session.host().model().cell(at(row, 1)).is_none(),
            "{formula}: target cell must remain empty"
        );

        let is_blank = at(row, 2);
        let is_formula = at(row, 3);
        let formula_text = at(row, 4);
        assert!(
            session
                .dispatch(SkinIntent::EnterCell {
                    at: is_blank,
                    text: format!("=ISBLANK(A{row})"),
                })
                .accepted()
        );
        assert!(
            session
                .dispatch(SkinIntent::EnterCell {
                    at: is_formula,
                    text: format!("=ISFORMULA(A{row})"),
                })
                .accepted()
        );
        assert!(
            session
                .dispatch(SkinIntent::EnterCell {
                    at: formula_text,
                    text: format!("=FORMULATEXT(A{row})"),
                })
                .accepted()
        );
        assert_eq!(
            projected_calc(&session, is_blank).core_ref(),
            CoreRef::Logical(true),
            "{formula}: ISBLANK"
        );
        assert_eq!(
            projected_calc(&session, is_formula).core_ref(),
            CoreRef::Logical(false),
            "{formula}: ISFORMULA"
        );
        assert_eq!(
            projected_calc(&session, formula_text).core_ref(),
            CoreRef::Error(WorksheetErrorCode::NA),
            "{formula}: FORMULATEXT"
        );
    }

    let accepted: &[(&str, u64)] = &[
        ("=0E308", 0x0000_0000_0000_0000),
        ("=0E-308", 0x0000_0000_0000_0000),
        ("=0.0E309", 0x0000_0000_0000_0000),
        ("=0.0E-307", 0x0000_0000_0000_0000),
        ("=1E-309", 0x0000_0000_0000_0000),
        ("=9E-309", 0x0000_0000_0000_0000),
        ("=1000E-311", 0x0000_0000_0000_0000),
        ("=2.2250738585072099E-308", 0x0000_0000_0000_0000),
        ("=2.2250738585072100E-308", 0x0010_0000_0000_0011),
        ("=9.99999999999999E307", 0x7fe1_ccf3_85eb_c89b),
        ("=9.999999999999999E307", 0x7fe1_ccf3_85eb_c89b),
    ];
    for (idx, &(formula, expected_bits)) in accepted.iter().enumerate() {
        let row = (idx + 20) as u32;
        let receipt = session.dispatch(SkinIntent::EnterCell {
            at: at(row, 1),
            text: formula.into(),
        });
        assert!(receipt.accepted(), "{formula} should be accepted at entry");
        let val = projected_calc(&session, at(row, 1));
        let got = val
            .as_number()
            .unwrap_or_else(|| panic!("{formula}: expected number, got {val:?}"))
            .to_bits();
        assert_eq!(
            got, expected_bits,
            "{formula}: got 0x{got:016x}, expected 0x{expected_bits:016x}"
        );
    }
}
