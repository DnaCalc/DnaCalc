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
